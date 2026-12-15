use crate::api::spo::{SpoClient, SPO_JSON_ACCEPT, SPO_JSON_CONTENT, SPO_JSON_VERBOSE};
use crate::api::{check_json_response, encode_odata_str, send_with_retry, validate_sharepoint_site_url};
use crate::cloner::canonical_site_url;
use crate::models::SpoLibrary;
use anyhow::{anyhow, Result};
use serde_json::json;

const MAX_HOMEPAGE_ASSET_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct CopyHomePageResult {
    pub source_welcome_page: String,
    pub target_welcome_page: String,
    pub previous_target_welcome_page: String,
    pub assets_copied: bool,
    pub rewritten_fields: usize,
}

/// Build `(source_library_id, target_library_id)` mapping for webpart list-ID rewriting.
pub(crate) fn build_library_id_map(
    src_libs: &[SpoLibrary],
    tgt_libs: &[SpoLibrary],
) -> Vec<(String, String)> {
    let mut map = Vec::new();
    let tgt_default = tgt_libs.iter().find(|l| l.is_default_documents);

    for src in src_libs {
        let mapped = if src.is_default_documents {
            tgt_default.or_else(|| {
                tgt_libs
                    .iter()
                    .find(|l| l.title.eq_ignore_ascii_case(&src.title))
            })
        } else {
            tgt_libs
                .iter()
                .find(|l| l.title.eq_ignore_ascii_case(&src.title))
        };
        if let Some(tgt) = mapped {
            let s_id = src.id.trim().trim_matches(|c| c == '{' || c == '}');
            let t_id = tgt.id.trim().trim_matches(|c| c == '{' || c == '}');
            if !s_id.is_empty() && !t_id.is_empty() && !s_id.eq_ignore_ascii_case(t_id) {
                map.push((s_id.to_string(), t_id.to_string()));
            }
        }
    }
    map
}

fn replace_ascii_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let h_lower = haystack.to_ascii_lowercase();
    let n_lower = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut last = 0usize;
    while let Some(rel) = h_lower[last..].find(&n_lower) {
        let start = last + rel;
        let end = start + needle.len();
        out.push_str(&haystack[last..start]);
        out.push_str(replacement);
        last = end;
    }
    out.push_str(&haystack[last..]);
    out
}

fn replace_site_path_boundary(haystack: &str, src_path: &str, tgt_path: &str) -> String {
    if src_path.is_empty() || src_path.eq_ignore_ascii_case(tgt_path) {
        return haystack.to_string();
    }
    let h_lower = haystack.to_ascii_lowercase();
    let n_lower = src_path.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut last = 0usize;
    while let Some(rel) = h_lower[last..].find(&n_lower) {
        let start = last + rel;
        let end = start + src_path.len();
        let next_ch = haystack[end..].chars().next();
        let valid_boundary = matches!(
            next_ch,
            None | Some('/' | '"' | '\'' | '\\' | '?' | '#' | '&' | ' ')
        );
        out.push_str(&haystack[last..start]);
        if valid_boundary {
            out.push_str(tgt_path);
        } else {
            out.push_str(&haystack[start..end]);
        }
        last = end;
    }
    out.push_str(&haystack[last..]);
    out
}

/// Rewrite source site URLs, server-relative paths, and library GUIDs inside modern page fields.
pub(crate) fn rewrite_homepage_content(
    raw: &str,
    src_site_url: &str,
    tgt_site_url: &str,
    lib_id_map: &[(String, String)],
) -> String {
    let src_clean = src_site_url.trim().trim_end_matches('/');
    let tgt_clean = tgt_site_url.trim().trim_end_matches('/');

    let mut out = replace_ascii_case_insensitive(raw, src_clean, tgt_clean);

    // Handle JSON-escaped forward slashes (`https:\/\/contoso.sharepoint.com\/sites\/Src`)
    let src_escaped = src_clean.replace('/', "\\/");
    let tgt_escaped = tgt_clean.replace('/', "\\/");
    out = replace_ascii_case_insensitive(&out, &src_escaped, &tgt_escaped);

    let src_path = url::Url::parse(src_clean)
        .map(|u| u.path().trim_end_matches('/').to_string())
        .unwrap_or_default();
    let tgt_path = url::Url::parse(tgt_clean)
        .map(|u| u.path().trim_end_matches('/').to_string())
        .unwrap_or_default();

    if !src_path.is_empty() && !tgt_path.is_empty() {
        out = replace_site_path_boundary(&out, &src_path, &tgt_path);
        let src_path_esc = src_path.replace('/', "\\/");
        let tgt_path_esc = tgt_path.replace('/', "\\/");
        out = replace_site_path_boundary(&out, &src_path_esc, &tgt_path_esc);
    }

    for (src_id, tgt_id) in lib_id_map {
        out = replace_ascii_case_insensitive(&out, src_id, tgt_id);
    }

    out
}

