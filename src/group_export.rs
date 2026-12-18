use crate::api::spo::SpoClient;
use crate::importer::sanitize_csv_cell;
use crate::models::{GroupKind, SpoGroup, SpoUser, SITE_COLLECTION_ADMINS_GROUP_ID};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupExportFormat {
    Csv,
    Json,
}

impl GroupExportFormat {
    pub fn from_path_or_override(
        path: &Path,
        format_override: Option<GroupExportFormat>,
    ) -> GroupExportFormat {
        if let Some(fmt) = format_override {
            return fmt;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "json" {
            GroupExportFormat::Json
        } else {
            GroupExportFormat::Csv
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            GroupExportFormat::Csv => "csv",
            GroupExportFormat::Json => "json",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GroupExportOptions {
    pub include_empty: bool,
    pub unique: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedMemberRow {
    pub user_id: i64,
    pub user_title: String,
    pub email: String,
    pub upn: String,
    pub login_name: String,
    pub principal_type: i32,
    pub principal_type_label: String,
    pub is_site_admin: bool,
}

impl From<&SpoUser> for ExportedMemberRow {
    fn from(u: &SpoUser) -> Self {
        Self {
            user_id: u.id,
            user_title: u.title.clone(),
            email: u.email.clone(),
            upn: u.upn.clone().unwrap_or_default(),
            login_name: u.login_name.clone(),
            principal_type: u.principal_type,
            principal_type_label: principal_type_label(u.principal_type).to_string(),
            is_site_admin: u.is_site_admin,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedGroupMembers {
    pub group_id: i64,
    pub group_title: String,
    pub group_kind: String,
    pub group_roles: Vec<String>,
    pub member_count: usize,
    pub members: Vec<ExportedMemberRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMembersExportReport {
    pub site_url: String,
    pub exported_at: String,
    pub groups_count: usize,
    pub total_memberships: usize,
    pub unique_users: usize,
    pub groups: Vec<ExportedGroupMembers>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniqueUserExportRow {
    pub user_id: i64,
    pub user_title: String,
    pub email: String,
    pub upn: String,
    pub login_name: String,
    pub principal_type: i32,
    pub principal_type_label: String,
    pub is_site_admin: bool,
    pub groups: Vec<String>,
    pub group_roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniqueGroupMembersExportReport {
    pub site_url: String,
    pub exported_at: String,
    pub groups_count: usize,
    pub unique_users: usize,
    pub users: Vec<UniqueUserExportRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupExportSummary {
    pub groups_count: usize,
    pub total_rows: usize,
    pub unique_users: usize,
    pub path: String,
    pub format: GroupExportFormat,
}

#[derive(Debug, Serialize)]
struct CsvMembershipRow {
    site_url: String,
    group_id: String,
    group_title: String,
    group_kind: String,
    group_roles: String,
    user_id: String,
    user_title: String,
    email: String,
    upn: String,
    login_name: String,
    principal_type: String,
    is_site_admin: String,
}

#[derive(Debug, Serialize)]
struct CsvUniqueUserRow {
    site_url: String,
    user_id: String,
    user_title: String,
    email: String,
    upn: String,
    login_name: String,
    principal_type: String,
    is_site_admin: String,
    groups: String,
    group_roles: String,
}

pub fn principal_type_label(pt: i32) -> &'static str {
    match pt {
        1 => "User",
        4 => "SecurityGroup",
        8 => "SharePointGroup",
        _ => "Other",
    }
}

/// Virtual group representing SharePoint Site Collection Administrators (`[SCA]`).
pub fn virtual_sca_group() -> SpoGroup {
    SpoGroup {
        id: SITE_COLLECTION_ADMINS_GROUP_ID,
        title: "Administradores de colección de sitios (SCA)".to_string(),
        description: "Site Collection Administrators".to_string(),
        owner_title: "Site Collection".to_string(),
        kind: GroupKind::SiteCollectionAdmin,
        permission_levels: vec!["Site Collection Admin".to_string()],
    }
}

/// Returns true if the user-supplied group selector refers to the virtual `[SCA]` group.
pub fn is_sca_selector(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "-1" | "sca" | "[sca]" | "site collection admin" | "site collection admins"
    )
}

fn member_dedup_key(m: &ExportedMemberRow) -> String {
    let candidate = if !m.email.trim().is_empty() {
        m.email.trim()
    } else if !m.upn.trim().is_empty() {
        m.upn.trim()
    } else if !m.login_name.trim().is_empty() {
        m.login_name
            .trim()
            .split('|')
            .next_back()
            .unwrap_or(m.login_name.trim())
    } else {
        return format!("id:{}", m.user_id);
    };
    candidate.to_ascii_lowercase()
}

/// Collect members for all `target_groups` from SharePoint Online.
pub async fn collect_groups_members(
    spo: &SpoClient,
    site_url: &str,
    target_groups: &[SpoGroup],
) -> Result<GroupMembersExportReport> {
    let mut exported_groups = Vec::with_capacity(target_groups.len());
    let mut total_memberships = 0usize;
    let mut unique_keys = BTreeSet::new();

    for grp in target_groups {
        let raw_members = if grp.id == SITE_COLLECTION_ADMINS_GROUP_ID {
            spo.get_site_collection_admins(site_url)
                .await
                .with_context(|| format!("Error leyendo administradores [SCA] de '{}'", site_url))?
        } else {
            spo.get_group_members(site_url, grp.id)
                .await
                .with_context(|| {
                    format!(
                        "Error leyendo miembros del grupo '{}' (Id: {})",
                        grp.title, grp.id
                    )
                })?
        };

        let members: Vec<ExportedMemberRow> = raw_members.iter().map(ExportedMemberRow::from).collect();
        for m in &members {
            unique_keys.insert(member_dedup_key(m));
        }
        total_memberships += members.len();

        exported_groups.push(ExportedGroupMembers {
            group_id: grp.id,
            group_title: grp.title.clone(),
            group_kind: grp.kind.badge().to_string(),
            group_roles: grp.permission_levels.clone(),
            member_count: members.len(),
            members,
        });
    }

    Ok(GroupMembersExportReport {
        site_url: site_url.to_string(),
        exported_at: chrono::Utc::now().to_rfc3339(),
        groups_count: exported_groups.len(),
        total_memberships,
        unique_users: unique_keys.len(),
        groups: exported_groups,
    })
}

fn build_unique_users_list(report: &GroupMembersExportReport) -> Vec<UniqueUserExportRow> {
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut users: Vec<UniqueUserExportRow> = Vec::new();

    for grp in &report.groups {
        for m in &grp.members {
            let key = member_dedup_key(m);
            if let Some(&idx) = index_by_key.get(&key) {
                let entry = &mut users[idx];
                if !entry.groups.iter().any(|g| g == &grp.group_title) {
                    entry.groups.push(grp.group_title.clone());
                }
                for role in &grp.group_roles {
                    if !entry.group_roles.iter().any(|r| r == role) {
                        entry.group_roles.push(role.clone());
                    }
                }
                entry.is_site_admin |= m.is_site_admin;
            } else {
                let idx = users.len();
                index_by_key.insert(key, idx);
                users.push(UniqueUserExportRow {
                    user_id: m.user_id,
                    user_title: m.user_title.clone(),
                    email: m.email.clone(),
                    upn: m.upn.clone(),
                    login_name: m.login_name.clone(),
                    principal_type: m.principal_type,
                    principal_type_label: m.principal_type_label.clone(),
                    is_site_admin: m.is_site_admin,
                    groups: vec![grp.group_title.clone()],
                    group_roles: grp.group_roles.clone(),
                });
            }
        }
    }

    users
}

/// Write a collected `GroupMembersExportReport` to `.csv` or `.json` with CSV formula sanitization
/// and `0o600` permissions on Unix.
pub fn write_group_members_export(
    report: &GroupMembersExportReport,
    output_path: &Path,
    format_override: Option<GroupExportFormat>,
    opts: &GroupExportOptions,
) -> Result<GroupExportSummary> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| {
                format!("No se pudo crear el directorio '{}'", parent.display())
            })?;
        }
    }

    let format = GroupExportFormat::from_path_or_override(output_path, format_override);
    let total_rows = match format {
        GroupExportFormat::Csv => write_csv_export(report, output_path, opts)?,
        GroupExportFormat::Json => write_json_export(report, output_path, opts)?,
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(output_path, fs::Permissions::from_mode(0o600));
    }

    Ok(GroupExportSummary {
        groups_count: report.groups_count,
        total_rows,
        unique_users: report.unique_users,
        path: output_path.display().to_string(),
        format,
    })
}

fn write_csv_export(
    report: &GroupMembersExportReport,
    output_path: &Path,
    opts: &GroupExportOptions,
) -> Result<usize> {
    let mut wtr = csv::Writer::from_path(output_path)
        .with_context(|| format!("No se pudo crear '{}'", output_path.display()))?;
    let mut rows_written = 0usize;

    if opts.unique {
        let users = build_unique_users_list(report);
        for u in &users {
            wtr.serialize(CsvUniqueUserRow {
                site_url: sanitize_csv_cell(&report.site_url),
                user_id: u.user_id.to_string(),
                user_title: sanitize_csv_cell(&u.user_title),
                email: sanitize_csv_cell(&u.email),
                upn: sanitize_csv_cell(&u.upn),
                login_name: sanitize_csv_cell(&u.login_name),
                principal_type: sanitize_csv_cell(&u.principal_type_label),
                is_site_admin: u.is_site_admin.to_string(),
                groups: sanitize_csv_cell(&u.groups.join(" | ")),
                group_roles: sanitize_csv_cell(&u.group_roles.join(" | ")),
            })?;
            rows_written += 1;
        }
        wtr.flush()?;
        return Ok(rows_written);
    }

    for grp in &report.groups {
        let roles_joined = grp.group_roles.join(" | ");
        if grp.members.is_empty() {
            if opts.include_empty {
                wtr.serialize(CsvMembershipRow {
                    site_url: sanitize_csv_cell(&report.site_url),
                    group_id: grp.group_id.to_string(),
                    group_title: sanitize_csv_cell(&grp.group_title),
                    group_kind: sanitize_csv_cell(&grp.group_kind),
                    group_roles: sanitize_csv_cell(&roles_joined),
                    user_id: String::new(),
                    user_title: String::new(),
                    email: String::new(),
                    upn: String::new(),
                    login_name: String::new(),
                    principal_type: String::new(),
                    is_site_admin: String::new(),
                })?;
                rows_written += 1;
            }
            continue;
        }

        for m in &grp.members {
            wtr.serialize(CsvMembershipRow {
                site_url: sanitize_csv_cell(&report.site_url),
                group_id: grp.group_id.to_string(),
                group_title: sanitize_csv_cell(&grp.group_title),
                group_kind: sanitize_csv_cell(&grp.group_kind),
                group_roles: sanitize_csv_cell(&roles_joined),
                user_id: m.user_id.to_string(),
                user_title: sanitize_csv_cell(&m.user_title),
                email: sanitize_csv_cell(&m.email),
                upn: sanitize_csv_cell(&m.upn),
                login_name: sanitize_csv_cell(&m.login_name),
                principal_type: sanitize_csv_cell(&m.principal_type_label),
                is_site_admin: m.is_site_admin.to_string(),
            })?;
            rows_written += 1;
        }
    }
    wtr.flush()?;
    Ok(rows_written)
}

fn write_json_export(
    report: &GroupMembersExportReport,
    output_path: &Path,
    opts: &GroupExportOptions,
) -> Result<usize> {
    if opts.unique {
        let users = build_unique_users_list(report);
        let unique_report = UniqueGroupMembersExportReport {
            site_url: report.site_url.clone(),
            exported_at: report.exported_at.clone(),
            groups_count: report.groups_count,
            unique_users: users.len(),
            users,
        };
        let json = serde_json::to_string_pretty(&unique_report)?;
        fs::write(output_path, json)?;
        Ok(unique_report.unique_users)
    } else {
        let json = serde_json::to_string_pretty(report)?;
        fs::write(output_path, json)?;
        Ok(report.total_memberships)
    }
}

fn sanitize_filename_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Generate a default `.csv` filename matching `.gitignore`'s `exported-*.csv` pattern.
pub fn default_export_filename(site_url: &str, group_title_if_single: Option<&str>) -> String {
    let site_slug = site_url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .map(sanitize_filename_segment)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "site".to_string());

    if let Some(grp_title) = group_title_if_single {
        let grp_slug = sanitize_filename_segment(grp_title);
        if !grp_slug.is_empty() {
            return format!("exported-group-members-{}-{}.csv", site_slug, grp_slug);
        }
    }
    format!("exported-group-members-{}.csv", site_slug)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPermExportSummary {
    pub rows_written: usize,
    pub path: String,
    pub format: GroupExportFormat,
}

#[derive(Debug, Serialize)]
struct CsvUserPermissionRow {
    site_url: String,
    user_title: String,
    user_email: String,
    user_login_name: String,
    is_site_admin: String,
    scope_kind: String,
    library: String,
    relative_path: String,
    web_url: String,
    has_unique_permissions: String,
    has_access: String,
    effective_level: String,
    granted_via: String,
}

/// Generate a default `.csv` filename for user permissions export (`exported-user-perms-...csv`).
pub fn default_user_perms_export_filename(site_url: &str, user_identifier: &str) -> String {
    let site_slug = site_url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .map(sanitize_filename_segment)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "site".to_string());
    let user_slug = sanitize_filename_segment(user_identifier);
    if user_slug.is_empty() {
        format!("exported-user-perms-{}.csv", site_slug)
    } else {
        format!("exported-user-perms-{}-{}.csv", site_slug, user_slug)
    }
}

/// Write a `UserEffectivePermissionsReport` (including `accessible_folders` when present)
/// to `.csv` or `.json` with CSV formula-injection sanitization and `0o600` Unix permissions.
pub fn write_user_permissions_export(
    report: &crate::models::UserEffectivePermissionsReport,
    output_path: &Path,
    format_override: Option<GroupExportFormat>,
) -> Result<UserPermExportSummary> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| {
                format!("No se pudo crear el directorio '{}'", parent.display())
            })?;
        }
    }

    let format = GroupExportFormat::from_path_or_override(output_path, format_override);
    let rows_written = match format {
        GroupExportFormat::Json => {
            let json = serde_json::to_string_pretty(report)?;
            fs::write(output_path, json)?;
            if report.accessible_folders.is_empty() {
                1
            } else {
                report.accessible_folders.len()
            }
        }
        GroupExportFormat::Csv => {
            let mut wtr = csv::Writer::from_path(output_path)
                .with_context(|| format!("No se pudo crear '{}'", output_path.display()))?;
            let mut count = 0usize;
            if report.accessible_folders.is_empty() {
                let via = report
                    .sources
                    .iter()
                    .map(|s| format!("[{}] {} ({})", s.source_type, s.source_name, s.roles.join(", ")))
                    .collect::<Vec<_>>()
                    .join(" | ");
                wtr.serialize(CsvUserPermissionRow {
                    site_url: sanitize_csv_cell(&report.site_url),
                    user_title: sanitize_csv_cell(&report.user_title),
                    user_email: sanitize_csv_cell(&report.user_email),
                    user_login_name: sanitize_csv_cell(&report.user_login_name),
                    is_site_admin: report.is_site_admin.to_string(),
                    scope_kind: sanitize_csv_cell(&report.scope_kind),
                    library: if report.scope_kind == "Library" {
                        sanitize_csv_cell(&report.scope_target)
                    } else {
                        String::new()
                    },
                    relative_path: if report.scope_kind == "Folder" {
                        sanitize_csv_cell(&report.scope_target)
                    } else {
                        String::new()
                    },
                    web_url: sanitize_csv_cell(&report.site_url),
                    has_unique_permissions: report
                        .has_unique_role_assignments
                        .map(|b| b.to_string())
                        .unwrap_or_default(),
                    has_access: report.has_any_access.to_string(),
                    effective_level: sanitize_csv_cell(&report.effective_level_summary),
                    granted_via: sanitize_csv_cell(&via),
                })?;
                count = 1;
            } else {
                for entry in &report.accessible_folders {
                    wtr.serialize(CsvUserPermissionRow {
                        site_url: sanitize_csv_cell(&report.site_url),
                        user_title: sanitize_csv_cell(&report.user_title),
                        user_email: sanitize_csv_cell(&report.user_email),
                        user_login_name: sanitize_csv_cell(&report.user_login_name),
                        is_site_admin: report.is_site_admin.to_string(),
                        scope_kind: sanitize_csv_cell(&entry.scope_kind),
                        library: sanitize_csv_cell(&entry.library),
                        relative_path: sanitize_csv_cell(&entry.relative_path),
                        web_url: sanitize_csv_cell(&entry.web_url),
                        has_unique_permissions: entry.has_unique_permissions.to_string(),
                        has_access: entry.has_access.to_string(),
                        effective_level: sanitize_csv_cell(&entry.effective_level),
                        granted_via: sanitize_csv_cell(&entry.granted_via.join(" | ")),
                    })?;
                    count += 1;
                }
            }
            wtr.flush()?;
            count
        }
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(output_path, fs::Permissions::from_mode(0o600));
    }

    Ok(UserPermExportSummary {
        rows_written,
        path: output_path.display().to_string(),
        format,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_report() -> GroupMembersExportReport {
        GroupMembersExportReport {
            site_url: "https://contoso.sharepoint.com/sites/TestSite".to_string(),
            exported_at: "2026-12-16T16:00:00Z".to_string(),
            groups_count: 3,
            total_memberships: 3,
            unique_users: 2,
            groups: vec![
                ExportedGroupMembers {
                    group_id: -1,
                    group_title: "Administradores de colección de sitios (SCA)".to_string(),
                    group_kind: "[SCA]".to_string(),
                    group_roles: vec!["Site Collection Admin".to_string()],
                    member_count: 1,
                    members: vec![ExportedMemberRow {
                        user_id: 10,
                        user_title: "=Alice Admin".to_string(),
                        email: "alice@contoso.com".to_string(),
                        upn: "alice@contoso.com".to_string(),
                        login_name: "i:0#.f|membership|alice@contoso.com".to_string(),
                        principal_type: 1,
                        principal_type_label: "User".to_string(),
                        is_site_admin: true,
                    }],
                },
                ExportedGroupMembers {
                    group_id: 5,
                    group_title: "Integrantes de TestSite".to_string(),
                    group_kind: "[Members]".to_string(),
                    group_roles: vec!["Contribute".to_string()],
                    member_count: 2,
                    members: vec![
                        ExportedMemberRow {
                            user_id: 10,
                            user_title: "=Alice Admin".to_string(),
                            email: "alice@contoso.com".to_string(),
                            upn: "alice@contoso.com".to_string(),
                            login_name: "i:0#.f|membership|alice@contoso.com".to_string(),
                            principal_type: 1,
                            principal_type_label: "User".to_string(),
                            is_site_admin: true,
                        },
                        ExportedMemberRow {
                            user_id: 11,
                            user_title: "+Bob Builder".to_string(),
                            email: "bob@contoso.com".to_string(),
                            upn: "bob@contoso.com".to_string(),
                            login_name: "i:0#.f|membership|bob@contoso.com".to_string(),
                            principal_type: 1,
                            principal_type_label: "User".to_string(),
                            is_site_admin: false,
                        },
                    ],
                },
                ExportedGroupMembers {
                    group_id: 9,
                    group_title: "Empty Custom Group".to_string(),
                    group_kind: "[Custom]".to_string(),
                    group_roles: vec![],
                    member_count: 0,
                    members: vec![],
                },
            ],
        }
    }

    fn temp_file(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("spoiberia_test_{}_{}", std::process::id(), name));
        p
    }

    #[test]
    fn test_csv_export_normal_and_include_empty_and_sanitization() {
        let report = sample_report();
        let path = temp_file("normal.csv");
        let summary = write_group_members_export(
            &report,
            &path,
            None,
            &GroupExportOptions {
                include_empty: true,
                unique: false,
            },
        )
        .unwrap();

        assert_eq!(summary.groups_count, 3);
        assert_eq!(summary.total_rows, 4); // 3 memberships + 1 empty group row
        assert_eq!(summary.unique_users, 2);
        assert_eq!(summary.format, GroupExportFormat::Csv);

        let content = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(
            lines[0],
            "site_url,group_id,group_title,group_kind,group_roles,user_id,user_title,email,upn,login_name,principal_type,is_site_admin"
        );
        assert!(content.contains("'=Alice Admin"));
        assert!(content.contains("'+Bob Builder"));
        assert!(content.contains("Empty Custom Group,[Custom]"));
    }

    #[test]
    fn test_csv_export_unique_deduplicates_users() {
        let report = sample_report();
        let path = temp_file("unique.csv");
        let summary = write_group_members_export(
            &report,
            &path,
            Some(GroupExportFormat::Csv),
            &GroupExportOptions {
                include_empty: false,
                unique: true,
            },
        )
        .unwrap();

        assert_eq!(summary.total_rows, 2);
        let content = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "site_url,user_id,user_title,email,upn,login_name,principal_type,is_site_admin,groups,group_roles"
        );
        assert!(lines[1].contains("Administradores de colección de sitios (SCA) | Integrantes de TestSite"));
        assert!(lines[1].contains("Site Collection Admin | Contribute"));
    }

    #[test]
    fn test_json_export_normal_and_unique() {
        let report = sample_report();
        let path_normal = temp_file("normal.json");
        let sum_normal = write_group_members_export(
            &report,
            &path_normal,
            None,
            &GroupExportOptions::default(),
        )
        .unwrap();
        assert_eq!(sum_normal.format, GroupExportFormat::Json);
        assert_eq!(sum_normal.total_rows, 3);
        let parsed: GroupMembersExportReport =
            serde_json::from_str(&fs::read_to_string(&path_normal).unwrap()).unwrap();
        let _ = fs::remove_file(&path_normal);
        assert_eq!(parsed.groups.len(), 3);
        assert_eq!(parsed.unique_users, 2);

        let path_unique = temp_file("unique.json");
        let sum_unique = write_group_members_export(
            &report,
            &path_unique,
            None,
            &GroupExportOptions {
                include_empty: false,
                unique: true,
            },
        )
        .unwrap();
        assert_eq!(sum_unique.total_rows, 2);
        let parsed_unique: UniqueGroupMembersExportReport =
            serde_json::from_str(&fs::read_to_string(&path_unique).unwrap()).unwrap();
        let _ = fs::remove_file(&path_unique);
        assert_eq!(parsed_unique.users.len(), 2);
        assert_eq!(parsed_unique.users[0].groups.len(), 2);
    }

    #[test]
    fn test_sca_selector_and_default_filename() {
        assert!(is_sca_selector("[SCA]"));
        assert!(is_sca_selector("sca"));
        assert!(is_sca_selector("-1"));
        assert!(!is_sca_selector("Integrantes"));

        assert_eq!(
            default_export_filename("https://acciona365.sharepoint.com/sites/TESTSPO/", None),
            "exported-group-members-testspo.csv"
        );
        assert_eq!(
            default_export_filename(
                "https://acciona365.sharepoint.com/sites/TESTSPO",
                Some("Integrantes de TESTSPO")
            ),
            "exported-group-members-testspo-integrantes-de-testspo.csv"
        );
    }

    #[test]
    fn test_user_permissions_csv_and_json_export() {
        use crate::models::{PermissionSource, UserEffectivePermissionsReport, UserFolderAccessEntry};

        let report = UserEffectivePermissionsReport {
            site_url: "https://contoso.sharepoint.com/sites/TestSite".to_string(),
            scope_kind: "Site".to_string(),
            scope_target: "https://contoso.sharepoint.com/sites/TestSite".to_string(),
            has_unique_role_assignments: None,
            user_title: "=Ana García".to_string(),
            user_email: "ana@contoso.com".to_string(),
            user_login_name: "i:0#.f|membership|ana@contoso.com".to_string(),
            is_site_admin: false,
            has_any_access: true,
            effective_level_summary: "Read".to_string(),
            effective_permissions: vec!["ViewListItems".to_string()],
            permission_mask_high: 0,
            permission_mask_low: 1,
            sources: vec![PermissionSource {
                source_type: "SharePointGroup".to_string(),
                source_name: "Visitors".to_string(),
                roles: vec!["Read".to_string()],
            }],
            other_user_groups: vec![],
            notes: vec![],
            folder_scan_mode: Some("unique".to_string()),
            accessible_folders: vec![
                UserFolderAccessEntry {
                    library: "Documentos".to_string(),
                    relative_path: String::new(),
                    web_url: "https://contoso.sharepoint.com/sites/TestSite/Documentos%20compartidos".to_string(),
                    scope_kind: "Library".to_string(),
                    has_unique_permissions: false,
                    has_access: true,
                    effective_level: "Read".to_string(),
                    granted_via: vec!["Visitors (Read)".to_string()],
                },
                UserFolderAccessEntry {
                    library: "Documentos".to_string(),
                    relative_path: "01_Private".to_string(),
                    web_url: "https://contoso.sharepoint.com/sites/TestSite/Documentos%20compartidos/01_Private".to_string(),
                    scope_kind: "Folder".to_string(),
                    has_unique_permissions: true,
                    has_access: true,
                    effective_level: "Contribute".to_string(),
                    granted_via: vec!["+TeamA (Contribute)".to_string()],
                },
            ],
        };

        let csv_path = temp_file("user_perms.csv");
        let csv_sum = write_user_permissions_export(&report, &csv_path, None).unwrap();
        assert_eq!(csv_sum.format, GroupExportFormat::Csv);
        assert_eq!(csv_sum.rows_written, 2);
        let csv_content = fs::read_to_string(&csv_path).unwrap();
        let _ = fs::remove_file(&csv_path);
        assert!(csv_content.contains("'=Ana García"));
        assert!(csv_content.contains("'+TeamA (Contribute)"));
        assert!(csv_content.contains("Documentos,01_Private,https://contoso.sharepoint.com/sites/TestSite/Documentos%20compartidos/01_Private,true,true,Contribute"));

        let json_path = temp_file("user_perms.json");
        let json_sum = write_user_permissions_export(&report, &json_path, None).unwrap();
        assert_eq!(json_sum.format, GroupExportFormat::Json);
        let parsed: UserEffectivePermissionsReport =
            serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
        let _ = fs::remove_file(&json_path);
        assert_eq!(parsed.accessible_folders.len(), 2);
        assert_eq!(parsed.folder_scan_mode.as_deref(), Some("unique"));
    }
}
