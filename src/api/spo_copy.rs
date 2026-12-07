use crate::api::spo::{SpoClient, SpoValueList, SPO_JSON_ACCEPT, SPO_JSON_CONTENT};
use crate::api::{check_json_response, send_with_retry, validate_sharepoint_site_url};
use crate::models::{FolderPermissionEntry, SpoFolder};
use anyhow::{anyhow, Result};
use serde::Deserialize;
use serde_json::json;
use std::collections::VecDeque;

pub(crate) fn compute_copy_dest_path(
    source_server_relative_url: &str,
    target_parent_folder_server_relative_url: &str,
) -> String {
    let item_name = source_server_relative_url
        .trim_end_matches('/')
        .split('/')
        .next_back()
        .unwrap_or("item");
    format!(
        "/{}/{}",
        target_parent_folder_server_relative_url.trim_matches('/'),
        item_name
    )
}

pub(crate) fn build_move_copy_payload(
    src_abs: &str,
    dst_abs: &str,
    is_folder: bool,
    overwrite: bool,
) -> serde_json::Value {
    let options = json!({
        "KeepBoth": false,
        "ResetAuthorAndCreatedOnCopy": false,
        "ShouldBypassSharedLocks": true
    });
    if is_folder {
        json!({
            "srcPath": { "DecodedUrl": src_abs },
            "destPath": { "DecodedUrl": dst_abs },
            "options": options
        })
    } else {
        json!({
            "srcPath": { "DecodedUrl": src_abs },
            "destPath": { "DecodedUrl": dst_abs },
            "overwrite": overwrite,
            "options": options
        })
    }
}

#[derive(Debug, Clone)]
pub struct LibraryRootItem {
    pub name: String,
    pub server_relative_url: String,
    pub is_folder: bool,
}

#[derive(Debug, Deserialize)]
struct RawSimpleItem {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "ServerRelativeUrl")]
    server_relative_url: String,
}

#[derive(Debug, Deserialize)]
struct RawListItemUniqueCheck {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "FileSystemObjectType", default)]
    fs_obj_type: i32,
    #[serde(rename = "HasUniqueRoleAssignments", default)]
    has_unique_role_assignments: bool,
    #[serde(rename = "FileRef")]
    file_ref: Option<String>,
    #[serde(rename = "FileLeafRef")]
    file_leaf_ref: Option<String>,
}

impl SpoClient {
    /// List top-level folders and files inside a Document Library root folder (excluding `Forms`).
    pub async fn list_library_root_items(
        &self,
        site_url: &str,
        library_server_relative_url: &str,
    ) -> Result<Vec<LibraryRootItem>> {
        self.list_folder_children(site_url, library_server_relative_url, true)
            .await
    }

    /// List direct child folders and files inside any folder `folder_server_relative_url`.
    /// When `skip_system_folders` is true, excludes `Forms` and `_`-prefixed folders.
    pub async fn list_folder_children(
        &self,
        site_url: &str,
        folder_server_relative_url: &str,
        skip_system_folders: bool,
    ) -> Result<Vec<LibraryRootItem>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let expected_origin = Self::extract_origin(base)?;
        let encoded = crate::api::encode_odata_str(folder_server_relative_url.trim_end_matches('/'));