fn page_stem_from_welcome(welcome: &str) -> String {
    let file_name = welcome
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Home.aspx");
    file_name
        .strip_suffix(".aspx")
        .or_else(|| file_name.strip_suffix(".ASPX"))
        .unwrap_or(file_name)
        .to_string()
}

impl SpoClient {
    /// Get `SP.Web.RootFolder.WelcomePage` (e.g. `"SitePages/Home.aspx"`).
    pub async fn get_welcome_page(&self, site_url: &str) -> Result<String> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/RootFolder?$select=WelcomePage", base);
        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;
        let val: serde_json::Value =
            check_json_response(resp, "Error leyendo WelcomePage del sitio").await?;
        Ok(val
            .get("WelcomePage")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .trim_start_matches('/')
            .to_string())
    }

    /// Set `SP.Web.RootFolder.WelcomePage` (e.g. `"SitePages/Home.aspx"`).
    pub async fn set_welcome_page(&self, site_url: &str, welcome_page: &str) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/RootFolder", base);
        let clean_wp = welcome_page.trim().trim_start_matches('/');
        let body = json!({
            "__metadata": { "type": "SP.Folder" },
            "WelcomePage": clean_wp
        });
        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_VERBOSE)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .header("X-HTTP-Method", "MERGE")
                .header("IF-MATCH", "*")
                .json(&body)
        })
        .await?;
        let status = resp.status();
        if !status.is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error estableciendo WelcomePage '{}' ({}): {}",
                clean_wp,
                status,
                crate::api::truncate_error_body(&txt)
            ));
        }
        Ok(())
    }

    /// Copy the source site's modern home page (`WelcomePage`), its `SiteAssets/SitePages/<PageStem>` files,
    /// rewrite embedded site URLs & library GUIDs, save & publish via `/_api/sitepages/pages`, and set `WelcomePage`.
    pub async fn copy_homepage(
        &self,
        source_site_url: &str,
        target_site_url: &str,
        overwrite: bool,
    ) -> Result<CopyHomePageResult> {
        let src_parsed = validate_sharepoint_site_url(source_site_url)?;
        let tgt_parsed = validate_sharepoint_site_url(target_site_url)?;
        let src_base = source_site_url.trim().trim_end_matches('/');
        let tgt_base = target_site_url.trim().trim_end_matches('/');

        if canonical_site_url(src_base) == canonical_site_url(tgt_base) {
            return Err(anyhow!(
                "El sitio origen y el sitio destino no pueden ser el mismo ('{}')",
                src_base
            ));
        }

        let src_path = src_parsed.path().trim_end_matches('/');
        let tgt_path = tgt_parsed.path().trim_end_matches('/');

        let (src_wp_raw, prev_tgt_wp) = tokio::try_join!(
            self.get_welcome_page(src_base),
            self.get_welcome_page(tgt_base)
        )?;
        let src_welcome = if src_wp_raw.is_empty() {
            "SitePages/Home.aspx".to_string()
        } else {
            src_wp_raw
        };

        let src_page_srv_rel = format!("{}/{}", src_path, src_welcome.trim_start_matches('/'));
        let src_file_name = src_welcome
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("Home.aspx");
        let src_stem = page_stem_from_welcome(&src_welcome);

        // 1. Read source modern page fields via `/_api/sitepages/pages({id})`
        let src_id = self
            .read_page_item_id(src_base, &src_page_srv_rel)
            .await?
            .ok_or_else(|| {
                anyhow!(
                    "No se encontró el elemento de página de inicio '{}' en '{}'",
                    src_page_srv_rel,
                    src_base
                )
            })?;
        let src_fields = self.read_sitepage_by_id(src_base, src_id).await?;
        let page_title = src_fields
            .get("Title")
            .and_then(|v| v.as_str())
            .unwrap_or("Home")
            .to_string();
        let page_layout = src_fields
            .get("PageLayoutType")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Home")
            .to_string();

        // 2. Resolve or create target page in SitePages
        let mut tgt_welcome = if !prev_tgt_wp.is_empty()
            && prev_tgt_wp.to_ascii_lowercase().starts_with("sitepages/")
        {
            prev_tgt_wp.clone()
        } else {
            format!("SitePages/{}", src_file_name)
        };
        let tgt_page_srv_rel_initial = format!("{}/{}", tgt_path, tgt_welcome.trim_start_matches('/'));
        let tgt_id = match self.read_page_item_id(tgt_base, &tgt_page_srv_rel_initial).await? {
            Some(existing_id) => {
                if !overwrite {
                    return Err(anyhow!(
                        "La página destino '{}' ya existe y se especificó `--no-overwrite`",
                        tgt_welcome
                    ));
                }
                existing_id
            }
            None => {
                let (new_id, new_url) = self.create_modern_site_page(tgt_base, &page_layout).await?;
                if let Some(u) = new_url {
                    let clean_u = u.trim_start_matches('/');
                    if !clean_u.is_empty() {
                        tgt_welcome = clean_u.to_string();
                    }
                }
                new_id
            }
        };
        let tgt_stem = page_stem_from_welcome(&tgt_welcome);

        // 3. Copy SiteAssets/SitePages/<src_stem> -> SiteAssets/SitePages/<tgt_stem> (best-effort)
        let src_assets_folder = format!("{}/SiteAssets/SitePages/{}", src_path, src_stem);
        let mut assets_copied = false;
        if self.folder_exists(src_base, &src_assets_folder).await.unwrap_or(false) {
            let tgt_assets_base = format!("{}/SiteAssets", tgt_path);
            let tgt_assets_pages = format!("{}/SiteAssets/SitePages", tgt_path);
            let tgt_assets_folder = format!("{}/{}", tgt_assets_pages, tgt_stem);
            let _ = self.ensure_folder_srv_rel(tgt_base, &tgt_assets_base).await;
            let _ = self.ensure_folder_srv_rel(tgt_base, &tgt_assets_pages).await;
            let _ = self.ensure_folder_srv_rel(tgt_base, &tgt_assets_folder).await;
            if let Ok(children) = self.list_folder_children(src_base, &src_assets_folder, false).await {
                let mut copied_any = false;
                for item in children {
                    if !item.is_folder
                        && self
                            .copy_file_bytes_between_sites(
                                src_base,
                                &item.server_relative_url,
                                tgt_base,
                                &tgt_assets_folder,
                                &item.name,
                                overwrite,
                            )
                            .await
                            .is_ok()
                    {
                        copied_any = true;
                    }
                }
                assets_copied = copied_any;
            }
        }

        // 4. Rewrite URLs, SiteAssets stem, and library GUIDs
        let (src_libs_res, tgt_libs_res) = tokio::join!(
            self.get_document_libraries(src_base),
            self.get_document_libraries(tgt_base)
        );
        let lib_id_map = match (src_libs_res, tgt_libs_res) {
            (Ok(s), Ok(t)) => build_library_id_map(&s, &t),
            _ => Vec::new(),
        };

        let rewrite_field = |raw: &str| -> String {
            let mut s = rewrite_homepage_content(raw, src_base, tgt_base, &lib_id_map);
            if !src_stem.eq_ignore_ascii_case(&tgt_stem) {
                s = replace_ascii_case_insensitive(
                    &s,
                    &format!("SiteAssets/SitePages/{}", src_stem),
                    &format!("SiteAssets/SitePages/{}", tgt_stem),
                );
                s = replace_ascii_case_insensitive(
                    &s,
                    &format!("SiteAssets\\/SitePages\\/{}", src_stem),
                    &format!("SiteAssets\\/SitePages\\/{}", tgt_stem),
                );
            }
            s
        };

        let mut save_map = serde_json::Map::new();
        save_map.insert(
            "__metadata".to_string(),
            json!({ "type": "SP.Publishing.SitePage" }),
        );
        save_map.insert("Title".to_string(), json!(page_title));
        save_map.insert("PageLayoutType".to_string(), json!(page_layout));

        let mut rewritten_fields = 0usize;
        for field in ["CanvasContent1", "LayoutWebpartsContent"] {
            if let Some(raw) = src_fields.get(field).and_then(|v| v.as_str()) {
                let updated = rewrite_field(raw);
                if updated != raw {
                    rewritten_fields += 1;
                }
                save_map.insert(field.to_string(), json!(updated));
            }
        }
        if let Some(desc) = src_fields.get("Description").and_then(|v| v.as_str()) {
            if !desc.is_empty() {
                save_map.insert("Description".to_string(), json!(desc));
            }
        }
        if let Some(banner_val) = src_fields.get("BannerImageUrl") {
            if let Some(raw_str) = banner_val.as_str() {
                if !raw_str.is_empty() {
                    let updated = rewrite_field(raw_str);
                    if updated != raw_str {
                        rewritten_fields += 1;
                    }
                    save_map.insert("BannerImageUrl".to_string(), json!(updated));
                }
            } else if let Some(url_str) = banner_val.get("Url").and_then(|u| u.as_str()) {
                if !url_str.is_empty() {
                    let updated = rewrite_field(url_str);
                    if updated != url_str {
                        rewritten_fields += 1;
                    }
                    save_map.insert("BannerImageUrl".to_string(), json!(updated));
                }
            }
        }

        // 5. Checkout -> SavePage -> Publish via Modern SitePages REST API
        let tgt_page_srv_rel = format!("{}/{}", tgt_path, tgt_welcome.trim_start_matches('/'));
        if self
            .sitepage_post_action(tgt_base, tgt_id, "CheckoutPage", None)
            .await
            .is_err()
        {
            let _ = self.undo_checkout_file(tgt_base, &tgt_page_srv_rel).await;
            self.sitepage_post_action(tgt_base, tgt_id, "CheckoutPage", None)
                .await?;
        }
        self.sitepage_post_action(
            tgt_base,
            tgt_id,
            "SavePage",
            Some(serde_json::Value::Object(save_map)),
        )
        .await?;
        self.sitepage_post_action(tgt_base, tgt_id, "Publish", None)
            .await?;

        // 6. Ensure WelcomePage points to target page
        if !prev_tgt_wp.eq_ignore_ascii_case(&tgt_welcome) {
            self.set_welcome_page(tgt_base, &tgt_welcome).await?;
        }

        Ok(CopyHomePageResult {
            source_welcome_page: src_welcome,
            target_welcome_page: tgt_welcome,
            previous_target_welcome_page: prev_tgt_wp,
            assets_copied,
            rewritten_fields,
        })
    }

    async fn read_sitepage_by_id(
        &self,
        site_url: &str,
        page_id: i64,
    ) -> Result<serde_json::Value> {
        let token = self.token(site_url).await?;
        let url = format!("{}/_api/sitepages/pages({})", site_url, page_id);
        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;
        check_json_response(resp, "Error leyendo la página moderna origen").await
    }

    async fn read_page_item_id(&self, site_url: &str, page_srv_rel: &str) -> Result<Option<i64>> {
        let token = self.token(site_url).await?;
        let encoded = encode_odata_str(page_srv_rel);
        let url = format!(
            "{}/_api/web/GetFileByServerRelativePath(decodedurl='{}')/ListItemAllFields?$select=Id",
            site_url, encoded
        );
        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Ok(None);
        }
        let val: serde_json::Value = resp.json().await?;
        Ok(val.get("Id").and_then(|v| v.as_i64()))
    }

    async fn create_modern_site_page(
        &self,
        site_url: &str,
        page_layout: &str,
    ) -> Result<(i64, Option<String>)> {
        let token = self.token(site_url).await?;
        let url = format!("{}/_api/sitepages/pages", site_url);
        let body = json!({
            "__metadata": { "type": "SP.Publishing.SitePage" },
            "PageLayoutType": page_layout
        });
        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_VERBOSE)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .json(&body)
        })
        .await?;
        let status = resp.status();
        let val: serde_json::Value = if status.is_success() {
            resp.json().await?
        } else {
            let txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error creando página moderna en destino ({}): {}",
                status,
                crate::api::truncate_error_body(&txt)
            ));
        };
        let d = val.get("d").unwrap_or(&val);
        let id = d
            .get("Id")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| anyhow!("Respuesta inesperada al crear SitePage: falta Id"))?;
        let page_url = d
            .get("Url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        Ok((id, page_url))
    }

    async fn undo_checkout_file(&self, site_url: &str, file_srv_rel: &str) -> Result<()> {
        let token = self.token(site_url).await?;
        let encoded = encode_odata_str(file_srv_rel);
        let url = format!(
            "{}/_api/web/GetFileByServerRelativePath(decodedurl='{}')/UndoCheckOut()",
            site_url, encoded
        );
        let _ = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;
        Ok(())
    }

    async fn sitepage_post_action(
        &self,
        site_url: &str,
        page_id: i64,
        action: &str,
        body: Option<serde_json::Value>,
    ) -> Result<()> {
        let token = self.token(site_url).await?;
        let url = format!("{}/_api/sitepages/pages({})/{}", site_url, page_id, action);
        let resp = send_with_retry(|| {
            let mut req = self
                .http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_VERBOSE);
            if let Some(ref b) = body {
                req = req
                    .header("Content-Type", SPO_JSON_VERBOSE)
                    .header("IF-MATCH", "*")
                    .json(b);
            } else {
                req = req.header("Content-Length", "0");
            }
            req
        })
        .await?;
        let status = resp.status();
        if !status.is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error en sitepages/pages({})/{} ({}): {}",
                page_id,
                action,
                status,
                crate::api::truncate_error_body(&txt)
            ));
        }
        Ok(())
    }

    async fn ensure_folder_srv_rel(&self, site_url: &str, srv_rel: &str) -> Result<()> {
        if self.folder_exists(site_url, srv_rel).await.unwrap_or(false) {
            return Ok(());
        }
        let token = self.token(site_url).await?;
        let url = format!("{}/_api/web/folders", site_url);
        let body = json!({ "ServerRelativeUrl": srv_rel });
        let _ = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;
        Ok(())
    }

    async fn copy_file_bytes_between_sites(
        &self,
        src_site_url: &str,
        src_file_srv_rel: &str,
        tgt_site_url: &str,
        tgt_folder_srv_rel: &str,
        file_name: &str,
        overwrite: bool,
    ) -> Result<()> {
        let src_token = self.token(src_site_url).await?;
        let src_enc = encode_odata_str(src_file_srv_rel);
        let dl_url = format!(
            "{}/_api/web/GetFileByServerRelativePath(decodedurl='{}')/$value",
            src_site_url, src_enc
        );
        let dl_resp = send_with_retry(|| {
            self.http.get(&dl_url).bearer_auth(&src_token)
        })
        .await?;
        if !dl_resp.status().is_success() {
            return Err(anyhow!("Error descargando asset '{}'", src_file_srv_rel));
        }
        if let Some(len) = dl_resp.content_length() {
            if len > MAX_HOMEPAGE_ASSET_BYTES {
                return Err(anyhow!(
                    "Asset '{}' excede el tamaño máximo permitido ({} > {} bytes)",
                    src_file_srv_rel,
                    len,
                    MAX_HOMEPAGE_ASSET_BYTES
                ));
            }
        }
        let bytes = dl_resp.bytes().await?;
        if bytes.len() as u64 > MAX_HOMEPAGE_ASSET_BYTES {
            return Err(anyhow!(
                "Asset '{}' excede el tamaño máximo permitido ({} > {} bytes)",
                src_file_srv_rel,
                bytes.len(),
                MAX_HOMEPAGE_ASSET_BYTES
            ));
        }

        let tgt_token = self.token(tgt_site_url).await?;
        let tgt_folder_enc = encode_odata_str(tgt_folder_srv_rel);
        let tgt_file_enc = encode_odata_str(file_name);
        let up_url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/Files/add(url='{}',overwrite={})",
            tgt_site_url,
            tgt_folder_enc,
            tgt_file_enc,
            if overwrite { "true" } else { "false" }
        );
        let up_resp = send_with_retry(|| {
            self.http
                .post(&up_url)
                .bearer_auth(&tgt_token)
                .header("Accept", SPO_JSON_ACCEPT)
                .body(bytes.clone())
        })
        .await?;
        if !up_resp.status().is_success() {
            return Err(anyhow!("Error subiendo asset '{}' a destino", file_name));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rewrite_homepage_content_urls_paths_and_guids() {
        let src = "https://Contoso.SharePoint.com/sites/Obra";
        let tgt = "https://contoso.sharepoint.com/sites/NuevaObra";
        let map = vec![(
            "11111111-2222-3333-4444-555555555555".to_string(),
            "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_string(),
        )];

        let raw = r#"{"webUrl":"https://contoso.sharepoint.com/sites/Obra","escaped":"https:\/\/contoso.sharepoint.com\/sites\/Obra\/SiteAssets\/img.png","rel":"/sites/Obra/Documentos/Forms/AllItems.aspx","otherSite":"/sites/Obra2/Shared Documents","listId":"{11111111-2222-3333-4444-555555555555}"}"#;
        let out = rewrite_homepage_content(raw, src, tgt, &map);

        assert!(out.contains("https://contoso.sharepoint.com/sites/NuevaObra"));
        assert!(out.contains(r#"https:\/\/contoso.sharepoint.com\/sites\/NuevaObra\/SiteAssets\/img.png"#));
        assert!(out.contains("/sites/NuevaObra/Documentos/Forms/AllItems.aspx"));
        // Must NOT corrupt `/sites/Obra2`
        assert!(out.contains("/sites/Obra2/Shared Documents"));
        assert!(out.contains("{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}"));
        assert!(!out.contains("11111111-2222-3333-4444-555555555555"));
    }

    #[test]
    fn test_build_library_id_map_matches_default_and_titled_libraries() {
        let src_libs = vec![
            SpoLibrary {
                id: "11111111-1111-1111-1111-111111111111".to_string(),
                title: "Documentos".to_string(),
                server_relative_url: "/sites/Src/Shared Documents".to_string(),
                item_count: 1,
                is_default_documents: true,
                exclude_from_offline_client: false,
                views_total: 1,
                views_hiding_shortcut: 0,
                views_hiding_sync: 0,
                shortcut_button_hidden: false,
            },
            SpoLibrary {
                id: "22222222-2222-2222-2222-222222222222".to_string(),
                title: "Planos".to_string(),
                server_relative_url: "/sites/Src/Planos".to_string(),
                item_count: 1,
                is_default_documents: false,
                exclude_from_offline_client: false,
                views_total: 1,
                views_hiding_shortcut: 0,
                views_hiding_sync: 0,
                shortcut_button_hidden: false,
            },
        ];
        let tgt_libs = vec![
            SpoLibrary {
                id: "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa".to_string(),
                title: "Documents".to_string(),
                server_relative_url: "/sites/Tgt/Shared Documents".to_string(),
                item_count: 0,
                is_default_documents: true,
                exclude_from_offline_client: false,
                views_total: 1,
                views_hiding_shortcut: 0,
                views_hiding_sync: 0,
                shortcut_button_hidden: false,
            },
            SpoLibrary {
                id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string(),
                title: "planos".to_string(),
                server_relative_url: "/sites/Tgt/Planos".to_string(),
                item_count: 0,
                is_default_documents: false,
                exclude_from_offline_client: false,
                views_total: 1,
                views_hiding_shortcut: 0,
                views_hiding_sync: 0,
                shortcut_button_hidden: false,
            },
        ];

        let map = build_library_id_map(&src_libs, &tgt_libs);
        assert_eq!(map.len(), 2);
        assert_eq!(
            map[0],
            (
                "11111111-1111-1111-1111-111111111111".to_string(),
                "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa".to_string()
            )
        );
        assert_eq!(
            map[1],
            (
                "22222222-2222-2222-2222-222222222222".to_string(),
                "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string()
            )
        );
    }
}
