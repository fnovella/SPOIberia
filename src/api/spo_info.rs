use crate::api::spo::{BasePermissionsMask, SpoClient, SpoValueList, SPO_JSON_ACCEPT};
use crate::api::{send_with_retry, validate_guid, validate_relative_folder_path};
use crate::models::{
    FolderPermissionEntry, PermissionSource, RecycleBinItem, RecycleBinReport, SiteStorageMetrics,
    StorageMetricEntry, UserEffectivePermissionsReport,
};
use anyhow::{anyhow, Result};
use futures::stream::{self, StreamExt};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Deserialize)]
struct RawGroupIdTitle {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "Title", default)]
    title: String,
}

#[derive(Debug, Deserialize)]
struct RawRoleAssignment {
    #[serde(rename = "Member")]
    member: Option<RawPrincipal>,
    #[serde(rename = "RoleDefinitionBindings", default)]
    role_definition_bindings: Vec<RawRoleDefBinding>,
}

#[derive(Debug, Deserialize)]
struct RawPrincipal {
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
struct RawRoleDefBinding {
    #[serde(rename = "Name")]
    name: String,
}

fn json_val_to_u64(v: &serde_json::Value) -> Option<u64> {
    match v {
        serde_json::Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
        serde_json::Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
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
    let used_bytes = usage.get("Storage").and_then(json_val_to_u64);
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
    let total_size_bytes = sm.get("TotalSize").and_then(json_val_to_u64).unwrap_or(0);
    let file_stream_size_bytes = sm
        .get("TotalFileStreamSize")
        .and_then(json_val_to_u64)
        .unwrap_or(0);
    let version_overhead_bytes = total_size_bytes.saturating_sub(file_stream_size_bytes);
    let total_file_count = sm
        .get("TotalFileCount")
        .and_then(json_val_to_u64)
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

fn parse_role_assignments_json(raw_list: Vec<RawRoleAssignment>) -> Vec<FolderPermissionEntry> {
    let mut out = Vec::new();
    for ra in raw_list {
        let Some(member) = ra.member else {
            continue;
        };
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
    out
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
    others.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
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
    let size_bytes = val.get("Size").and_then(json_val_to_u64).unwrap_or(0);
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
            let escaped = target_srv_url.replace('\'', "''");
            let encoded = urlencoding::encode(&escaped);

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
                    .filter_map(|item| item.get("Size").and_then(json_val_to_u64))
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

        let escaped_login = user.login_name.replace('\'', "''");
        let encoded_login = urlencoding::encode(&escaped_login);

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
                    let eff_resp = send_with_retry(|| {
                        self.http
                            .get(&eff_url)
                            .bearer_auth(&token)
                            .header("Accept", SPO_JSON_ACCEPT)
                    })
                    .await?;
                    if !eff_resp.status().is_success() {
                        let status = eff_resp.status();
                        let body = eff_resp.text().await.unwrap_or_default();
                        return Err(anyhow!(
                            "Error consultando permisos efectivos en el sitio (HTTP {}): {}",
                            status,
                            body
                        ));
                    }
                    let val: serde_json::Value = eff_resp.json().await?;
                    let mask = parse_effective_permissions_mask(&val)?;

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
                    let eff_resp = send_with_retry(|| {
                        self.http
                            .get(&eff_url)
                            .bearer_auth(&token)
                            .header("Accept", SPO_JSON_ACCEPT)
                    })
                    .await?;
                    if !eff_resp.status().is_success() {
                        let status = eff_resp.status();
                        let body = eff_resp.text().await.unwrap_or_default();
                        return Err(anyhow!(
                            "Error consultando permisos efectivos en biblioteca '{}' (HTTP {}): {}",
                            lib.title,
                            status,
                            body
                        ));
                    }
                    let val: serde_json::Value = eff_resp.json().await?;
                    let mask = parse_effective_permissions_mask(&val)?;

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
                    let escaped_srv = target_srv_url.replace('\'', "''");
                    let encoded_srv = urlencoding::encode(&escaped_srv);

                    let eff_url = format!(
                        "{}/_api/web/GetFolderByServerRelativePath(decodedurl='{}')/ListItemAllFields/getusereffectivepermissions(@user)?@user='{}'",
                        base, encoded_srv, encoded_login
                    );
                    let eff_resp = send_with_retry(|| {
                        self.http
                            .get(&eff_url)
                            .bearer_auth(&token)
                            .header("Accept", SPO_JSON_ACCEPT)
                    })
                    .await?;
                    if !eff_resp.status().is_success() {
                        let status = eff_resp.status();
                        let body = eff_resp.text().await.unwrap_or_default();
                        return Err(anyhow!(
                            "Error consultando permisos efectivos en carpeta '{}' (HTTP {}): {}",
                            target_srv_url,
                            status,
                            body
                        ));
                    }
                    let val: serde_json::Value = eff_resp.json().await?;
                    let mask = parse_effective_permissions_mask(&val)?;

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
        })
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
        match resp.json::<SpoValueList<RawRoleAssignment>>().await {
            Ok(list) => parse_role_assignments_json(list.value),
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
}
