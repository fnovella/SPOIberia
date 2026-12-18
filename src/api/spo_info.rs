use crate::api::spo::{BasePermissionsMask, SpoClient, SpoValueList, SPO_JSON_ACCEPT};
use crate::api::{send_with_retry, validate_guid, validate_relative_folder_path};
use crate::models::{
    FolderPermissionEntry, PermissionSource, RecycleBinItem, RecycleBinReport, SiteStorageMetrics,
    StorageMetricEntry, UserEffectivePermissionsReport, UserFolderAccessEntry,
};
use anyhow::{anyhow, Result};
use futures::stream::{self, StreamExt};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Deserialize)]
struct RawGroupIdTitle {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "Title", default)]
    title: String,
}

fn json_val_to_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct ParsedSiteUsage {
    used_bytes: Option<u64>,
    quota_bytes: Option<u64>,
    percentage_used: Option<f64>,
}

fn parse_site_usage_json(val: &serde_json::Value) -> ParsedSiteUsage {
    let usage = val.get("Usage").unwrap_or(val);
    let used_bytes = usage.get("Storage").and_then(crate::api::json_val_to_u64_opt);
    let raw_pct = usage
        .get("StoragePercentageUsed")
        .and_then(json_val_to_f64)
        .filter(|p| p.is_finite() && *p >= 0.0);

    let percentage_used = raw_pct.map(|p| p * 100.0);
    let quota_bytes = match (used_bytes, raw_pct) {
        (Some(used), Some(pct)) if pct > 0.0 => Some(((used as f64) / pct).round() as u64),
        _ => None,
    };

    ParsedSiteUsage {
        used_bytes,
        quota_bytes,
        percentage_used,
    }
}

#[derive(Debug, Default)]
struct ParsedStorageMetrics {
    total_size_bytes: u64,
    file_stream_size_bytes: u64,
    version_overhead_bytes: u64,
    total_file_count: u64,
    last_modified: Option<String>,
}

fn parse_storage_metrics_json(val: &serde_json::Value) -> ParsedStorageMetrics {
    let sm = val.get("StorageMetrics").unwrap_or(val);
    let total_size_bytes = sm
        .get("TotalSize")
        .and_then(crate::api::json_val_to_u64_opt)
        .unwrap_or(0);
    let file_stream_size_bytes = sm
        .get("TotalFileStreamSize")
        .and_then(crate::api::json_val_to_u64_opt)
        .unwrap_or(0);
    let version_overhead_bytes = total_size_bytes.saturating_sub(file_stream_size_bytes);
    let total_file_count = sm
        .get("TotalFileCount")
        .and_then(crate::api::json_val_to_u64_opt)
        .unwrap_or(0);
    let last_modified = sm
        .get("LastModified")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    ParsedStorageMetrics {
        total_size_bytes,
        file_stream_size_bytes,
        version_overhead_bytes,
        total_file_count,
        last_modified,
    }
}

fn parse_effective_permissions_mask(val: &serde_json::Value) -> Result<BasePermissionsMask> {
    let target = val.get("GetUserEffectivePermissions").unwrap_or(val);
    let high = target
        .get("High")
        .cloned()
        .ok_or_else(|| anyhow!("Respuesta sin campo 'High' en getusereffectivepermissions"))?;
    let low = target
        .get("Low")
        .cloned()
        .ok_or_else(|| anyhow!("Respuesta sin campo 'Low' en getusereffectivepermissions"))?;
    Ok(BasePermissionsMask { high, low })
}

fn compute_other_user_groups(
    user_groups: &[(i64, String)],
    matched_group_ids: &HashSet<i64>,
) -> Vec<String> {
    let mut others: Vec<String> = user_groups
        .iter()
        .filter(|(id, title)| {
            let t = title.trim();
            !t.is_empty()
                && !matched_group_ids.contains(id)
                && !t.starts_with("Limited Access System Group")
                && !t.starts_with("SharingLinks")
        })
        .map(|(_, title)| title.trim().to_string())
        .collect();
    others.sort_by_key(|a| a.to_lowercase());
    others.dedup();
    others
}

fn json_val_to_i32(v: &serde_json::Value) -> Option<i32> {
    match v {
        serde_json::Value::Number(n) => n.as_i64().map(|x| x as i32),
        serde_json::Value::String(s) => s.trim().parse::<i32>().ok(),
        _ => None,
    }
}