        let folders_url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/Folders?$select=Name,ServerRelativeUrl&$top=5000",
            base, encoded
        );
        let files_url = format!(
            "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/Files?$select=Name,ServerRelativeUrl&$top=5000",
            base, encoded
        );

        let (folders_raw, files_raw) = tokio::try_join!(
            self.fetch_all_simple_items(
                &token,
                &expected_origin,
                folders_url,
                "Error listando carpetas de biblioteca"
            ),
            self.fetch_all_simple_items(
                &token,
                &expected_origin,
                files_url,
                "Error listando archivos de biblioteca"
            )
        )?;

        let mut items = Vec::new();
        for f in folders_raw {
            if skip_system_folders
                && (f.name.eq_ignore_ascii_case("Forms") || f.name.starts_with('_'))
            {
                continue;
            }
            items.push(LibraryRootItem {
                name: f.name,
                server_relative_url: f.server_relative_url,
                is_folder: true,
            });
        }
        for file in files_raw {
            items.push(LibraryRootItem {
                name: file.name,
                server_relative_url: file.server_relative_url,
                is_folder: false,
            });
        }

        items.sort_by(|a, b| {
            b.is_folder
                .cmp(&a.is_folder)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(items)
    }

    async fn fetch_all_simple_items(
        &self,
        token: &str,
        expected_origin: &str,
        initial_url: String,
        err_ctx: &str,
    ) -> Result<Vec<RawSimpleItem>> {
        let mut results = Vec::new();
        let mut next_url = Some(initial_url);

        while let Some(url) = next_url.take() {
            let resp = send_with_retry(|| {
                self.http
                    .get(&url)
                    .bearer_auth(token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await?;

            let page: SpoValueList<RawSimpleItem> = check_json_response(resp, err_ctx).await?;
            if let Some(ref nl) = page.next_link {
                crate::api::validate_next_link(expected_origin, nl)?;
            }
            next_url = page.next_link;
            results.extend(page.value);
        }

        Ok(results)
    }

    async fn copy_item_once(
        &self,
        src_base: &str,
        token: &str,
        src_abs: &str,
        dst_abs: &str,
        is_folder: bool,
        overwrite: bool,
    ) -> Result<()> {
        let endpoint = if is_folder {
            format!("{}/_api/SP.MoveCopyUtil.CopyFolderByPath()", src_base)
        } else {
            format!("{}/_api/SP.MoveCopyUtil.CopyFileByPath()", src_base)
        };
        let body = build_move_copy_payload(src_abs, dst_abs, is_folder, overwrite);

        let resp = send_with_retry(|| {
            self.http
                .post(&endpoint)
                .bearer_auth(token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error en Server-Side Copy de '{}' a '{}': {}",
                src_abs,
                dst_abs,
                err_txt
            ));
        }
        Ok(())
    }

    /// Perform a Server-Side Copy of a Folder or File inside SharePoint Online (`SP.MoveCopyUtil`)
    /// preserving version history (`ResetAuthorAndCreatedOnCopy: false`).
    /// For folders, falls back to an iterative folder-by-folder + file-by-file copy if `CopyFolderByPath` fails.
    pub async fn server_side_copy_item(
        &self,
        source_site_url: &str,
        source_server_relative_url: &str,
        target_site_url: &str,
        target_parent_folder_server_relative_url: &str,
        is_folder: bool,
        overwrite: bool,
    ) -> Result<()> {
        let src_base = source_site_url.trim_end_matches('/');
        let token = self.token(src_base).await?;

        let src_origin = Self::extract_origin(source_site_url)?;
        let tgt_origin = Self::extract_origin(target_site_url)?;

        let dst_server_relative_url = compute_copy_dest_path(
            source_server_relative_url,
            target_parent_folder_server_relative_url,
        );
        let src_abs = format!(
            "{}/{}",
            src_origin.trim_end_matches('/'),
            source_server_relative_url.trim_start_matches('/')
        );
        let dst_abs = format!(
            "{}/{}",
            tgt_origin.trim_end_matches('/'),
            dst_server_relative_url.trim_start_matches('/')
        );

        let first_attempt = self
            .copy_item_once(src_base, &token, &src_abs, &dst_abs, is_folder, overwrite)
            .await;

        if !is_folder {
            return match first_attempt {
                Ok(()) => Ok(()),
                Err(e) => {
                    if !overwrite
                        && self
                            .file_exists(target_site_url, &dst_server_relative_url)
                            .await
                            .unwrap_or(false)
                    {
                        Ok(())
                    } else {
                        Err(e)
                    }
                }
            };
        }

        match first_attempt {
            Ok(()) => Ok(()),
            Err(first_err) => self
                .copy_folder_recursive(
                    source_site_url,
                    source_server_relative_url,
                    target_site_url,
                    &dst_server_relative_url,
                    overwrite,
                )
                .await
                .map_err(|fallback_err| {
                    anyhow!("{} (fallback recursivo: {})", first_err, fallback_err)
                }),
        }
    }

    async fn copy_folder_recursive(
        &self,
        source_site_url: &str,
        source_folder_srv_url: &str,
        target_site_url: &str,
        target_folder_srv_url: &str,
        overwrite: bool,
    ) -> Result<()> {
        let src_base = source_site_url.trim_end_matches('/');
        let token = self.token(src_base).await?;
        let src_origin = Self::extract_origin(source_site_url)?;
        let tgt_origin = Self::extract_origin(target_site_url)?;

        let mut queue = VecDeque::new();
        queue.push_back((
            source_folder_srv_url.trim_end_matches('/').to_string(),
            target_folder_srv_url.trim_end_matches('/').to_string(),
        ));

        while let Some((cur_src, cur_dst)) = queue.pop_front() {
            self.ensure_single_folder(target_site_url, &cur_dst).await?;
            let children = self
                .list_folder_children(source_site_url, &cur_src, false)
                .await?;

            for child in children {
                let child_dst = format!("{}/{}", cur_dst.trim_end_matches('/'), child.name);
                let child_src_abs = format!(
                    "{}/{}",
                    src_origin.trim_end_matches('/'),
                    child.server_relative_url.trim_start_matches('/')
                );
                let child_dst_abs = format!(
                    "{}/{}",
                    tgt_origin.trim_end_matches('/'),
                    child_dst.trim_start_matches('/')
                );

                if child.is_folder {
                    if self
                        .copy_item_once(
                            src_base,
                            &token,
                            &child_src_abs,
                            &child_dst_abs,
                            true,
                            overwrite,
                        )
                        .await
                        .is_err()
                    {
                        queue.push_back((child.server_relative_url, child_dst));
                    }
                } else if let Err(e) = self
                    .copy_item_once(
                        src_base,
                        &token,
                        &child_src_abs,
                        &child_dst_abs,
                        false,
                        overwrite,
                    )
                    .await
                {
                    if !overwrite
                        && self
                            .file_exists(target_site_url, &child_dst)
                            .await
                            .unwrap_or(false)
                    {
                        continue;
                    }
                    return Err(e);
                }
            }
        }

        Ok(())
    }

    /// Scan all folders in a Document Library that have broken permission inheritance (`HasUniqueRoleAssignments == true`),
    /// sorted top-down by relative path depth so parent folders are processed before child folders.
    pub async fn get_folders_with_unique_permissions(
        &self,
        site_url: &str,
        library_title: &str,
        library_server_relative_url: &str,
    ) -> Result<Vec<SpoFolder>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let encoded_title = crate::api::encode_odata_str(library_title);
        let lib_root = library_server_relative_url.trim_end_matches('/');

        let mut next_url = Some(format!(
            "{}/_api/web/lists/getbytitle('{}')/items?$select=Id,FileSystemObjectType,HasUniqueRoleAssignments,FileRef,FileLeafRef&$top=500",
            base, encoded_title
        ));

        let mut unique_folders = Vec::new();

        while let Some(url) = next_url.take() {
            let resp = send_with_retry(|| {
                self.http
                    .get(&url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await?;

            if !resp.status().is_success() {
                break;
            }

            let page: SpoValueList<RawListItemUniqueCheck> = resp.json().await?;
            if let Some(ref nl) = page.next_link {
                let expected_origin = Self::extract_origin(base)?;
                crate::api::validate_next_link(&expected_origin, nl)?;
            }
            next_url = page.next_link;

            for item in page.value {
                if !item.has_unique_role_assignments || item.fs_obj_type != 1 {
                    continue;
                }
                let file_ref = match item.file_ref {
                    Some(r) if !r.is_empty() => r,
                    _ => continue,
                };
                let rel_path = file_ref
                    .strip_prefix(lib_root)
                    .unwrap_or(&file_ref)
                    .trim_matches('/')
                    .to_string();

                if rel_path.is_empty()
                    || rel_path.eq_ignore_ascii_case("Forms")
                    || rel_path.starts_with("Forms/")
                {
                    continue;
                }

                let assignments: Vec<FolderPermissionEntry> = self
                    .get_folder_role_assignments(site_url, &file_ref)
                    .await
                    .unwrap_or_default();

                if !assignments.is_empty() {
                    unique_folders.push(SpoFolder {
                        name: item.file_leaf_ref.unwrap_or_else(|| rel_path.clone()),
                        server_relative_url: file_ref,
                        relative_path: rel_path,
                        item_id: Some(item.id),
                        item_count: 0,
                        has_unique_role_assignments: true,
                        role_assignments: assignments,
                    });
                }
            }
        }

        // Sort strictly top-down by folder depth so parent folders are configured before child folders
        unique_folders.sort_by(|a, b| {
            let depth_a = a.relative_path.split('/').count();
            let depth_b = b.relative_path.split('/').count();
            depth_a
                .cmp(&depth_b)
                .then_with(|| a.relative_path.to_lowercase().cmp(&b.relative_path.to_lowercase()))
        });

        Ok(unique_folders)
    }

    pub fn extract_origin(site_url: &str) -> Result<String> {
        let parsed = validate_sharepoint_site_url(site_url)?;
        let host = parsed
            .host_str()
            .ok_or_else(|| anyhow!("URL sin host: {}", site_url))?;
        Ok(format!("{}://{}", parsed.scheme(), host))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_move_copy_payload_omits_overwrite_for_folders() {
        let folder_payload = build_move_copy_payload(
            "https://contoso.sharepoint.com/sites/Src/Shared Documents/01_Obra",
            "https://contoso.sharepoint.com/sites/Tgt/Shared Documents/01_Obra",
            true,
            true,
        );
        let obj = folder_payload.as_object().expect("json object");
        assert!(!obj.contains_key("overwrite"));
        assert_eq!(
            obj["srcPath"]["DecodedUrl"],
            "https://contoso.sharepoint.com/sites/Src/Shared Documents/01_Obra"
        );
        assert_eq!(
            obj["destPath"]["DecodedUrl"],
            "https://contoso.sharepoint.com/sites/Tgt/Shared Documents/01_Obra"
        );
        assert_eq!(obj["options"]["ResetAuthorAndCreatedOnCopy"], false);
        assert_eq!(obj["options"]["ShouldBypassSharedLocks"], true);

        let file_payload = build_move_copy_payload(
            "https://contoso.sharepoint.com/sites/Src/Shared Documents/a.pdf",
            "https://contoso.sharepoint.com/sites/Tgt/Shared Documents/a.pdf",
            false,
            false,
        );
        let file_obj = file_payload.as_object().expect("json object");
        assert_eq!(file_obj.get("overwrite"), Some(&serde_json::json!(false)));
        assert!(file_obj.contains_key("srcPath"));
        assert!(file_obj.contains_key("destPath"));
        assert!(file_obj.contains_key("options"));
    }
}
