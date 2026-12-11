use crate::api::spo::{
    BasePermissionsMask, SpoClient, SpoValueList, SPO_JSON_ACCEPT, SPO_JSON_CONTENT,
    SPO_JSON_VERBOSE,
};
pub use crate::api::spo_views::{
    SpoLibraryView, SHORTCUT_COMMAND_BAR_KEYS, SYNC_BUTTON_COMMAND_BAR_KEYS, SYNC_COMMAND_BAR_KEYS,
};
use crate::api::{check_json_response, send_with_retry};
use crate::models::{FolderAncestorInfo, FolderPermissionEntry, SpoFolder, SpoLibrary, SpoRoleDefinition};
use anyhow::{anyhow, Result};
use serde::Deserialize;
use serde_json::json;

const SYSTEM_LIBRARY_TITLES: &[&str] = &[
    "Style Library",
    "Biblioteca de estilos",
    "Site Assets",
    "Activos del sitio",
    "Site Pages",
    "Páginas del sitio",
    "Form Templates",
    "Plantillas de formulario",
    "Preservation Hold Library",
    "Biblioteca de conservación",
    "Biblioteca de retención",
    "Site Collection Documents",
    "Documentos de colección de sitios",
    "Documentos de la colección de sitios",
    "Site Collection Images",
    "Imágenes de colección de sitios",
    "Imágenes de la colección de sitios",
];

const SYSTEM_LIBRARY_URL_SEGMENTS: &[&str] = &[
    "Style Library",
    "SiteAssets",
    "SitePages",
    "FormServerTemplates",
    "PreservationHoldLibrary",
    "SiteCollectionDocuments",
    "SiteCollectionImages",
    "ConvertedForms",
];

#[derive(Debug, Deserialize)]
struct RawList {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "BaseTemplate")]
    base_template: i32,
    #[serde(rename = "Hidden", default)]
    hidden: bool,
    #[serde(rename = "ItemCount", default)]
    item_count: i64,
    #[serde(rename = "ExcludeFromOfflineClient", default)]
    exclude_from_offline_client: bool,
    #[serde(rename = "RootFolder")]
    root_folder: Option<RawRootFolder>,
}

#[derive(Debug, Deserialize)]
struct RawOfflineSyncFlag {
    #[serde(rename = "ExcludeFromOfflineClient", default)]
    exclude_from_offline_client: bool,
}

#[derive(Debug, Deserialize)]
struct RawRootFolder {
    #[serde(rename = "ServerRelativeUrl")]
    server_relative_url: String,
}

#[derive(Debug, Deserialize)]
struct RawFolder {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "ServerRelativeUrl")]
    server_relative_url: String,
    #[serde(rename = "ItemCount", default)]
    item_count: i64,
    #[serde(rename = "ListItemAllFields")]
    list_item_all_fields: Option<RawFolderListItem>,
}

#[derive(Debug, Deserialize)]
struct RawFolderListItem {
    #[serde(rename = "Id")]
    id: Option<i64>,
    #[serde(rename = "HasUniqueRoleAssignments", default)]
    has_unique_role_assignments: bool,
}

#[derive(Debug, Deserialize)]
struct RawRoleDefinition {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Description")]
    description: Option<String>,
    #[serde(rename = "RoleTypeKind", default)]
    role_type_kind: i32,
    #[serde(rename = "Order", default)]
    order: i32,
    #[serde(rename = "Hidden", default)]
    hidden: bool,
    #[serde(rename = "BasePermissions", default)]
    base_permissions: Option<BasePermissionsMask>,
}