fn parse_recycle_bin_item_json(val: &serde_json::Value) -> Option<RecycleBinItem> {
    let id = val
        .get("Id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let title = val
        .get("Title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let raw_leaf = val
        .get("LeafName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let leaf_name = if raw_leaf.is_empty() {
        title.clone()
    } else {
        raw_leaf
    };
    let dir_name = val
        .get("DirName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let item_type = val.get("ItemType").and_then(json_val_to_i32).unwrap_or(0);
    let (item_type_label, is_folder) = match item_type {
        4 | 5 => ("Folder", true),
        1 => ("File", false),
        2 => ("ListItem", false),
        3 => ("List", false),
        6 => ("Attachment", false),
        _ => ("Other", false),
    };
    let item_state = val.get("ItemState").and_then(json_val_to_i32).unwrap_or(1);
    let size_bytes = val
        .get("Size")
        .and_then(crate::api::json_val_to_u64_opt)
        .unwrap_or(0);
    let deleted_date = val
        .get("DeletedDate")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let deleted_by_name = val
        .get("DeletedByName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let deleted_by_email = val
        .get("DeletedByEmail")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let author_name = val
        .get("AuthorName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    Some(RecycleBinItem {
        id,
        title,
        leaf_name,
        dir_name,
        item_type,
        item_type_label: item_type_label.to_string(),
        is_folder,
        item_state,
        size_bytes,
        deleted_date,
        deleted_by_name,
        deleted_by_email,
        author_name,
    })
}

impl SpoClient {
    /// Retrieve storage metrics for a SharePoint site (all libraries) or a specific library/folder.
    pub async fn get_site_storage_metrics(
        &self,
        site_url: &str,
        library_name: Option<&str>,
        relative_path: Option<&str>,
    ) -> Result<SiteStorageMetrics> {
        if let Some(rel) = relative_path {
            if !rel.trim().is_empty() {
                validate_relative_folder_path(rel)?;
            }
        }
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let mut warnings = Vec::new();

        // 1. Site usage / quota
        let usage_url = format!("{}/_api/site/usage", base);
        let usage_resp = send_with_retry(|| {
            self.http
                .get(&usage_url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await;
        let parsed_usage = match usage_resp {
            Ok(resp) if resp.status().is_success() => match resp.json::<serde_json::Value>().await {
                Ok(val) => parse_site_usage_json(&val),
                Err(e) => {
                    warnings.push(format!("No se pudo parsear /_api/site/usage: {}", e));
                    ParsedSiteUsage::default()
                }
            },
            Ok(resp) => {
                warnings.push(format!(
                    "Cuota de sitio (/ _api/site/usage) no disponible (HTTP {}): puede requerir rol de Administrador de colección de sitios.",
                    resp.status()
                ));
                ParsedSiteUsage::default()
            }
            Err(e) => {
                warnings.push(format!("Error consultando /_api/site/usage: {}", e));
                ParsedSiteUsage::default()
            }
        };

        // 2. Recycle bin (site-level first, fallback to web-level)
        let (recycle_bin_bytes, recycle_bin_item_count) =
            self.fetch_recycle_bin_summary(base, &token).await;

        // 3. Scope breakdown
        if let Some(lib_name) = library_name {
            let lib = self.resolve_library(base, lib_name).await?;
            let rel = relative_path
                .unwrap_or("")
                .trim()
                .trim_matches('/')
                .to_string();
            let target_srv_url = if rel.is_empty() {
                lib.server_relative_url.clone()
            } else {
                format!("{}/{}", lib.server_relative_url.trim_end_matches('/'), rel)
            };
            let encoded = crate::api::encode_odata_str(&target_srv_url);

            // Parent folder's own StorageMetrics
            let parent_url = format!(
                "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')?$select=Name,ServerRelativeUrl,StorageMetrics&$expand=StorageMetrics",
                base, encoded
            );
            let parent_resp = send_with_retry(|| {
                self.http
                    .get(&parent_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await?;
            let mut scope_total_bytes = 0u64;
            if parent_resp.status().is_success() {
                if let Ok(val) = parent_resp.json::<serde_json::Value>().await {
                    scope_total_bytes = parse_storage_metrics_json(&val).total_size_bytes;
                }
            } else {
                warnings.push(format!(
                    "StorageMetrics de la carpeta origen no disponible (HTTP {}).",
                    parent_resp.status()
                ));
            }

            // Child folders
            let children_url = format!(
                "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/Folders?$select=Name,ServerRelativeUrl,StorageMetrics&$expand=StorageMetrics&$top=500",
                base, encoded
            );
            let children_resp = send_with_retry(|| {
                self.http
                    .get(&children_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await?;
            if !children_resp.status().is_success() {
                let status = children_resp.status();
                let body = children_resp.text().await.unwrap_or_default();
                return Err(anyhow!(
                    "Error obteniendo métricas de subcarpetas en '{}' (HTTP {}): {}",
                    target_srv_url,
                    status,
                    body
                ));
            }
            let raw_children: SpoValueList<serde_json::Value> = children_resp.json().await?;
            let mut entries = Vec::new();
            for item in raw_children.value {
                let name = item
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if name.is_empty() || (rel.is_empty() && name.eq_ignore_ascii_case("Forms")) {
                    continue;
                }
                let srv = item
                    .get("ServerRelativeUrl")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let child_rel = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", rel, name)
                };
                let sm = parse_storage_metrics_json(&item);
                entries.push(StorageMetricEntry {
                    name,
                    server_relative_url: srv,
                    relative_path: child_rel,
                    is_library: false,
                    total_size_bytes: sm.total_size_bytes,
                    file_stream_size_bytes: sm.file_stream_size_bytes,
                    version_overhead_bytes: sm.version_overhead_bytes,
                    total_file_count: sm.total_file_count,
                    percent_of_parent: 0.0,
                    last_modified: sm.last_modified,
                });
            }

            entries.sort_by(|a, b| {
                b.total_size_bytes
                    .cmp(&a.total_size_bytes)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            let sum_children: u64 = entries.iter().map(|e| e.total_size_bytes).sum();
            let denominator = scope_total_bytes.max(sum_children);
            if scope_total_bytes == 0 {
                scope_total_bytes = sum_children;
            }
            if denominator > 0 {
                for e in &mut entries {
                    e.percent_of_parent = (e.total_size_bytes as f64 / denominator as f64) * 100.0;
                }
            }

            let scope_label = if rel.is_empty() {
                lib.title.clone()
            } else {
                format!("{}/{}", lib.title, rel)
            };

            Ok(SiteStorageMetrics {
                site_url: base.to_string(),
                scope_label,
                library_title: Some(lib.title),
                relative_path: rel,
                storage_used_bytes: parsed_usage.used_bytes,
                storage_quota_bytes: parsed_usage.quota_bytes,
                storage_percentage_used: parsed_usage.percentage_used,
                recycle_bin_bytes,
                recycle_bin_item_count,
                current_scope_total_bytes: scope_total_bytes,
                entries,
                warnings,
            })
        } else {
            // Site root: all document libraries
            let libs = self.get_document_libraries(base).await?;
            let client = self.http.clone();
            let base_owned = base.to_string();
            let tok = token.clone();

            let results: Vec<(StorageMetricEntry, Option<String>)> = stream::iter(libs)
                .map(|lib| {
                    let c = client.clone();
                    let b = base_owned.clone();
                    let t = tok.clone();
                    async move {
                        let valid_id = match validate_guid(&lib.id) {
                            Ok(id) => id.to_string(),
                            Err(e) => {
                                return (
                                    StorageMetricEntry {
                                        name: lib.title,
                                        server_relative_url: lib.server_relative_url,
                                        relative_path: String::new(),
                                        is_library: true,
                                        total_size_bytes: 0,
                                        file_stream_size_bytes: 0,
                                        version_overhead_bytes: 0,
                                        total_file_count: 0,
                                        percent_of_parent: 0.0,
                                        last_modified: None,
                                    },
                                    Some(e.to_string()),
                                );
                            }
                        };
                        let url = format!(
                            "{}/_api/web/lists(guid'{}')/RootFolder?$select=Name,ServerRelativeUrl,StorageMetrics&$expand=StorageMetrics",
                            b, valid_id
                        );
                        let resp = send_with_retry(|| {
                            c.get(&url).bearer_auth(&t).header("Accept", SPO_JSON_ACCEPT)
                        })
                        .await;
                        match resp {
                            Ok(r) if r.status().is_success() => {
                                if let Ok(val) = r.json::<serde_json::Value>().await {
                                    let sm = parse_storage_metrics_json(&val);
                                    return (
                                        StorageMetricEntry {
                                            name: lib.title,
                                            server_relative_url: lib.server_relative_url,
                                            relative_path: String::new(),
                                            is_library: true,
                                            total_size_bytes: sm.total_size_bytes,
                                            file_stream_size_bytes: sm.file_stream_size_bytes,
                                            version_overhead_bytes: sm.version_overhead_bytes,
                                            total_file_count: sm.total_file_count,
                                            percent_of_parent: 0.0,
                                            last_modified: sm.last_modified,
                                        },
                                        None,
                                    );
                                }
                            }
                            Ok(r) => {
                                let warn = format!(
                                    "StorageMetrics no disponible para '{}' (HTTP {}).",
                                    lib.title,
                                    r.status()
                                );
                                return (
                                    StorageMetricEntry {
                                        name: lib.title,
                                        server_relative_url: lib.server_relative_url,
                                        relative_path: String::new(),
                                        is_library: true,
                                        total_size_bytes: 0,
                                        file_stream_size_bytes: 0,
                                        version_overhead_bytes: 0,
                                        total_file_count: 0,
                                        percent_of_parent: 0.0,
                                        last_modified: None,
                                    },
                                    Some(warn),
                                );
                            }
                            Err(e) => {
                                let warn = format!(
                                    "Error consultando StorageMetrics para '{}': {}",
                                    lib.title, e
                                );
                                return (
                                    StorageMetricEntry {
                                        name: lib.title,
                                        server_relative_url: lib.server_relative_url,
                                        relative_path: String::new(),
                                        is_library: true,
                                        total_size_bytes: 0,
                                        file_stream_size_bytes: 0,
                                        version_overhead_bytes: 0,
                                        total_file_count: 0,
                                        percent_of_parent: 0.0,
                                        last_modified: None,
                                    },
                                    Some(warn),
                                );
                            }
                        }
                        (
                            StorageMetricEntry {
                                name: lib.title,
                                server_relative_url: lib.server_relative_url,
                                relative_path: String::new(),
                                is_library: true,
                                total_size_bytes: 0,
                                file_stream_size_bytes: 0,
                                version_overhead_bytes: 0,
                                total_file_count: 0,
                                percent_of_parent: 0.0,
                                last_modified: None,
                            },
                            None,
                        )
                    }
                })
                .buffer_unordered(8)
                .collect()
                .await;

            let mut entries = Vec::new();
            for (entry, warn) in results {
                if let Some(w) = warn {
                    warnings.push(w);
                }
                entries.push(entry);
            }

            entries.sort_by(|a, b| {
                b.total_size_bytes
                    .cmp(&a.total_size_bytes)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });

            let current_scope_total_bytes: u64 = entries.iter().map(|e| e.total_size_bytes).sum();
            let denominator = parsed_usage
                .used_bytes
                .filter(|&u| u > 0)
                .unwrap_or(current_scope_total_bytes);
            if denominator > 0 {
                for e in &mut entries {
                    e.percent_of_parent = (e.total_size_bytes as f64 / denominator as f64) * 100.0;
                }
            }

            Ok(SiteStorageMetrics {
                site_url: base.to_string(),
                scope_label: "Sitio completo / Full Site".to_string(),
                library_title: None,
                relative_path: String::new(),
                storage_used_bytes: parsed_usage.used_bytes,
                storage_quota_bytes: parsed_usage.quota_bytes,
                storage_percentage_used: parsed_usage.percentage_used,
                recycle_bin_bytes,
                recycle_bin_item_count,
                current_scope_total_bytes,
                entries,
                warnings,
            })
        }
    }

    async fn fetch_recycle_bin_summary(&self, base: &str, token: &str) -> (Option<u64>, Option<usize>) {
        for endpoint in [
            format!("{}/_api/site/RecycleBin?$select=Size&$top=5000", base),
            format!("{}/_api/web/RecycleBin?$select=Size&$top=5000", base),
        ] {
            let Ok(resp) = send_with_retry(|| {
                self.http
                    .get(&endpoint)
                    .bearer_auth(token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            if let Ok(list) = resp.json::<SpoValueList<serde_json::Value>>().await {
                let count = list.value.len();
                let bytes: u64 = list
                    .value
                    .iter()
                    .filter_map(|item| item.get("Size").and_then(crate::api::json_val_to_u64_opt))
                    .sum();
                return (Some(bytes), Some(count));
            }
        }
        (None, None)
    }

    /// Check effective permissions and permission sources for a user on a site, library, or folder.
    pub async fn check_user_permissions(
        &self,
        site_url: &str,
        user_identifier: &str,
        library_name: Option<&str>,
        relative_path: Option<&str>,
    ) -> Result<UserEffectivePermissionsReport> {
        self.check_user_permissions_with_folders(
            site_url,
            user_identifier,
            library_name,
            relative_path,
            false,
            false,
            None,
        )
        .await
    }

    /// Check effective permissions for a user and optionally scan libraries and folders they can access.
    #[allow(clippy::too_many_arguments)]
    pub async fn check_user_permissions_with_folders(
        &self,
        site_url: &str,
        user_identifier: &str,
        library_name: Option<&str>,
        relative_path: Option<&str>,
        include_folders: bool,
        include_inherited: bool,
        max_depth: Option<usize>,
    ) -> Result<UserEffectivePermissionsReport> {
        if let Some(rel) = relative_path {
            if !rel.trim().is_empty() {
                validate_relative_folder_path(rel)?;
            }
        }

        let base = site_url.trim_end_matches('/');
        let user = self.ensure_user(base, user_identifier).await?;
        let token = self.token(base).await?;

        // Fetch SharePoint groups the user belongs to
        let groups_url = format!(
            "{}/_api/web/getuserbyid({})/groups?$select=Id,Title",
            base, user.id
        );
        let mut user_group_ids = HashSet::new();
        let mut user_groups: Vec<(i64, String)> = Vec::new();
        if let Ok(resp) = send_with_retry(|| {
            self.http
                .get(&groups_url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await
        {
            if resp.status().is_success() {
                if let Ok(list) = resp.json::<SpoValueList<RawGroupIdTitle>>().await {
                    for g in list.value {
                        user_group_ids.insert(g.id);
                        user_groups.push((g.id, g.title));
                    }
                }
            }
        }

        let encoded_login = crate::api::encode_odata_str(&user.login_name);

        let rel = relative_path
            .unwrap_or("")
            .trim()
            .trim_matches('/')
            .to_string();

        let (scope_kind, scope_target, has_unique_role_assignments, mask, role_assignments) =
            match library_name {
                None => {
                    let eff_url = format!(
                        "{}/_api/web/getusereffectivepermissions(@user)?@user='{}'",
                        base, encoded_login
                    );
                    let mask = self
                        .fetch_effective_permissions_mask(&eff_url, &token, "en el sitio")
                        .await?;

                    let ra_url = format!(
                        "{}/_api/web/roleassignments?$expand=Member,RoleDefinitionBindings",
                        base
                    );
                    let assignments = self.fetch_role_assignments_at(&ra_url, &token).await;

                    (
                        "Site".to_string(),
                        base.to_string(),
                        None,
                        mask,
                        assignments,
                    )
                }
                Some(lib_name) if rel.is_empty() => {
                    let lib = self.resolve_library(base, lib_name).await?;
                    let valid_id = validate_guid(&lib.id)?.to_string();
                    let eff_url = format!(
                        "{}/_api/web/lists(guid'{}')/getusereffectivepermissions(@user)?@user='{}'",
                        base, valid_id, encoded_login
                    );
                    let mask = self
                        .fetch_effective_permissions_mask(
                            &eff_url,
                            &token,
                            &format!("en biblioteca '{}'", lib.title),
                        )
                        .await?;

                    let uniq_url = format!(
                        "{}/_api/web/lists(guid'{}')?$select=HasUniqueRoleAssignments",
                        base, valid_id
                    );
                    let has_unique = match send_with_retry(|| {
                        self.http
                            .get(&uniq_url)
                            .bearer_auth(&token)
                            .header("Accept", SPO_JSON_ACCEPT)
                    })
                    .await
                    {
                        Ok(r) if r.status().is_success() => r
                            .json::<serde_json::Value>()
                            .await
                            .ok()
                            .and_then(|v| v.get("HasUniqueRoleAssignments").and_then(|b| b.as_bool())),
                        _ => None,
                    };

                    let ra_url = format!(
                        "{}/_api/web/lists(guid'{}')/roleassignments?$expand=Member,RoleDefinitionBindings",
                        base, valid_id
                    );
                    let assignments = self.fetch_role_assignments_at(&ra_url, &token).await;

                    (
                        "Library".to_string(),
                        lib.title,
                        has_unique,
                        mask,
                        assignments,
                    )
                }
                Some(lib_name) => {
                    let lib = self.resolve_library(base, lib_name).await?;
                    let target_srv_url =
                        format!("{}/{}", lib.server_relative_url.trim_end_matches('/'), rel);
                    let encoded_srv = crate::api::encode_odata_str(&target_srv_url);

                    let eff_url = format!(
                        "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields/getusereffectivepermissions(@user)?@user='{}'",
                        base, encoded_srv, encoded_login
                    );
                    let mask = self
                        .fetch_effective_permissions_mask(
                            &eff_url,
                            &token,
                            &format!("en carpeta '{}'", target_srv_url),
                        )
                        .await?;

                    let has_unique = self
                        .folder_has_unique_roles(base, &target_srv_url)
                        .await
                        .ok();
                    let assignments = self
                        .get_folder_role_assignments(base, &target_srv_url)
                        .await
                        .unwrap_or_default();

                    (
                        "Folder".to_string(),
                        format!("{}/{}", lib.title, rel),
                        has_unique,
                        mask,
                        assignments,
                    )
                }
            };

        let mut sources = Vec::new();
        if user.is_site_admin {
            sources.push(PermissionSource {
                source_type: "SiteCollectionAdmin".to_string(),
                source_name: "Site Collection Administrator".to_string(),
                roles: vec!["Full Control".to_string()],
            });
        }

        let mut matched_group_ids = HashSet::new();
        for ra in role_assignments {
            if ra.principal_id == user.id
                || ra.principal_login_name.eq_ignore_ascii_case(&user.login_name)
            {
                sources.push(PermissionSource {
                    source_type: "DirectAssignment".to_string(),
                    source_name: ra.principal_title,
                    roles: ra.roles,
                });
            } else if user_group_ids.contains(&ra.principal_id) {
                matched_group_ids.insert(ra.principal_id);
                sources.push(PermissionSource {
                    source_type: "SharePointGroup".to_string(),
                    source_name: ra.principal_title,
                    roles: ra.roles,
                });
            }
        }

        let other_user_groups = compute_other_user_groups(&user_groups, &matched_group_ids);

        let has_any_access = user.is_site_admin || mask.has_any();
        let mut notes = Vec::new();
        if has_any_access && sources.is_empty() {
            notes.push(
                "El usuario tiene acceso efectivo pero no figura directamente ni en un grupo de SharePoint visible; probablemente hereda permisos a través de un grupo de seguridad de Entra ID / M365 anidado o un vínculo compartido."
                    .to_string(),
            );
        }
        if !other_user_groups.is_empty() && scope_kind != "Folder" {
            notes.push(format!(
                "El usuario pertenece a {} grupo(s) adicional(es) sin rol directo en este ámbito; pueden otorgar permisos en bibliotecas o carpetas con herencia rota. Selecciona una biblioteca/carpeta para comprobar permisos específicos.",
                other_user_groups.len()
            ));
        }

        let user_email = if !user.email.is_empty() {
            user.email.clone()
        } else {
            user.upn.clone().unwrap_or_default()
        };

        let scan_folders = include_folders || include_inherited;
        let (folder_scan_mode, accessible_folders) = if scan_folders {
            let (entries, limits_hit) = self
                .scan_user_accessible_folders(
                    base,
                    &token,
                    &user,
                    &encoded_login,
                    &user_group_ids,
                    library_name,
                    &rel,
                    include_inherited,
                    max_depth,
                )
                .await?;
            if limits_hit.depth_truncated_count > 0 || limits_hit.request_cap_hit {
                let mut detail_parts = Vec::new();
                if limits_hit.depth_truncated_count > 0 {
                    detail_parts.push(format!(
                        "{} carpeta(s) con subelementos quedaron por debajo de la profundidad máxima",
                        limits_hit.depth_truncated_count
                    ));
                }
                if limits_hit.request_cap_hit {
                    detail_parts.push(
                        "se alcanzó el límite de peticiones de seguridad por biblioteca".to_string(),
                    );
                }
                notes.push(format!(
                    "Escaneo de carpetas acotado ({}). Usa `--max-depth <N>` (o `0` sin límite de profundidad) o acota con `--library` / `--path` para explorar niveles más profundos.",
                    detail_parts.join("; ")
                ));
            }
            let mode = if include_inherited { "all" } else { "unique" };
            (Some(mode.to_string()), entries)
        } else {
            (None, Vec::new())
        };

        Ok(UserEffectivePermissionsReport {
            site_url: base.to_string(),
            scope_kind,
            scope_target,
            has_unique_role_assignments,
            user_title: user.title,
            user_email,
            user_login_name: user.login_name,
            is_site_admin: user.is_site_admin,
            has_any_access,
            effective_level_summary: mask.summary_level(user.is_site_admin),
            effective_permissions: mask.decode_permissions(),
            permission_mask_high: mask.high_u64(),
            permission_mask_low: mask.low_u64(),
            sources,
            other_user_groups,
            notes,
            folder_scan_mode,
            accessible_folders,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn scan_user_accessible_folders(
        &self,
        base: &str,
        token: &str,
        user: &crate::models::SpoUser,
        encoded_login: &str,
        user_group_ids: &HashSet<i64>,
        library_name: Option<&str>,
        prefix_filter: &str,
        include_inherited: bool,
        max_depth: Option<usize>,
    ) -> Result<(Vec<UserFolderAccessEntry>, FolderScanLimitsHit)> {
        let target_libs = match library_name {
            Some(lib_name) => vec![self.resolve_library(base, lib_name).await?],
            None => self.get_document_libraries(base).await?,
        };

        let mut all_entries = Vec::new();
        let mut total_limits = FolderScanLimitsHit::default();
        let request_cap = if max_depth == Some(0) {
            MAX_UNLIMITED_FOLDER_REQUESTS
        } else {
            DEFAULT_MAX_FOLDER_REQUESTS
        };

        for lib in target_libs {
            let valid_id = validate_guid(&lib.id)?.to_string();
            let eff_url = format!(
                "{}/_api/web/lists(guid'{}')/getusereffectivepermissions(@user)?@user='{}'",
                base, valid_id, encoded_login
            );
            let root_mask = match self
                .fetch_effective_permissions_mask(
                    &eff_url,
                    token,
                    &format!("en biblioteca '{}'", lib.title),
                )
                .await
            {
                Ok(m) => m,
                Err(_) => continue,
            };

            let uniq_url = format!(
                "{}/_api/web/lists(guid'{}')?$select=HasUniqueRoleAssignments",
                base, valid_id
            );
            let root_unique = match send_with_retry(|| {
                self.http
                    .get(&uniq_url)
                    .bearer_auth(token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await
            {
                Ok(r) if r.status().is_success() => r
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .and_then(|v| v.get("HasUniqueRoleAssignments").and_then(|b| b.as_bool()))
                    .unwrap_or(false),
                _ => false,
            };

            let root_has_access = user.is_site_admin || root_mask.has_any();
            let root_granted_via = if user.is_site_admin {
                vec!["Site Collection Administrator (Full Control)".to_string()]
            } else if root_has_access {
                let ra_url = format!(
                    "{}/_api/web/lists(guid'{}')/roleassignments?$expand=Member,RoleDefinitionBindings",
                    base, valid_id
                );
                let root_assignments = self.fetch_role_assignments_at(&ra_url, token).await;
                build_granted_via(user, user_group_ids, &root_assignments)
            } else {
                Vec::new()
            };
            let root_state = EffectiveScopeState {
                has_unique: root_unique,
                has_access: root_has_access,
                effective_level: root_mask.summary_level(user.is_site_admin),
                granted_via: root_granted_via,
            };

            let lib_max_depth = effective_scan_max_depth(max_depth, lib.item_count);
            let (scanned_folders, lib_limits) = self
                .scan_library_folders_bfs(
                    base,
                    token,
                    &lib.server_relative_url,
                    prefix_filter,
                    lib_max_depth,
                    request_cap,
                )
                .await;
            total_limits.depth_truncated_count += lib_limits.depth_truncated_count;
            total_limits.request_cap_hit |= lib_limits.request_cap_hit;

            let mut unique_states = HashMap::new();
            let unique_targets: Vec<ScannedLibraryFolder> = scanned_folders
                .iter()
                .filter(|f| f.has_unique)
                .cloned()
                .collect();

            if user.is_site_admin {
                for f in unique_targets {
                    unique_states.insert(
                        f.rel_path,
                        EffectiveScopeState {
                            has_unique: true,
                            has_access: true,
                            effective_level: "Full Control".to_string(),
                            granted_via: vec![
                                "Site Collection Administrator (Full Control)".to_string(),
                            ],
                        },
                    );
                }
            } else {
                let unique_results = stream::iter(unique_targets.into_iter().map(|f| async move {
                    let encoded_srv = crate::api::encode_odata_str(&f.server_relative_url);
                    let eff_url = format!(
                        "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields/getusereffectivepermissions(@user)?@user='{}'",
                        base, encoded_srv, encoded_login
                    );
                    let mask = self
                        .fetch_effective_permissions_mask(
                            &eff_url,
                            token,
                            &format!("en carpeta '{}'", f.server_relative_url),
                        )
                        .await
                        .ok();
                    let assignments = if mask.as_ref().is_some_and(|m| m.has_any()) {
                        self.get_folder_role_assignments(base, &f.server_relative_url)
                            .await
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    (f.rel_path, mask, assignments)
                }))
                .buffer_unordered(8)
                .collect::<Vec<_>>()
                .await;

                for (rel_path, mask_opt, assignments) in unique_results {
                    if let Some(mask) = mask_opt {
                        let has_access = mask.has_any();
                        unique_states.insert(
                            rel_path,
                            EffectiveScopeState {
                                has_unique: true,
                                has_access,
                                effective_level: mask.summary_level(false),
                                granted_via: if has_access {
                                    build_granted_via(user, user_group_ids, &assignments)
                                } else {
                                    Vec::new()
                                },
                            },
                        );
                    }
                }
            }

            let site_origin = Self::extract_origin(base).unwrap_or_else(|_| base.to_string());
            let lib_entries = resolve_library_folder_access_entries(
                &site_origin,
                &lib.title,
                &lib.server_relative_url,
                &root_state,
                &scanned_folders,
                &unique_states,
                prefix_filter,
                include_inherited,
            );
            all_entries.extend(lib_entries);
        }

        Ok((all_entries, total_limits))
    }

    async fn scan_library_folders_bfs(
        &self,
        base: &str,
        token: &str,
        library_server_relative_url: &str,
        prefix_filter: &str,
        max_depth: Option<usize>,
        request_cap: usize,
    ) -> (Vec<ScannedLibraryFolder>, FolderScanLimitsHit) {
        let lib_root = library_server_relative_url.trim_end_matches('/');
        let clean_prefix = prefix_filter.trim().trim_matches('/');

        let mut folders = Vec::new();
        let mut limits = FolderScanLimitsHit::default();
        let mut requests_used = 0usize;

        let mut current_level: Vec<(String, usize)> = if clean_prefix.is_empty() {
            vec![(lib_root.to_string(), 0)]
        } else {
            let start_srv = format!("{}/{}", lib_root, clean_prefix);
            let start_unique = self
                .folder_has_unique_roles(base, &start_srv)
                .await
                .unwrap_or(false);
            folders.push(ScannedLibraryFolder {
                rel_path: clean_prefix.to_string(),
                server_relative_url: start_srv.clone(),
                has_unique: start_unique,
            });
            vec![(start_srv, 0)]
        };

        while !current_level.is_empty() {
            let remaining = request_cap.saturating_sub(requests_used);
            if remaining == 0 {
                limits.request_cap_hit = true;
                break;
            }
            if current_level.len() > remaining {
                current_level.truncate(remaining);
                limits.request_cap_hit = true;
            }
            requests_used += current_level.len();

            let level_results = stream::iter(current_level.into_iter().map(|(folder_srv, depth)| async move {
                let encoded = crate::api::encode_odata_str(&folder_srv);
                let url = format!(
                    "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/Folders?$select=Name,ServerRelativeUrl,ItemCount,ListItemAllFields/HasUniqueRoleAssignments&$expand=ListItemAllFields",
                    base, encoded
                );
                let children = match send_with_retry(|| {
                    self.http
                        .get(&url)
                        .bearer_auth(token)
                        .header("Accept", SPO_JSON_ACCEPT)
                })
                .await
                {
                    Ok(resp) if resp.status().is_success() => resp
                        .json::<SpoValueList<RawBfsFolder>>()
                        .await
                        .map(|v| v.value)
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                (depth, children)
            }))
            .buffer_unordered(8)
            .collect::<Vec<_>>()
            .await;

            let mut next_level = Vec::new();
            for (parent_depth, children) in level_results {
                let child_depth = parent_depth + 1;
                for child in children {
                    if child.name.eq_ignore_ascii_case("Forms") || child.name.starts_with('_') {
                        continue;
                    }
                    let rel_path = child
                        .server_relative_url
                        .strip_prefix(lib_root)
                        .unwrap_or(&child.server_relative_url)
                        .trim_matches('/')
                        .to_string();
                    if rel_path.is_empty() {
                        continue;
                    }
                    let has_unique = child
                        .list_item_all_fields
                        .as_ref()
                        .is_some_and(|li| li.has_unique_role_assignments);
                    folders.push(ScannedLibraryFolder {
                        rel_path,
                        server_relative_url: child.server_relative_url.clone(),
                        has_unique,
                    });

                    if child.item_count > 0 {
                        let within_depth = max_depth.is_none_or(|md| child_depth < md);
                        if within_depth {
                            next_level.push((child.server_relative_url, child_depth));
                        } else {
                            limits.depth_truncated_count += 1;
                        }
                    }
                }
            }
            current_level = next_level;
        }

        (folders, limits)
    }

    async fn fetch_effective_permissions_mask(
        &self,
        url: &str,
        token: &str,
        scope_desc: &str,
    ) -> Result<BasePermissionsMask> {
        let resp = send_with_retry(|| {
            self.http
                .get(url)
                .bearer_auth(token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error consultando permisos efectivos {} (HTTP {}): {}",
                scope_desc,
                status,
                crate::api::truncate_error_body(&body)
            ));
        }
        let val: serde_json::Value = resp.json().await?;
        parse_effective_permissions_mask(&val)
    }

    async fn fetch_role_assignments_at(
        &self,
        url: &str,
        token: &str,
    ) -> Vec<FolderPermissionEntry> {
        let Ok(resp) = send_with_retry(|| {
            self.http
                .get(url)
                .bearer_auth(token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await
        else {
            return Vec::new();
        };
        if !resp.status().is_success() {
            return Vec::new();
        }
        match resp.json::<SpoValueList<crate::api::spo_folders::RawItemRoleAssignment>>().await {
            Ok(list) => Self::parse_item_role_assignments(list.value),
            Err(_) => Vec::new(),
        }
    }

    /// Fetch Recycle Bin items for a SharePoint site (tries site-level first, falls back to web-level).
    pub async fn get_recycle_bin_items(&self, site_url: &str) -> Result<RecycleBinReport> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let select = "Id,Title,LeafName,DirName,ItemType,ItemState,Size,DeletedDate,DeletedByName,DeletedByEmail,AuthorName";
        let mut last_err = None;

        for (scope, prefix) in [("Site", "site"), ("Web", "web")] {
            let url = format!(
                "{}/_api/{}/RecycleBin?$select={}&$orderby=DeletedDate%20desc&$top=5000",
                base, prefix, select
            );
            let resp = send_with_retry(|| {
                self.http
                    .get(&url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
            .await;

            match resp {
                Ok(r) if r.status().is_success() => {
                    let list: SpoValueList<serde_json::Value> = r.json().await?;
                    let items: Vec<RecycleBinItem> = list
                        .value
                        .iter()
                        .filter_map(parse_recycle_bin_item_json)
                        .collect();
                    let total_items = items.len();
                    let total_size_bytes: u64 = items.iter().map(|i| i.size_bytes).sum();
                    let first_stage_count = items.iter().filter(|i| i.item_state == 1).count();
                    let second_stage_count = items.iter().filter(|i| i.item_state == 2).count();
                    return Ok(RecycleBinReport {
                        site_url: base.to_string(),
                        scope: scope.to_string(),
                        total_items,
                        total_size_bytes,
                        first_stage_count,
                        second_stage_count,
                        items,
                    });
                }
                Ok(r) => {
                    let status = r.status();
                    let body = r.text().await.unwrap_or_default();
                    last_err = Some(anyhow!(
                        "Error consultando papelera ({}) en '{}' (HTTP {}): {}",
                        scope,
                        base,
                        status,
                        body
                    ));
                }
                Err(e) => {
                    last_err = Some(anyhow!(
                        "Error consultando papelera ({}) en '{}': {}",
                        scope,
                        base,
                        e
                    ));
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            anyhow!("No se pudo consultar la papelera de reciclaje en '{}'", base)
        }))
    }

    /// Restore a single item (file or folder) from the SharePoint Recycle Bin by GUID.
    pub async fn restore_recycle_bin_item(&self, site_url: &str, item_id: &str) -> Result<()> {
        let valid_id = validate_guid(item_id)?.to_string();
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;

        let site_url_ep = format!("{}/_api/site/RecycleBin(guid'{}')/restore()", base, valid_id);
        let resp = send_with_retry(|| {
            self.http
                .post(&site_url_ep)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if resp.status().is_success() {
            return Ok(());
        }

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if status.as_u16() == 403 || status.as_u16() == 404 {
            let web_url_ep = format!("{}/_api/web/RecycleBin(guid'{}')/restore()", base, valid_id);
            let web_resp = send_with_retry(|| {
                self.http
                    .post(&web_url_ep)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
                    .header("Content-Length", "0")
            })
            .await?;
            if web_resp.status().is_success() {
                return Ok(());
            }
            let web_status = web_resp.status();
            let web_body = web_resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error restaurando elemento '{}' (HTTP {}): {}",
                valid_id,
                web_status,
                web_body
            ));
        }

        Err(anyhow!(
            "Error restaurando elemento '{}' (HTTP {}): {}",
            valid_id,
            status,
            body
        ))
    }

    /// Send an HTML email to internal tenant recipients via SharePoint REST `SP.Utilities.Utility.SendEmail`.
    pub async fn send_sharepoint_email(
        &self,
        site_url: &str,
        to: &[String],
        cc: &[String],
        subject: &str,
        html_body: &str,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/SP.Utilities.Utility.SendEmail", base);

        let payload = serde_json::json!({
            "properties": {
                "__metadata": { "type": "SP.Utilities.EmailProperties" },
                "To": { "results": to },
                "CC": { "results": cc },
                "Subject": subject,
                "Body": html_body
            }
        });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", "application/json;odata=verbose")
                .header("Content-Type", "application/json;odata=verbose")
                .json(&payload)
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error enviando correo vía SharePoint SendEmail (HTTP {}): {}",
                status,
                crate::api::truncate_error_body(&body)
            ));
        }
        Ok(())
    }
}

const DEFAULT_MAX_FOLDER_REQUESTS: usize = 500;
const MAX_UNLIMITED_FOLDER_REQUESTS: usize = 2000;

fn effective_scan_max_depth(explicit: Option<usize>, library_item_count: i64) -> Option<usize> {
    match explicit {
        Some(0) => None,
        Some(n) => Some(n),
        None => Some(if library_item_count > 5_000 { 2 } else { 3 }),
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct FolderScanLimitsHit {
    depth_truncated_count: usize,
    request_cap_hit: bool,
}

#[derive(Debug, Deserialize)]
struct RawBfsFolder {
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "ServerRelativeUrl", default)]
    server_relative_url: String,
    #[serde(rename = "ItemCount", default)]
    item_count: i64,
    #[serde(rename = "ListItemAllFields")]
    list_item_all_fields: Option<RawBfsFolderListItem>,
}

#[derive(Debug, Deserialize)]
struct RawBfsFolderListItem {
    #[serde(rename = "HasUniqueRoleAssignments", default)]
    has_unique_role_assignments: bool,
}

#[derive(Debug, Clone)]
struct EffectiveScopeState {
    has_unique: bool,
    has_access: bool,
    effective_level: String,
    granted_via: Vec<String>,
}

#[derive(Debug, Clone)]
struct ScannedLibraryFolder {
    rel_path: String,
    server_relative_url: String,
    has_unique: bool,
}

fn build_granted_via(
    user: &crate::models::SpoUser,
    user_group_ids: &HashSet<i64>,
    assignments: &[FolderPermissionEntry],
) -> Vec<String> {
    let mut via = Vec::new();
    if user.is_site_admin {
        via.push("Site Collection Administrator (Full Control)".to_string());
    }
    for ra in assignments {
        if ra.principal_id == user.id
            || ra.principal_login_name.eq_ignore_ascii_case(&user.login_name)
        {
            via.push(format!("Direct: {} ({})", ra.principal_title, ra.roles.join(", ")));
        } else if user_group_ids.contains(&ra.principal_id) {
            via.push(format!("{} ({})", ra.principal_title, ra.roles.join(", ")));
        }
    }
    via
}

pub(crate) fn build_spo_web_url(site_origin: &str, server_relative_url: &str) -> String {
    let origin = site_origin.trim_end_matches('/');
    let mut encoded = String::with_capacity(server_relative_url.len());
    for byte in server_relative_url.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~' | '/') {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{:02X}", byte));
        }
    }
    if encoded.starts_with('/') {
        format!("{}{}", origin, encoded)
    } else {
        format!("{}/{}", origin, encoded)
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_library_folder_access_entries(
    site_origin: &str,
    library_title: &str,
    library_server_relative_url: &str,
    root_state: &EffectiveScopeState,
    all_folders: &[ScannedLibraryFolder],
    unique_states: &HashMap<String, EffectiveScopeState>,
    prefix_filter: &str,
    include_inherited: bool,
) -> Vec<UserFolderAccessEntry> {
    let mut entries = Vec::new();
    let clean_prefix = prefix_filter.trim().trim_matches('/');

    if clean_prefix.is_empty() && root_state.has_access {
        entries.push(UserFolderAccessEntry {
            library: library_title.to_string(),
            relative_path: String::new(),
            web_url: build_spo_web_url(site_origin, library_server_relative_url),
            scope_kind: "Library".to_string(),
            has_unique_permissions: root_state.has_unique,
            has_access: true,
            effective_level: root_state.effective_level.clone(),
            granted_via: root_state.granted_via.clone(),
        });
    }

    let mut sorted: Vec<&ScannedLibraryFolder> = all_folders.iter().collect();
    sorted.sort_by_key(|f| (f.rel_path.matches('/').count(), f.rel_path.to_ascii_lowercase()));

    let mut effective_by_path: HashMap<String, EffectiveScopeState> = HashMap::new();
    let prefix_lower = clean_prefix.to_ascii_lowercase();
    let prefix_slash_lower = format!("{}/", prefix_lower);

    for f in sorted {
        let parent_state = f
            .rel_path
            .rsplit_once('/')
            .and_then(|(parent, _)| effective_by_path.get(parent))
            .unwrap_or(root_state)
            .clone();

        let eff_state = if f.has_unique {
            unique_states
                .get(&f.rel_path)
                .cloned()
                .unwrap_or_else(|| parent_state.clone())
        } else {
            EffectiveScopeState {
                has_unique: false,
                has_access: parent_state.has_access,
                effective_level: parent_state.effective_level.clone(),
                granted_via: parent_state.granted_via.clone(),
            }
        };

        effective_by_path.insert(f.rel_path.clone(), eff_state.clone());

        let path_lower = f.rel_path.to_ascii_lowercase();
        let matches_prefix = clean_prefix.is_empty()
            || path_lower == prefix_lower
            || path_lower.starts_with(&prefix_slash_lower);
        if !matches_prefix {
            continue;
        }

        if f.has_unique {
            if eff_state.has_access {
                entries.push(UserFolderAccessEntry {
                    library: library_title.to_string(),
                    relative_path: f.rel_path.clone(),
                    web_url: build_spo_web_url(site_origin, &f.server_relative_url),
                    scope_kind: "Folder".to_string(),
                    has_unique_permissions: true,
                    has_access: true,
                    effective_level: eff_state.effective_level,
                    granted_via: eff_state.granted_via,
                });
            }
        } else if include_inherited && eff_state.has_access {
            entries.push(UserFolderAccessEntry {
                library: library_title.to_string(),
                relative_path: f.rel_path.clone(),
                web_url: build_spo_web_url(site_origin, &f.server_relative_url),
                scope_kind: "Folder".to_string(),
                has_unique_permissions: false,
                has_access: true,
                effective_level: eff_state.effective_level,
                granted_via: eff_state.granted_via,
            });
        }
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_site_usage_json_strings_and_numbers() {
        let nested_strings = serde_json::json!({
            "Usage": {
                "Storage": "2147483648",
                "StoragePercentageUsed": 0.25
            }
        });
        let parsed = parse_site_usage_json(&nested_strings);
        assert_eq!(parsed.used_bytes, Some(2_147_483_648));
        assert_eq!(parsed.percentage_used, Some(25.0));
        assert_eq!(parsed.quota_bytes, Some(8_589_934_592));

        let flat_numbers = serde_json::json!({
            "Storage": 1024000,
            "StoragePercentageUsed": "0.1"
        });
        let parsed2 = parse_site_usage_json(&flat_numbers);
        assert_eq!(parsed2.used_bytes, Some(1_024_000));
        assert!((parsed2.percentage_used.unwrap() - 10.0).abs() < 1e-6);
        assert_eq!(parsed2.quota_bytes, Some(10_240_000));
    }

    #[test]
    fn test_parse_storage_metrics_json_strings_and_numbers() {
        let sample_str = serde_json::json!({
            "Name": "Shared Documents",
            "ServerRelativeUrl": "/sites/Demo/Shared Documents",
            "StorageMetrics": {
                "TotalSize": "10485760",
                "TotalFileStreamSize": "8388608",
                "TotalFileCount": "42",
                "LastModified": "2026-11-20T10:15:30Z"
            }
        });
        let sm = parse_storage_metrics_json(&sample_str);
        assert_eq!(sm.total_size_bytes, 10_485_760);
        assert_eq!(sm.file_stream_size_bytes, 8_388_608);
        assert_eq!(sm.version_overhead_bytes, 2_097_152);
        assert_eq!(sm.total_file_count, 42);
        assert_eq!(sm.last_modified.as_deref(), Some("2026-11-20T10:15:30Z"));

        let sample_num = serde_json::json!({
            "TotalSize": 5000,
            "TotalFileStreamSize": 5000,
            "TotalFileCount": 3
        });
        let sm2 = parse_storage_metrics_json(&sample_num);
        assert_eq!(sm2.total_size_bytes, 5000);
        assert_eq!(sm2.version_overhead_bytes, 0);
        assert_eq!(sm2.total_file_count, 3);
        assert!(sm2.last_modified.is_none());
    }

    #[test]
    fn test_parse_effective_permissions_mask() {
        let wrapped = serde_json::json!({
            "GetUserEffectivePermissions": {
                "High": "48",
                "Low": "138612833"
            }
        });
        let m1 = parse_effective_permissions_mask(&wrapped).unwrap();
        assert_eq!(m1.high_u64(), 48);
        assert_eq!(m1.low_u64(), 138_612_833);

        let flat = serde_json::json!({
            "High": 2147483647u64,
            "Low": 4294967295u64
        });
        let m2 = parse_effective_permissions_mask(&flat).unwrap();
        assert!(m2.is_full_site_admin());
    }

    #[test]
    fn test_compute_other_user_groups() {
        let user_groups = vec![
            (5, "Integrantes de la C4003E Amazon".to_string()),
            (647, "PRECONSTRUCCION-RW".to_string()),
            (10, "Limited Access System Group For List abc".to_string()),
            (11, "SharingLinks.12345".to_string()),
            (12, "   ".to_string()),
            (13, "administracion_082_opera-ro".to_string()),
            (14, "PRECONSTRUCCION-RW".to_string()),
        ];
        let mut matched = HashSet::new();
        matched.insert(5);

        let others = compute_other_user_groups(&user_groups, &matched);
        assert_eq!(
            others,
            vec![
                "administracion_082_opera-ro".to_string(),
                "PRECONSTRUCCION-RW".to_string(),
            ]
        );
    }

    #[test]
    fn test_parse_recycle_bin_item_json() {
        let file_json = serde_json::json!({
            "Id": "11111111-2222-3333-4444-555555555555",
            "Title": "Plano.pdf",
            "LeafName": "Plano.pdf",
            "DirName": "sites/C4003E/Documentos compartidos/PRECONSTRUCCION",
            "ItemType": 1,
            "ItemState": 1,
            "Size": "204800",
            "DeletedDate": "2026-12-01T10:00:00Z",
            "DeletedByName": "Aranda Cordoba, Hector",
            "DeletedByEmail": "haranda@acciona.com",
            "AuthorName": "Novella Benavent, Francisco Javier"
        });
        let file_item = parse_recycle_bin_item_json(&file_json).unwrap();
        assert_eq!(file_item.id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(file_item.leaf_name, "Plano.pdf");
        assert!(!file_item.is_folder);
        assert_eq!(file_item.item_type_label, "File");
        assert_eq!(file_item.item_state, 1);
        assert_eq!(file_item.size_bytes, 204_800);

        let folder_json = serde_json::json!({
            "Id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "Title": "Subcarpeta",
            "LeafName": "Subcarpeta",
            "DirName": "sites/C4003E/Documentos compartidos/PRECONSTRUCCION",
            "ItemType": 5,
            "ItemState": 2,
            "Size": 4096,
            "DeletedDate": "2026-12-01T11:30:00Z",
            "DeletedByName": "Usuario Prueba",
            "DeletedByEmail": "prueba@acciona.com",
            "AuthorName": "Usuario Prueba"
        });
        let folder_item = parse_recycle_bin_item_json(&folder_json).unwrap();
        assert!(folder_item.is_folder);
        assert_eq!(folder_item.item_type_label, "Folder");
        assert_eq!(folder_item.item_state, 2);
        assert_eq!(folder_item.size_bytes, 4096);
    }

    #[test]
    fn test_resolve_library_folder_access_entries_unique_and_inherited_modes() {
        let root_state = EffectiveScopeState {
            has_unique: false,
            has_access: true,
            effective_level: "Read".to_string(),
            granted_via: vec!["Visitors (Read)".to_string()],
        };
        let folders = vec![
            ScannedLibraryFolder {
                rel_path: "01_Public/Sub".to_string(),
                server_relative_url: "/sites/Test/Docs/01_Public/Sub".to_string(),
                has_unique: false,
            },
            ScannedLibraryFolder {
                rel_path: "01_Public".to_string(),
                server_relative_url: "/sites/Test/Docs/01_Public".to_string(),
                has_unique: false,
            },
            ScannedLibraryFolder {
                rel_path: "02_Work".to_string(),
                server_relative_url: "/sites/Test/Docs/02_Work".to_string(),
                has_unique: true,
            },
            ScannedLibraryFolder {
                rel_path: "02_Work/Child".to_string(),
                server_relative_url: "/sites/Test/Docs/02_Work/Child".to_string(),
                has_unique: false,
            },
            ScannedLibraryFolder {
                rel_path: "03_Private".to_string(),
                server_relative_url: "/sites/Test/Docs/03_Private".to_string(),
                has_unique: true,
            },
            ScannedLibraryFolder {
                rel_path: "03_Private/SecretSub".to_string(),
                server_relative_url: "/sites/Test/Docs/03_Private/SecretSub".to_string(),
                has_unique: false,
            },
        ];

        let mut unique_states = HashMap::new();
        unique_states.insert(
            "02_Work".to_string(),
            EffectiveScopeState {
                has_unique: true,
                has_access: true,
                effective_level: "Contribute".to_string(),
                granted_via: vec!["TeamWork (Contribute)".to_string()],
            },
        );
        unique_states.insert(
            "03_Private".to_string(),
            EffectiveScopeState {
                has_unique: true,
                has_access: false,
                effective_level: "None".to_string(),
                granted_via: Vec::new(),
            },
        );

        // Mode 1: unique-only (excludes folders without access such as 03_Private)
        let mode1 = resolve_library_folder_access_entries(
            "https://contoso.sharepoint.com",
            "Docs",
            "/sites/Test/Docs",
            &root_state,
            &folders,
            &unique_states,
            "",
            false,
        );
        assert_eq!(mode1.len(), 2);
        assert_eq!(mode1[0].scope_kind, "Library");
        assert_eq!(mode1[0].web_url, "https://contoso.sharepoint.com/sites/Test/Docs");
        assert_eq!(mode1[1].relative_path, "02_Work");
        assert_eq!(mode1[1].web_url, "https://contoso.sharepoint.com/sites/Test/Docs/02_Work");
        assert!(mode1[1].has_access);
        assert_eq!(mode1[1].effective_level, "Contribute");

        // Mode 2: include inherited (excludes both 03_Private and 03_Private/SecretSub)
        let mode2 = resolve_library_folder_access_entries(
            "https://contoso.sharepoint.com",
            "Docs",
            "/sites/Test/Docs",
            &root_state,
            &folders,
            &unique_states,
            "",
            true,
        );
        let paths: Vec<&str> = mode2.iter().map(|e| e.relative_path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "",
                "01_Public",
                "02_Work",
                "01_Public/Sub",
                "02_Work/Child",
            ]
        );
        // 02_Work/Child inherits Contribute from 02_Work; 03_Private/SecretSub is NOT listed!
        let child = mode2.iter().find(|e| e.relative_path == "02_Work/Child").unwrap();
        assert_eq!(child.effective_level, "Contribute");
        assert!(!child.has_unique_permissions);

        // Prefix filter on 02_Work with inherited
        let filtered = resolve_library_folder_access_entries(
            "https://contoso.sharepoint.com",
            "Docs",
            "/sites/Test/Docs",
            &root_state,
            &folders,
            &unique_states,
            "02_Work",
            true,
        );
        let filtered_paths: Vec<&str> = filtered.iter().map(|e| e.relative_path.as_str()).collect();
        assert_eq!(filtered_paths, vec!["02_Work", "02_Work/Child"]);
    }

    #[test]
    fn test_effective_scan_max_depth_adaptive_and_explicit() {
        assert_eq!(effective_scan_max_depth(None, 212_532), Some(2));
        assert_eq!(effective_scan_max_depth(None, 5_000), Some(3));
        assert_eq!(effective_scan_max_depth(Some(4), 212_532), Some(4));
        assert_eq!(effective_scan_max_depth(Some(0), 212_532), None);
    }
}