pub(crate) fn build_create_role_definition_payload(
    name: &str,
    description: &str,
    order: i32,
    base_permissions_high: u64,
    base_permissions_low: u64,
) -> serde_json::Value {
    let effective_order = if order <= 0 { i32::MAX } else { order };
    json!({
        "__metadata": { "type": "SP.RoleDefinition" },
        "Name": name,
        "Description": description,
        "Order": effective_order,
        "BasePermissions": {
            "__metadata": { "type": "SP.BasePermissions" },
            "High": base_permissions_high.to_string(),
            "Low": base_permissions_low.to_string()
        }
    })
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawItemRoleAssignment {
    #[serde(rename = "Member")]
    member: Option<RawPrincipalMember>,
    #[serde(rename = "RoleDefinitionBindings", default)]
    role_definition_bindings: Vec<RawRoleDefName>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawPrincipalMember {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "LoginName")]
    login_name: Option<String>,
    #[serde(rename = "PrincipalType", default)]
    principal_type: i32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawRoleDefName {
    #[serde(rename = "Name")]
    name: String,
}

impl SpoClient {
    /// Detect system/template SharePoint libraries across languages via title and language-independent URL segment.
    pub(crate) fn is_system_library(title: &str, server_relative_url: &str) -> bool {
        let trimmed_url = server_relative_url.trim_end_matches('/');
        let lower_url = trimmed_url.to_lowercase();
        if lower_url.ends_with("/_catalogs") || lower_url.contains("/_catalogs/") {
            return true;
        }
        let clean_title = title.trim();
        if SYSTEM_LIBRARY_TITLES
            .iter()
            .any(|sys| sys.eq_ignore_ascii_case(clean_title))
        {
            return true;
        }
        let last_segment = trimmed_url.rsplit('/').next().unwrap_or("");
        SYSTEM_LIBRARY_URL_SEGMENTS
            .iter()
            .any(|seg| seg.eq_ignore_ascii_case(last_segment))
    }

    /// List non-system Document Libraries (`BaseTemplate == 101`) in a site.
    pub async fn get_document_libraries(&self, site_url: &str) -> Result<Vec<SpoLibrary>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/lists?$select=Id,Title,BaseTemplate,Hidden,ItemCount,ExcludeFromOfflineClient,RootFolder/ServerRelativeUrl&$expand=RootFolder&$filter=BaseTemplate eq 101 and Hidden eq false",
            base
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: SpoValueList<RawList> =
            check_json_response(resp, "Error listando bibliotecas del sitio").await?;

        let mut libs: Vec<SpoLibrary> = raw
            .value
            .into_iter()
            .filter(|l| l.base_template == 101 && !l.hidden)
            .filter_map(|l| {
                let srv_url = l.root_folder?.server_relative_url;
                if Self::is_system_library(&l.title, &srv_url) {
                    return None;
                }
                let is_default = srv_url.ends_with("/Shared Documents")
                    || l.title.eq_ignore_ascii_case("Documents")
                    || l.title.eq_ignore_ascii_case("Documentos")
                    || l.title.eq_ignore_ascii_case("Documentos compartidos");
                Some(SpoLibrary {
                    id: l.id,
                    title: l.title,
                    server_relative_url: srv_url,
                    item_count: l.item_count,
                    is_default_documents: is_default,
                    exclude_from_offline_client: l.exclude_from_offline_client,
                    views_total: 0,
                    views_hiding_shortcut: 0,
                    views_hiding_sync: 0,
                    shortcut_button_hidden: false,
                })
            })
            .collect();

        libs.sort_by(|a, b| {
            b.is_default_documents
                .cmp(&a.is_default_documents)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        Ok(libs)
    }

    /// Resolve a library by title, or automatically map "Documents"/"Documentos" to the site's default Documents library.
    pub async fn resolve_library(&self, site_url: &str, library_name: &str) -> Result<SpoLibrary> {
        let libs = self.get_document_libraries(site_url).await?;
        let trimmed = library_name.trim();
        let is_generic_docs = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("Documents")
            || trimmed.eq_ignore_ascii_case("Documentos")
            || trimmed.eq_ignore_ascii_case("Shared Documents")
            || trimmed.eq_ignore_ascii_case("Documentos compartidos");

        if let Some(exact) = libs.iter().find(|l| l.title.eq_ignore_ascii_case(trimmed)) {
            return Ok(exact.clone());
        }

        if is_generic_docs {
            if let Some(def) = libs
                .iter()
                .find(|l| l.is_default_documents)
                .or_else(|| libs.first())
            {
                return Ok(def.clone());
            }
        }

        Err(anyhow!(
            "No se encontró la biblioteca '{}' en '{}'",
            library_name,
            site_url
        ))
    }

    /// Create a new Document Library (`BaseTemplate: 101`) in the site.
    pub async fn create_document_library(
        &self,
        site_url: &str,
        title: &str,
        description: &str,
    ) -> Result<SpoLibrary> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/lists", base);
        let body = json!({
            "BaseTemplate": 101,
            "Title": title,
            "Description": description
        });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error creando biblioteca '{}': {}",
                title,
                err_txt
            ));
        }

        self.resolve_library(site_url, title).await
    }

    pub async fn delete_document_library(&self, site_url: &str, library_id: &str) -> Result<()> {
        let library_id = crate::api::validate_guid(library_id)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/lists(guid'{}')", base, library_id);

        let resp = send_with_retry(|| {
            self.http
                .delete(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("X-HTTP-Method", "DELETE")
                .header("If-Match", "*")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error eliminando biblioteca {}: {}",
                library_id,
                err_txt
            ));
        }
        Ok(())
    }

    /// Read the current `ExcludeFromOfflineClient` flag of a Document Library.
    pub async fn get_library_offline_sync(
        &self,
        site_url: &str,
        library_id: &str,
    ) -> Result<bool> {
        let library_id = crate::api::validate_guid(library_id)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/lists(guid'{}')?$select=ExcludeFromOfflineClient",
            base, library_id
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: RawOfflineSyncFlag = check_json_response(
            resp,
            &format!("Error leyendo ExcludeFromOfflineClient de biblioteca '{}'", library_id),
        )
        .await?;
        Ok(raw.exclude_from_offline_client)
    }

    /// Enable (`exclude=false`) or disable (`exclude=true`) offline sync / OneDrive shortcuts for a Document Library.
    pub async fn set_library_offline_sync(
        &self,
        site_url: &str,
        library_id: &str,
        exclude: bool,
    ) -> Result<()> {
        let library_id = crate::api::validate_guid(library_id)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/lists(guid'{}')", base, library_id);
        let payload = serde_json::to_string(&json!({
            "__metadata": { "type": "SP.List" },
            "ExcludeFromOfflineClient": exclude
        }))?;

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_VERBOSE)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .header("X-HTTP-Method", "MERGE")
                .header("If-Match", "*")
                .body(payload.clone())
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error actualizando ExcludeFromOfflineClient={} en biblioteca '{}' (HTTP {}): {}",
                exclude,
                library_id,
                status,
                err_txt
            ));
        }
        Ok(())
    }

    /// List folders inside a library (or inside a subfolder relative path) along with their permission status.
    pub async fn list_folders(
        &self,
        site_url: &str,
        library_name: &str,
        relative_subpath: Option<&str>,
    ) -> Result<Vec<SpoFolder>> {
        if let Some(sub) = relative_subpath {
            crate::api::validate_relative_folder_path(sub)?;
        }
        let lib = self.resolve_library(site_url, library_name).await?;
        let lib_root = lib.server_relative_url.trim_end_matches('/');
        let target_folder_url = match relative_subpath.map(|s| s.trim_matches('/')).filter(|s| !s.is_empty()) {
            Some(sub) => format!("{}/{}", lib_root, sub),
            None => lib_root.to_string(),
        };

        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/Folders?$select=Name,ServerRelativeUrl,ItemCount,ListItemAllFields/Id,ListItemAllFields/HasUniqueRoleAssignments&$expand=ListItemAllFields",
            base,
            crate::api::encode_odata_str(&target_folder_url)
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: SpoValueList<RawFolder> =
            check_json_response(resp, "Error listando carpetas").await?;

        let mut out = Vec::new();
        for f in raw.value {
            if f.name.eq_ignore_ascii_case("Forms") || f.name.starts_with('_') {
                continue;
            }
            let rel = f
                .server_relative_url
                .strip_prefix(lib_root)
                .unwrap_or(&f.server_relative_url)
                .trim_start_matches('/')
                .to_string();

            let item_id = f.list_item_all_fields.as_ref().and_then(|li| li.id);
            let has_unique = f
                .list_item_all_fields
                .as_ref()
                .map(|li| li.has_unique_role_assignments)
                .unwrap_or(false);

            let role_assignments = if has_unique {
                self.get_folder_role_assignments(site_url, &f.server_relative_url)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            out.push(SpoFolder {
                name: f.name,
                server_relative_url: f.server_relative_url,
                relative_path: rel,
                item_id,
                item_count: f.item_count,
                has_unique_role_assignments: has_unique,
                role_assignments,
            });
        }

        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    }

    /// Fetch `HasUniqueRoleAssignments` and effective role assignments for a Document Library root.
    pub async fn get_library_inheritance_info(
        &self,
        site_url: &str,
        library_id: &str,
        library_title: &str,
        root_url: &str,
    ) -> Result<FolderAncestorInfo> {
        let library_id = crate::api::validate_guid(library_id)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let uniq_url = format!(
            "{}/_api/web/lists(guid'{}')?$select=HasUniqueRoleAssignments",
            base, library_id
        );
        let roles_url = format!(
            "{}/_api/web/lists(guid'{}')/RoleAssignments?$expand=Member,RoleDefinitionBindings",
            base, library_id
        );

        let (uniq_resp, roles_resp) = tokio::try_join!(
            send_with_retry(|| {
                self.http
                    .get(&uniq_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            }),
            send_with_retry(|| {
                self.http
                    .get(&roles_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
        )?;

        let has_unique = if uniq_resp.status().is_success() {
            uniq_resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v.get("HasUniqueRoleAssignments").and_then(|b| b.as_bool()))
                .unwrap_or(false)
        } else {
            false
        };

        let role_assignments = if roles_resp.status().is_success() {
            roles_resp
                .json::<SpoValueList<RawItemRoleAssignment>>()
                .await
                .map(|list| Self::parse_item_role_assignments(list.value))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        Ok(FolderAncestorInfo {
            relative_path: String::new(),
            name: library_title.to_string(),
            server_relative_url: root_url.to_string(),
            has_unique_role_assignments: has_unique,
            role_assignments,
        })
    }

    /// Fetch `HasUniqueRoleAssignments` and effective role assignments for a folder relative path.
    pub async fn get_folder_inheritance_info(
        &self,
        site_url: &str,
        library_root: &str,
        relative_path: &str,
    ) -> Result<FolderAncestorInfo> {
        crate::api::validate_relative_folder_path(relative_path)?;
        let clean_rel = relative_path.trim_matches('/');
        let srv_url = format!("{}/{}", library_root.trim_end_matches('/'), clean_rel);
        let name = clean_rel.rsplit('/').next().unwrap_or(clean_rel).to_string();

        let (has_unique_res, roles_res) = tokio::join!(
            self.folder_has_unique_roles(site_url, &srv_url),
            self.get_folder_role_assignments(site_url, &srv_url)
        );

        Ok(FolderAncestorInfo {
            relative_path: clean_rel.to_string(),
            name,
            server_relative_url: srv_url,
            has_unique_role_assignments: has_unique_res.unwrap_or(false),
            role_assignments: roles_res.unwrap_or_default(),
        })
    }

    /// Return the full security ancestor chain (`[Library, L1, L1/L2, ...]`) for `relative_subpath`.
    pub async fn get_folder_inheritance_chain(
        &self,
        site_url: &str,
        library_name: &str,
        relative_subpath: Option<&str>,
    ) -> Result<Vec<FolderAncestorInfo>> {
        let lib = self.resolve_library(site_url, library_name).await?;
        let lib_root = lib.server_relative_url.trim_end_matches('/').to_string();
        let clean_sub = relative_subpath.unwrap_or("").trim_matches('/');

        let mut prefixes = Vec::new();
        if !clean_sub.is_empty() {
            let mut acc = String::new();
            for seg in clean_sub.split('/').filter(|s| !s.is_empty()) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(seg);
                prefixes.push(acc.clone());
            }
        }

        let root_fut = self.get_library_inheritance_info(
            site_url,
            &lib.id,
            &lib.title,
            &lib.server_relative_url,
        );
        let ancestors_fut = futures::future::try_join_all(prefixes.iter().map(|rel| {
            let root_ref = lib_root.as_str();
            async move { self.get_folder_inheritance_info(site_url, root_ref, rel).await }
        }));

        let (root_info, folder_infos) = tokio::try_join!(root_fut, ancestors_fut)?;
        let mut chain = Vec::with_capacity(1 + folder_infos.len());
        chain.push(root_info);
        chain.extend(folder_infos);
        Ok(chain)
    }

    /// Fetch both the ancestor inheritance chain and child folders for a library/subpath concurrently.
    pub async fn list_folders_with_context(
        &self,
        site_url: &str,
        library_name: &str,
        relative_subpath: Option<&str>,
    ) -> Result<(Vec<FolderAncestorInfo>, Vec<SpoFolder>)> {
        tokio::try_join!(
            self.get_folder_inheritance_chain(site_url, library_name, relative_subpath),
            self.list_folders(site_url, library_name, relative_subpath)
        )
    }

    /// Create a folder path hierarchically (creating parent segments top-down if needed).
    /// Returns `(final_server_relative_url, created_new)`.
    pub async fn ensure_folder_path(
        &self,
        site_url: &str,
        library_name: &str,
        relative_folder_path: &str,
    ) -> Result<(String, bool)> {
        crate::api::validate_relative_folder_path(relative_folder_path)?;
        let lib = self.resolve_library(site_url, library_name).await?;
        let lib_root = lib.server_relative_url.trim_end_matches('/');
        let clean_rel = relative_folder_path.trim_matches('/');
        if clean_rel.is_empty() {
            return Ok((lib_root.to_string(), false));
        }

        let mut current_path = lib_root.to_string();
        let mut created_leaf = false;

        for segment in clean_rel.split('/').filter(|s| !s.is_empty()) {
            current_path = format!("{}/{}", current_path, segment);
            if self.ensure_single_folder(site_url, &current_path).await? {
                created_leaf = true;
            }
        }

        Ok((current_path, created_leaf))
    }

    /// Ensure a single folder exists at `server_relative_url`, creating it via `addUsingPath` if missing.
    /// Returns `Ok(true)` if the folder was created or `Ok(false)` if it already existed.
    pub async fn ensure_single_folder(
        &self,
        site_url: &str,
        server_relative_url: &str,
    ) -> Result<bool> {
        if self
            .folder_exists(site_url, server_relative_url)
            .await
            .unwrap_or(false)
        {
            return Ok(false);
        }

        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let add_url = format!(
            "{}/_api/web/folders/addUsingPath(DecodedUrl='{}',overwrite=false)",
            base,
            crate::api::encode_odata_str(server_relative_url)
        );
        let resp = send_with_retry(|| {
            self.http
                .post(&add_url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;
        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error creando carpeta '{}': {}",
                server_relative_url,
                err_txt
            ));
        }
        Ok(true)
    }

    async fn item_exists_by_path(
        &self,
        site_url: &str,
        endpoint_fn: &str,
        server_relative_url: &str,
    ) -> Result<bool> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/{}(decodedurl='{}')?$select=Exists",
            base,
            endpoint_fn,
            crate::api::encode_odata_str(server_relative_url)
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(false);
        }
        let val: serde_json::Value = resp.json().await?;
        Ok(val.get("Exists").and_then(|v| v.as_bool()).unwrap_or(true))
    }

    pub async fn folder_exists(&self, site_url: &str, server_relative_url: &str) -> Result<bool> {
        self.item_exists_by_path(site_url, "GetFolderByServerRelativePath", server_relative_url)
            .await
    }

    /// Check whether a file exists at `server_relative_url` in the given SharePoint site.
    pub async fn file_exists(&self, site_url: &str, server_relative_url: &str) -> Result<bool> {
        self.item_exists_by_path(site_url, "GetFileByServerRelativePath", server_relative_url)
            .await
    }

    async fn delete_item_by_path(
        &self,
        site_url: &str,
        endpoint_fn: &str,
        server_relative_url: &str,
        label: &str,
    ) -> Result<()> {
        crate::api::validate_server_relative_url(server_relative_url)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/{}(decodedurl='{}')",
            base,
            endpoint_fn,
            crate::api::encode_odata_str(server_relative_url)
        );

        let resp = send_with_retry(|| {
            self.http
                .delete(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("X-HTTP-Method", "DELETE")
                .header("If-Match", "*")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error eliminando {} '{}': {}",
                label,
                server_relative_url,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    pub async fn delete_folder(&self, site_url: &str, server_relative_url: &str) -> Result<()> {
        self.delete_item_by_path(
            site_url,
            "GetFolderByServerRelativePath",
            server_relative_url,
            "carpeta",
        )
        .await
    }

    pub async fn delete_file(&self, site_url: &str, server_relative_url: &str) -> Result<()> {
        self.delete_item_by_path(
            site_url,
            "GetFileByServerRelativePath",
            server_relative_url,
            "archivo",
        )
        .await
    }

    /// Check if a folder currently has unique role assignments (`HasUniqueRoleAssignments`).
    pub async fn folder_has_unique_roles(
        &self,
        site_url: &str,
        server_relative_url: &str,
    ) -> Result<bool> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields?$select=HasUniqueRoleAssignments",
            base,
            crate::api::encode_odata_str(server_relative_url)
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(false);
        }
        let val: serde_json::Value = resp.json().await?;
        Ok(val
            .get("HasUniqueRoleAssignments")
            .and_then(|v| v.as_bool())
            .unwrap_or(false))
    }

    /// Get detailed role assignments for a specific folder or file server-relative URL.
    pub async fn get_folder_role_assignments(
        &self,
        site_url: &str,
        server_relative_url: &str,
    ) -> Result<Vec<FolderPermissionEntry>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields/RoleAssignments?$expand=Member,RoleDefinitionBindings",
            base,
            crate::api::encode_odata_str(server_relative_url)
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(Vec::new());
        }

        let list: SpoValueList<RawItemRoleAssignment> = resp.json().await?;
        Ok(Self::parse_item_role_assignments(list.value))
    }

    pub(crate) fn parse_item_role_assignments(
        raw_list: Vec<RawItemRoleAssignment>,
    ) -> Vec<FolderPermissionEntry> {
        let mut out = Vec::new();
        for ra in raw_list {
            if let Some(member) = ra.member {
                if member.title.starts_with("SharingLinks") {
                    continue;
                }
                let roles: Vec<String> = ra
                    .role_definition_bindings
                    .into_iter()
                    .map(|r| r.name)
                    .filter(|n| n != "Limited Access" && n != "Acceso limitado")
                    .collect();
                if roles.is_empty() {
                    continue;
                }
                let p_type = match member.principal_type {
                    8 => "SharePointGroup",
                    4 => "SecurityGroup",
                    _ => "User",
                }
                .to_string();
                out.push(FolderPermissionEntry {
                    principal_id: member.id,
                    principal_title: member.title.clone(),
                    principal_login_name: member.login_name.unwrap_or(member.title),
                    principal_type: p_type,
                    roles,
                });
            }
        }
        out
    }

    /// Break role inheritance on a folder (`ListItemAllFields/breakroleinheritance`).
    pub async fn break_folder_inheritance(
        &self,
        site_url: &str,
        server_relative_url: &str,
        copy_role_assignments: bool,
        clear_subscopes: bool,
    ) -> Result<()> {
        crate::api::validate_server_relative_url(server_relative_url)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields/breakroleinheritance(copyRoleAssignments={},clearSubscopes={})",
            base,
            crate::api::encode_odata_str(server_relative_url),
            copy_role_assignments,
            clear_subscopes
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error rompiendo herencia en '{}': {}",
                server_relative_url,
                err_txt
            ));
        }
        Ok(())
    }

    /// Reset role inheritance on a folder (`ListItemAllFields/resetroleinheritance`).
    pub async fn reset_folder_inheritance(
        &self,
        site_url: &str,
        server_relative_url: &str,
    ) -> Result<()> {
        crate::api::validate_server_relative_url(server_relative_url)?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields/resetroleinheritance",
            base,
            crate::api::encode_odata_str(server_relative_url)
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error restaurando herencia en '{}': {}",
                server_relative_url,
                err_txt
            ));
        }
        Ok(())
    }

    /// Retrieve all Role Definitions (Permission Levels) in the site.
    pub async fn get_role_definitions(&self, site_url: &str) -> Result<Vec<SpoRoleDefinition>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/roledefinitions?$select=Id,Name,Description,RoleTypeKind,Order,Hidden,BasePermissions",
            base
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: SpoValueList<RawRoleDefinition> =
            check_json_response(resp, "Error obteniendo RoleDefinitions del sitio").await?;

        Ok(raw
            .value
            .into_iter()
            .map(|r| SpoRoleDefinition {
                id: r.id,
                name: r.name,
                description: r.description.unwrap_or_default(),
                role_type_kind: r.role_type_kind,
                hidden: r.hidden,
                order: r.order,
                base_permissions_high: r
                    .base_permissions
                    .as_ref()
                    .map(|bp| bp.high_u64())
                    .unwrap_or(0),
                base_permissions_low: r
                    .base_permissions
                    .as_ref()
                    .map(|bp| bp.low_u64())
                    .unwrap_or(0),
            })
            .collect())
    }

    /// Create a custom SharePoint Role Definition (Permission Level) on a site.
    pub async fn create_role_definition(
        &self,
        site_url: &str,
        name: &str,
        description: &str,
        order: i32,
        base_permissions_high: u64,
        base_permissions_low: u64,
    ) -> Result<SpoRoleDefinition> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/roledefinitions", base);
        let body = build_create_role_definition_payload(
            name,
            description,
            order,
            base_permissions_high,
            base_permissions_low,
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .json(&body)
        })
        .await?;

        let raw: RawRoleDefinition = check_json_response(
            resp,
            &format!("Error creando nivel de permiso '{}'", name),
        )
        .await?;

        let (high, low) = match raw.base_permissions {
            Some(bp) => (bp.high_u64(), bp.low_u64()),
            None => (base_permissions_high, base_permissions_low),
        };

        Ok(SpoRoleDefinition {
            id: raw.id,
            name: raw.name,
            description: raw.description.unwrap_or_else(|| description.to_string()),
            role_type_kind: raw.role_type_kind,
            hidden: raw.hidden,
            order: raw.order,
            base_permissions_high: high,
            base_permissions_low: low,
        })
    }

    /// Delete a SharePoint Role Definition (Permission Level) by ID (used for SQLite LIFO rollback).
    pub async fn delete_role_definition(&self, site_url: &str, role_def_id: i64) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/roledefinitions({})", base, role_def_id);

        let resp = send_with_retry(|| {
            self.http
                .delete(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("X-HTTP-Method", "DELETE")
                .header("If-Match", "*")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error eliminando nivel de permiso {}: {}",
                role_def_id,
                err_txt
            ));
        }
        Ok(())
    }

    /// Update a custom SharePoint Role Definition (Permission Level) by ID (`X-HTTP-Method: MERGE`).
    #[allow(clippy::too_many_arguments)]
    pub async fn update_role_definition(
        &self,
        site_url: &str,
        role_def_id: i64,
        name: &str,
        description: &str,
        order: i32,
        base_permissions_high: u64,
        base_permissions_low: u64,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/roledefinitions({})", base, role_def_id);
        let body = build_create_role_definition_payload(
            name,
            description,
            order,
            base_permissions_high,
            base_permissions_low,
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .header("X-HTTP-Method", "MERGE")
                .header("If-Match", "*")
                .json(&body)
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error actualizando nivel de permiso {} ('{}'): {}",
                role_def_id,
                name,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Language-independent Role Definition resolver: matches exact name, `RoleTypeKind`, or cross-language built-in names.
    pub async fn resolve_role_definition(
        &self,
        site_url: &str,
        role_name: &str,
    ) -> Result<SpoRoleDefinition> {
        let defs = self.get_role_definitions(site_url).await?;
        let clean = role_name.trim();

        if let Some(exact) = defs.iter().find(|d| d.name.eq_ignore_ascii_case(clean)) {
            return Ok(exact.clone());
        }

        let target_kind = Self::role_name_to_kind(clean);
        if let Some(kind) = target_kind {
            if let Some(found) = defs.iter().find(|d| d.role_type_kind == kind) {
                return Ok(found.clone());
            }
        }

        if let Some(equiv) = defs.iter().find(|d| role_names_equivalent(&d.name, clean)) {
            return Ok(equiv.clone());
        }

        Err(anyhow!(
            "No se encontró el nivel de permiso '{}' en '{}'",
            role_name,
            site_url
        ))
    }

    pub fn role_name_to_kind(role_name: &str) -> Option<i32> {
        match role_name.trim().to_lowercase().as_str() {
            "read" | "leer" | "lectura" | "reader" => Some(2),
            "contribute" | "colaborar" | "colaboración" | "contributor" => Some(3),
            "edit" | "editar" | "edición" | "edicion" | "design" | "diseño" => Some(4),
            "full control" | "fullcontrol" | "control total" | "admin" | "administrator" => Some(5),
            "restricted view"
            | "vista restringida"
            | "restricted read"
            | "lectura restringida"
            | "restrictedreader" => Some(8),
            _ => None,
        }
    }

    /// Grant a Role Definition (`role_def_id`) to a Principal (`principal_id`) on a folder.
    async fn mutate_role_assignment(
        &self,
        site_url: &str,
        scope_path: &str,
        action: &str,
        principal_id: i64,
        role_def_id: i64,
        err_context: &str,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/{}/roleassignments/{}(principalid={},roledefid={})",
            base, scope_path, action, principal_id, role_def_id
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "{}: {}",
                err_context,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    pub async fn add_folder_role_assignment(
        &self,
        site_url: &str,
        server_relative_url: &str,
        principal_id: i64,
        role_def_id: i64,
    ) -> Result<()> {
        crate::api::validate_server_relative_url(server_relative_url)?;
        let scope = format!(
            "GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields",
            crate::api::encode_odata_str(server_relative_url)
        );
        self.mutate_role_assignment(
            site_url,
            &scope,
            "addroleassignment",
            principal_id,
            role_def_id,
            &format!(
                "Error asignando rol {} al principal {} en '{}'",
                role_def_id, principal_id, server_relative_url
            ),
        )
        .await
    }

    /// Remove a Role Definition (`role_def_id`) from a Principal (`principal_id`) on a folder.
    pub async fn remove_folder_role_assignment(
        &self,
        site_url: &str,
        server_relative_url: &str,
        principal_id: i64,
        role_def_id: i64,
    ) -> Result<()> {
        crate::api::validate_server_relative_url(server_relative_url)?;
        let scope = format!(
            "GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields",
            crate::api::encode_odata_str(server_relative_url)
        );
        self.mutate_role_assignment(
            site_url,
            &scope,
            "removeroleassignment",
            principal_id,
            role_def_id,
            &format!(
                "Error removiendo rol {} del principal {} en '{}'",
                role_def_id, principal_id, server_relative_url
            ),
        )
        .await
    }

    /// Grant a Role Definition to a Principal at the site (web) level.
    pub async fn add_site_role_assignment(
        &self,
        site_url: &str,
        principal_id: i64,
        role_def_id: i64,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/roleassignments/addroleassignment(principalid={},roledefid={})",
            base, principal_id, role_def_id
        );
        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;
        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error asignando rol de sitio {} al principal {}: {}",
                role_def_id,
                principal_id,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Remove a Role Definition from a Principal at the site (web) level.
    pub async fn remove_site_role_assignment(
        &self,
        site_url: &str,
        principal_id: i64,
        role_def_id: i64,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/roleassignments/removeroleassignment(principalid={},roledefid={})",
            base, principal_id, role_def_id
        );
        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;
        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error removiendo rol de sitio {} del principal {}: {}",
                role_def_id,
                principal_id,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Check if a document library (`SP.List`) currently has unique role assignments (`HasUniqueRoleAssignments`).
    pub async fn library_has_unique_roles(&self, site_url: &str, library_id: &str) -> Result<bool> {
        let valid_id = crate::api::validate_guid(library_id)?.to_string();
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/lists(guid'{}')?$select=HasUniqueRoleAssignments",
            base, valid_id
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(false);
        }
        let val: serde_json::Value = resp.json().await?;
        Ok(val
            .get("HasUniqueRoleAssignments")
            .and_then(|v| v.as_bool())
            .unwrap_or(false))
    }

    /// Get detailed role assignments for a document library (`SP.List`).
    pub async fn get_library_role_assignments(
        &self,
        site_url: &str,
        library_id: &str,
    ) -> Result<Vec<FolderPermissionEntry>> {
        let valid_id = crate::api::validate_guid(library_id)?.to_string();
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/lists(guid'{}')/roleassignments?$expand=Member,RoleDefinitionBindings",
            base, valid_id
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let list: SpoValueList<RawItemRoleAssignment> = check_json_response(
            resp,
            &format!("Error obteniendo permisos de la biblioteca '{}'", library_id),
        )
        .await?;

        Ok(Self::parse_item_role_assignments(list.value))
    }

    /// Break role inheritance on a document library (`lists(guid'...')/breakroleinheritance`).
    pub async fn break_library_inheritance(
        &self,
        site_url: &str,
        library_id: &str,
        copy_role_assignments: bool,
        clear_subscopes: bool,
    ) -> Result<()> {
        let valid_id = crate::api::validate_guid(library_id)?.to_string();
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/lists(guid'{}')/breakroleinheritance(copyRoleAssignments={},clearSubscopes={})",
            base, valid_id, copy_role_assignments, clear_subscopes
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error rompiendo herencia en biblioteca '{}': {}",
                library_id,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Reset role inheritance on a document library (`lists(guid'...')/resetroleinheritance`).
    pub async fn reset_library_inheritance(
        &self,
        site_url: &str,
        library_id: &str,
    ) -> Result<()> {
        let valid_id = crate::api::validate_guid(library_id)?.to_string();
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/lists(guid'{}')/resetroleinheritance",
            base, valid_id
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error restaurando herencia en biblioteca '{}': {}",
                library_id,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Grant a Role Definition to a Principal at the document library (`SP.List`) level.
    pub async fn add_library_role_assignment(
        &self,
        site_url: &str,
        library_id: &str,
        principal_id: i64,
        role_def_id: i64,
    ) -> Result<()> {
        let valid_id = crate::api::validate_guid(library_id)?.to_string();
        let scope = format!("lists(guid'{}')", valid_id);
        self.mutate_role_assignment(
            site_url,
            &scope,
            "addroleassignment",
            principal_id,
            role_def_id,
            &format!(
                "Error asignando rol {} al principal {} en biblioteca '{}'",
                role_def_id, principal_id, library_id
            ),
        )
        .await
    }

    /// Remove a Role Definition from a Principal at the document library (`SP.List`) level.
    pub async fn remove_library_role_assignment(
        &self,
        site_url: &str,
        library_id: &str,
        principal_id: i64,
        role_def_id: i64,
    ) -> Result<()> {
        let valid_id = crate::api::validate_guid(library_id)?.to_string();
        let scope = format!("lists(guid'{}')", valid_id);
        self.mutate_role_assignment(
            site_url,
            &scope,
            "removeroleassignment",
            principal_id,
            role_def_id,
            &format!(
                "Error removiendo rol {} del principal {} en biblioteca '{}'",
                role_def_id, principal_id, library_id
            ),
        )
        .await
    }
}

pub(crate) fn role_names_equivalent(a: &str, b: &str) -> bool {
    let ca = a.trim();
    let cb = b.trim();
    if ca.eq_ignore_ascii_case(cb) {
        return true;
    }
    if let (Some(ka), Some(kb)) = (SpoClient::role_name_to_kind(ca), SpoClient::role_name_to_kind(cb)) {
        if ka == kb {
            return true;
        }
    }
    fn canonical_builtin(name: &str) -> Option<&'static str> {
        match name.trim().to_lowercase().as_str() {
            "vista restringida" | "restricted view" => Some("restricted_view"),
            "lectura restringida" | "restricted read" => Some("restricted_read"),
            "solo ver" | "sólo ver" | "view only" => Some("view_only"),
            "diseño" | "diseno" | "design" => Some("design"),
            "aprobar" | "approve" => Some("approve"),
            "administrar jerarquía" | "administrar jerarquia" | "manage hierarchy" => {
                Some("manage_hierarchy")
            }
            _ => None,
        }
    }
    matches!((canonical_builtin(ca), canonical_builtin(cb)), (Some(x), Some(y)) if x == y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_language_independent_role_mapping() {
        assert_eq!(SpoClient::role_name_to_kind("Read"), Some(2));
        assert_eq!(SpoClient::role_name_to_kind("Leer"), Some(2));
        assert_eq!(SpoClient::role_name_to_kind("Contribute"), Some(3));
        assert_eq!(SpoClient::role_name_to_kind("Colaborar"), Some(3));
        assert_eq!(SpoClient::role_name_to_kind("Edit"), Some(4));
        assert_eq!(SpoClient::role_name_to_kind("Editar"), Some(4));
        assert_eq!(SpoClient::role_name_to_kind("Full Control"), Some(5));
        assert_eq!(SpoClient::role_name_to_kind("Control total"), Some(5));
        assert_eq!(SpoClient::role_name_to_kind("Vista restringida"), Some(8));
        assert_eq!(SpoClient::role_name_to_kind("Restricted View"), Some(8));
        assert!(role_names_equivalent("Vista restringida", "Restricted View"));
        assert!(role_names_equivalent("Solo ver", "View Only"));
        assert!(!role_names_equivalent("Vista restringida", "Leer"));
    }

    #[test]
    fn test_is_system_library_multilingual_and_url_based() {
        assert!(SpoClient::is_system_library(
            "Biblioteca de estilos",
            "/sites/Obra1/Style Library"
        ));
        assert!(SpoClient::is_system_library(
            "Formatbibliothek",
            "/sites/Obra1/Style Library/"
        ));
        assert!(SpoClient::is_system_library(
            "Recursos del sitio",
            "/sites/Obra1/SiteAssets"
        ));
        assert!(SpoClient::is_system_library(
            "Biblioteca de conservación",
            "/sites/Obra1/PreservationHoldLibrary"
        ));
        assert!(SpoClient::is_system_library(
            "Galería de páginas maestras",
            "/sites/Obra1/_catalogs/masterpage"
        ));

        assert!(!SpoClient::is_system_library(
            "Documentos",
            "/sites/Obra1/Shared Documents"
        ));
        assert!(!SpoClient::is_system_library(
            "Documents",
            "/sites/Obra1/Shared Documents"
        ));
        assert!(!SpoClient::is_system_library(
            "Planos de Obra",
            "/sites/Obra1/PlanosDeObra"
        ));
    }

    #[test]
    fn test_build_create_role_definition_payload_formats_strings_and_order() {
        let payload = build_create_role_definition_payload(
            "Vista restringida",
            "Ver páginas, elementos de lista y documentos.",
            0,
            176,
            138612801,
        );
        assert_eq!(payload["__metadata"]["type"], "SP.RoleDefinition");
        assert_eq!(payload["Name"], "Vista restringida");
        assert_eq!(
            payload["Description"],
            "Ver páginas, elementos de lista y documentos."
        );
        assert_eq!(payload["Order"], i32::MAX);
        assert_eq!(payload["BasePermissions"]["__metadata"]["type"], "SP.BasePermissions");
        assert_eq!(payload["BasePermissions"]["High"], serde_json::json!("176"));
        assert_eq!(
            payload["BasePermissions"]["Low"],
            serde_json::json!("138612801")
        );

        let payload_explicit = build_create_role_definition_payload("Custom", "", 64, 0, 1);
        assert_eq!(payload_explicit["Order"], 64);
    }
}
