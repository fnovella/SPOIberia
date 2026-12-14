use crate::api::spo::SpoClient;
use crate::api::spo_folders::role_names_equivalent;
use crate::models::{
    CloneConfig, CloneMode, FolderPermissionEntry, GroupKind, SpoFolder, SpoGroup, SpoLibrary,
    SpoRoleDefinition, SpoUser, StagingOp,
};
use crate::staging::StagingQueue;
use anyhow::{anyhow, Result};
use std::collections::{HashMap, HashSet};

pub(crate) fn extract_standard_group_stems(
    site_title: Option<&str>,
    groups: &[SpoGroup],
) -> Vec<String> {
    let mut stems: Vec<String> = Vec::new();
    let mut push_stem = |raw: &str| {
        let s = raw.trim().to_lowercase();
        if !s.is_empty() && !stems.contains(&s) {
            stems.push(s);
        }
    };

    if let Some(title) = site_title {
        push_stem(title);
    }

    const SUFFIXES: &[&str] = &[
        " owners",
        " members",
        " visitors",
        " propietarios",
        " integrantes",
        " miembros",
        " visitantes",
    ];
    const PREFIXES: &[&str] = &[
        "owners of ",
        "members of ",
        "visitors of ",
        "propietarios de la ",
        "propietarios del ",
        "propietarios de ",
        "propietarios ",
        "integrantes de la ",
        "integrantes del ",
        "integrantes de ",
        "integrantes ",
        "miembros de la ",
        "miembros del ",
        "miembros de ",
        "miembros ",
        "visitantes de la ",
        "visitantes del ",
        "visitantes de ",
        "visitantes ",
    ];

    for g in groups {
        if g.kind == GroupKind::Custom {
            continue;
        }
        let low = g.title.trim().to_lowercase();
        for suf in SUFFIXES {
            if let Some(stem) = low.strip_suffix(suf) {
                push_stem(stem);
            }
        }
        for pre in PREFIXES {
            if let Some(stem) = low.strip_prefix(pre) {
                push_stem(stem);
            }
        }
    }

    stems
}

pub(crate) fn effective_standard_group_kind(
    group: &SpoGroup,
    site_stems: &[String],
) -> Option<GroupKind> {
    if group.kind != GroupKind::Custom {
        return Some(group.kind.clone());
    }

    let low = group.title.trim().to_lowercase();
    for s in site_stems {
        if low == format!("{} owners", s)
            || low == format!("owners of {}", s)
            || low == format!("propietarios de {}", s)
            || low == format!("propietarios de la {}", s)
            || low == format!("propietarios del {}", s)
            || low == format!("propietarios {}", s)
            || low == format!("{} propietarios", s)
        {
            return Some(GroupKind::AssociatedOwner);
        }
        if low == format!("{} members", s)
            || low == format!("members of {}", s)
            || low == format!("integrantes de {}", s)
            || low == format!("integrantes de la {}", s)
            || low == format!("integrantes del {}", s)
            || low == format!("integrantes {}", s)
            || low == format!("miembros de {}", s)
            || low == format!("miembros de la {}", s)
            || low == format!("miembros del {}", s)
            || low == format!("miembros {}", s)
            || low == format!("{} integrantes", s)
            || low == format!("{} miembros", s)
        {
            return Some(GroupKind::AssociatedMember);
        }
        if low == format!("{} visitors", s)
            || low == format!("visitors of {}", s)
            || low == format!("visitantes de {}", s)
            || low == format!("visitantes de la {}", s)
            || low == format!("visitantes del {}", s)
            || low == format!("visitantes {}", s)
            || low == format!("{} visitantes", s)
        {
            return Some(GroupKind::AssociatedVisitor);
        }
    }

    None
}

pub(crate) fn build_group_name_map(
    src_groups: &[SpoGroup],
    src_site_title: Option<&str>,
    tgt_groups: &[SpoGroup],
) -> HashMap<String, String> {
    let tgt_owner = tgt_groups
        .iter()
        .find(|g| g.kind == GroupKind::AssociatedOwner)
        .map(|g| g.title.clone());
    let tgt_member = tgt_groups
        .iter()
        .find(|g| g.kind == GroupKind::AssociatedMember)
        .map(|g| g.title.clone());
    let tgt_visitor = tgt_groups
        .iter()
        .find(|g| g.kind == GroupKind::AssociatedVisitor)
        .map(|g| g.title.clone());

    let stems = extract_standard_group_stems(src_site_title, src_groups);
    let mut map = HashMap::new();

    for src in src_groups {
        let key = src.title.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        let target_title = match effective_standard_group_kind(src, &stems) {
            Some(GroupKind::AssociatedOwner) => tgt_owner.clone().unwrap_or_else(|| src.title.clone()),
            Some(GroupKind::AssociatedMember) => {
                tgt_member.clone().unwrap_or_else(|| src.title.clone())
            }
            Some(GroupKind::AssociatedVisitor) => {
                tgt_visitor.clone().unwrap_or_else(|| src.title.clone())
            }
            _ => src.title.clone(),
        };
        map.insert(key, target_title);
    }

    map
}

pub(crate) fn stage_standard_group_site_roles(
    tgt_url: &str,
    src_roles: &[String],
    tgt_grp: &SpoGroup,
    mode: &CloneMode,
    queue: &mut StagingQueue,
) {
    for src_role in src_roles {
        let already_present = tgt_grp
            .permission_levels
            .iter()
            .any(|tgt_role| role_names_equivalent(tgt_role, src_role));
        if !already_present {
            queue.push(StagingOp::AssignSiteRole {
                site_url: tgt_url.to_string(),
                group_title: tgt_grp.title.clone(),
                role_name: src_role.clone(),
            });
        }
    }

    if *mode == CloneMode::Destructive {
        for tgt_role in &tgt_grp.permission_levels {
            if tgt_grp.kind == GroupKind::AssociatedOwner
                && SpoClient::role_name_to_kind(tgt_role) == Some(5)
            {
                continue;
            }
            let still_wanted = src_roles
                .iter()
                .any(|src_role| role_names_equivalent(tgt_role, src_role));
            if !still_wanted {
                queue.push(StagingOp::RemoveSiteRole {
                    site_url: tgt_url.to_string(),
                    group_title: tgt_grp.title.clone(),
                    role_name: tgt_role.clone(),
                });
            }
        }
    }
}

fn is_assignable_hidden_role(role: &SpoRoleDefinition) -> bool {
    let low = role.name.trim().to_lowercase();
    role.role_type_kind == 8
        || matches!(
            low.as_str(),
            "vista restringida" | "restricted view" | "lectura restringida" | "restricted read"
        )
}

fn match_src_m365_group_slot(login_name: &str, src_m365_group_id: Option<&str>) -> Option<GroupKind> {
    let gid = src_m365_group_id?;
    let gid_low = gid
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .to_lowercase();
    if gid_low.is_empty() || gid_low == "00000000-0000-0000-0000-000000000000" {
        return None;
    }
    let login_low = login_name.trim().to_lowercase();
    if !login_low.contains("federateddirectoryclaimprovider|") {
        return None;
    }
    let claim_val = login_low.rsplit('|').next().unwrap_or("");
    if claim_val == format!("{}_o", gid_low) {
        Some(GroupKind::AssociatedOwner)
    } else if claim_val == gid_low {
        Some(GroupKind::AssociatedMember)
    } else {
        None
    }
}

pub(crate) fn member_principal_identifier(user: &SpoUser) -> String {
    if user.principal_type == 4
        && user.email.is_empty()
        && user.upn.as_deref().unwrap_or("").trim().is_empty()
    {
        return user.login_name.trim().to_string();
    }
    let ident = user.clean_identifier();
    if ident.is_empty() {
        user.login_name.trim().to_string()
    } else {
        ident
    }
}

pub(crate) fn is_default_site_principal(
    user: &SpoUser,
    group_kind: &GroupKind,
    site_m365_group_id: Option<&str>,
    current_actor_upn: Option<&str>,
) -> bool {
    let login_low = user.login_name.trim().to_lowercase();
    if login_low.contains("sharepoint\\system") || login_low.contains("app@sharepoint") {
        return true;
    }

    if let Some(gid) = site_m365_group_id {
        let gid_low = gid
            .trim()
            .trim_matches(|c| c == '{' || c == '}')
            .to_lowercase();
        if !gid_low.is_empty()
            && gid_low != "00000000-0000-0000-0000-000000000000"
            && login_low.contains("federateddirectoryclaimprovider|")
        {
            let claim_val = login_low.rsplit('|').next().unwrap_or("");
            if claim_val == gid_low || claim_val == format!("{}_o", gid_low) {
                return true;
            }
        }
    }

    if *group_kind == GroupKind::AssociatedOwner {
        if let Some(actor) = current_actor_upn {
            if crate::staging::user_matches_identifier(user, actor) {
                return true;
            }
        }
    }

    false
}

pub(crate) fn stage_destructive_group_cleanup(
    tgt_url: &str,
    tgt_groups: &[SpoGroup],
    tgt_members_by_group: &HashMap<i64, Vec<SpoUser>>,
    tgt_m365_group_id: Option<&str>,
    current_actor_upn: Option<&str>,
    queue: &mut StagingQueue,
) -> HashSet<String> {
    let mut deleted_tgt_group_titles = HashSet::new();

    for tgt_g in tgt_groups {
        if tgt_g.kind == GroupKind::Custom {
            deleted_tgt_group_titles.insert(tgt_g.title.to_lowercase());
            queue.push(StagingOp::DeleteGroup {
                site_url: tgt_url.to_string(),
                group_id: tgt_g.id,
                group_title: tgt_g.title.clone(),
            });
        } else if let Some(members) = tgt_members_by_group.get(&tgt_g.id) {
            for m in members {
                if is_default_site_principal(
                    m,
                    &tgt_g.kind,
                    tgt_m365_group_id,
                    current_actor_upn,
                ) {
                    continue;
                }
                let ident = member_principal_identifier(m);
                if ident.is_empty() {
                    continue;
                }
                queue.push(StagingOp::RemoveUserFromGroup {
                    site_url: tgt_url.to_string(),
                    group_id: tgt_g.id,
                    group_title: tgt_g.title.clone(),
                    user_id: Some(m.id),
                    user_identifier: ident,
                    user_display_name: m.title.clone(),
                });
            }
        }
    }

    deleted_tgt_group_titles
}

pub(crate) fn stage_destructive_site_offline_sync(
    tgt_url: &str,
    tgt_site_title: &str,
    src_exclude: bool,
    tgt_exclude: bool,
    queue: &mut StagingQueue,
) {
    if src_exclude != tgt_exclude {
        queue.push(StagingOp::SetSiteOfflineSync {
            site_url: tgt_url.to_string(),
            site_title: tgt_site_title.to_string(),
            exclude_from_offline_client: src_exclude,
        });
    }
}

pub(crate) fn stage_destructive_library_sync_and_shortcuts(
    tgt_url: &str,
    src_lib: &SpoLibrary,
    tgt_lib: Option<&SpoLibrary>,
    tgt_lib_title: &str,
    queue: &mut StagingQueue,
) {
    let desired_exclude = src_lib.exclude_from_offline_client;
    let desired_hide_shortcut = src_lib.shortcut_button_hidden;

    if let Some(tlib) = tgt_lib {
        let sync_views_differ = if desired_exclude {
            tlib.views_total > 0 && tlib.views_hiding_sync < tlib.views_total
        } else {
            tlib.views_hiding_sync > 0
        };
        if tlib.exclude_from_offline_client != desired_exclude || sync_views_differ {
            queue.push(StagingOp::SetLibraryOfflineSync {
                site_url: tgt_url.to_string(),
                library_id: tlib.id.clone(),
                library_title: tgt_lib_title.to_string(),
                exclude_from_offline_client: desired_exclude,
                apply_view_formatting: false,
            });
        }

        let shortcut_views_differ = if desired_hide_shortcut {
            tlib.views_total > 0 && !tlib.shortcut_button_hidden
        } else {
            tlib.views_hiding_shortcut > 0
        };
        if shortcut_views_differ {
            queue.push(StagingOp::SetLibraryOneDriveShortcuts {
                site_url: tgt_url.to_string(),
                library_id: tlib.id.clone(),
                library_title: tgt_lib_title.to_string(),
                hide_shortcut_button: desired_hide_shortcut,
            });
        }
    } else {
        if desired_exclude {
            queue.push(StagingOp::SetLibraryOfflineSync {
                site_url: tgt_url.to_string(),
                library_id: String::new(),
                library_title: tgt_lib_title.to_string(),
                exclude_from_offline_client: true,
                apply_view_formatting: false,
            });
        }
        if desired_hide_shortcut {
            queue.push(StagingOp::SetLibraryOneDriveShortcuts {
                site_url: tgt_url.to_string(),
                library_id: String::new(),
                library_title: tgt_lib_title.to_string(),
                hide_shortcut_button: true,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage_site_collection_admins_sync(
    tgt_url: &str,
    mode: &CloneMode,
    src_admins: &[SpoUser],
    tgt_admins: &[SpoUser],
    src_m365_group_id: Option<&str>,
    tgt_m365_group_id: Option<&str>,
    actor_ident: Option<&str>,
    queue: &mut StagingQueue,
) {
    if *mode == CloneMode::Destructive {
        for admin in tgt_admins {
            if is_default_site_principal(
                admin,
                &GroupKind::AssociatedOwner,
                tgt_m365_group_id,
                actor_ident,
            ) {
                continue;
            }
            let ident = member_principal_identifier(admin);
            if ident.is_empty() {
                continue;
            }
            queue.push(StagingOp::SetSiteAdmin {
                site_url: tgt_url.to_string(),
                user_identifier: ident,
                user_display_name: admin.title.clone(),
                is_site_admin: false,
            });
        }
    }

    for admin in src_admins {
        if is_default_site_principal(
            admin,
            &GroupKind::AssociatedOwner,
            src_m365_group_id,
            None,
        ) {
            continue;
        }
        let ident = member_principal_identifier(admin);
        if ident.is_empty() {
            continue;
        }
        if *mode == CloneMode::Additive
            && tgt_admins
                .iter()
                .any(|t| crate::staging::user_matches_identifier(t, &ident))
        {
            continue;
        }
        queue.push(StagingOp::SetSiteAdmin {
            site_url: tgt_url.to_string(),
            user_identifier: ident,
            user_display_name: admin.title.clone(),
            is_site_admin: true,
        });
    }
}

pub(crate) fn resolve_actor_identifier(
    actor_user: Option<&SpoUser>,
    fallback_upn: Option<&str>,
) -> Option<String> {
    if let Some(u) = actor_user {
        let clean = u.clean_identifier();
        let login_suffix = u
            .login_name
            .split('|')
            .next_back()
            .unwrap_or(&u.login_name);
        if !clean.is_empty() && clean.eq_ignore_ascii_case(login_suffix) {
            return Some(clean);
        }
        if !u.login_name.trim().is_empty() {
            return Some(u.login_name.trim().to_string());
        }
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    fallback_upn
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn folder_entry_matches_actor(
    entry: &FolderPermissionEntry,
    actor_user: Option<&SpoUser>,
    actor_upn: Option<&str>,
) -> bool {
    if !entry.principal_type.eq_ignore_ascii_case("User") {
        return false;
    }
    if let Some(u) = actor_user {
        if !u.login_name.trim().is_empty()
            && crate::staging::principal_matches(entry, &u.login_name)
        {
            return true;
        }
        if !u.email.trim().is_empty() && crate::staging::principal_matches(entry, &u.email) {
            return true;
        }
        if let Some(upn) = u.upn.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if crate::staging::principal_matches(entry, upn) {
                return true;
            }
        }
    }
    if let Some(upn) = actor_upn.map(str::trim).filter(|s| !s.is_empty()) {
        if crate::staging::principal_matches(entry, upn) {
            return true;
        }
    }
    false
}

pub(crate) fn source_folder_grants_actor_full_control(
    role_assignments: &[FolderPermissionEntry],
    actor_user: Option<&SpoUser>,
    actor_upn: Option<&str>,
) -> bool {
    role_assignments.iter().any(|ra| {
        folder_entry_matches_actor(ra, actor_user, actor_upn)
            && ra
                .roles
                .iter()
                .any(|r| SpoClient::role_name_to_kind(r) == Some(5))
    })
}

fn map_source_principal(
    ra: &FolderPermissionEntry,
    group_name_map: &HashMap<String, String>,
    src_m365_group_id: Option<&str>,
    tgt_owner_grp: Option<&SpoGroup>,
    tgt_member_grp: Option<&SpoGroup>,
) -> (String, String) {
    if ra.principal_type == "SharePointGroup" {
        let name = group_name_map
            .get(&ra.principal_title.trim().to_lowercase())
            .cloned()
            .unwrap_or_else(|| ra.principal_title.clone());
        (name, ra.principal_type.clone())
    } else if ra.principal_type == "SecurityGroup" {
        match match_src_m365_group_slot(&ra.principal_login_name, src_m365_group_id) {
            Some(GroupKind::AssociatedOwner) => {
                if let Some(tgt_g) = tgt_owner_grp {
                    (tgt_g.title.clone(), "SharePointGroup".to_string())
                } else {
                    (ra.principal_login_name.clone(), ra.principal_type.clone())
                }
            }
            Some(GroupKind::AssociatedMember) => {
                if let Some(tgt_g) = tgt_member_grp {
                    (tgt_g.title.clone(), "SharePointGroup".to_string())
                } else {
                    (ra.principal_login_name.clone(), ra.principal_type.clone())
                }
            }
            _ => (ra.principal_login_name.clone(), ra.principal_type.clone()),
        }
    } else {
        let user_ident = ra
            .principal_login_name
            .split('|')
            .next_back()
            .unwrap_or(&ra.principal_login_name)
            .to_string();
        (user_ident, ra.principal_type.clone())
    }
}

/// Purge any existing unique permissions on the target library, break inheritance cleanly,
/// and replicate all library-level role assignments from source.
/// Returns `true` if the calling actor was not explicitly granted Full Control on the source library
/// and therefore needs a `RemoveLibraryRole` cleanup after folder permissions are staged.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage_unique_library_permissions(
    tgt_url: &str,
    tgt_lib_title: &str,
    src_assignments: &[FolderPermissionEntry],
    group_name_map: &HashMap<String, String>,
    src_m365_group_id: Option<&str>,
    tgt_owner_grp: Option<&SpoGroup>,
    tgt_member_grp: Option<&SpoGroup>,
    actor_user: Option<&SpoUser>,
    actor_upn: Option<&str>,
    queue: &mut StagingQueue,
) -> bool {
    queue.push(StagingOp::ResetLibraryInheritance {
        site_url: tgt_url.to_string(),
        library_title: tgt_lib_title.to_string(),
    });
    queue.push(StagingOp::BreakLibraryInheritance {
        site_url: tgt_url.to_string(),
        library_title: tgt_lib_title.to_string(),
        copy_parent_roles: false,
        clear_subscopes: true,
    });

    for ra in src_assignments {
        let (mapped_principal, mapped_principal_type) = map_source_principal(
            ra,
            group_name_map,
            src_m365_group_id,
            tgt_owner_grp,
            tgt_member_grp,
        );
        for role in &ra.roles {
            queue.push(StagingOp::AssignLibraryRole {
                site_url: tgt_url.to_string(),
                library_title: tgt_lib_title.to_string(),
                principal_name: mapped_principal.clone(),
                principal_type: mapped_principal_type.clone(),
                role_name: role.clone(),
                create_group_if_missing: true,
            });
        }
    }

    let actor_ident = resolve_actor_identifier(actor_user, actor_upn);
    actor_ident.is_some()
        && !source_folder_grants_actor_full_control(src_assignments, actor_user, actor_upn)
}

pub(crate) fn stage_library_actor_fc_cleanup(
    tgt_url: &str,
    tgt_lib_title: &str,
    actor_user: Option<&SpoUser>,
    actor_upn: Option<&str>,
    queue: &mut StagingQueue,
) {
    if let Some(ident) = resolve_actor_identifier(actor_user, actor_upn) {
        queue.push(StagingOp::RemoveLibraryRole {
            site_url: tgt_url.to_string(),
            library_title: tgt_lib_title.to_string(),
            principal_name: ident,
            principal_type: "User".to_string(),
            role_name: "Full Control".to_string(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage_unique_folder_permissions(
    tgt_url: &str,
    tgt_lib_title: &str,
    base_sub: &str,
    unique_folders: &[SpoFolder],
    group_name_map: &HashMap<String, String>,
    src_m365_group_id: Option<&str>,
    tgt_owner_grp: Option<&SpoGroup>,
    tgt_member_grp: Option<&SpoGroup>,
    actor_user: Option<&SpoUser>,
    actor_upn: Option<&str>,
    queue: &mut StagingQueue,
) {
    let actor_ident = resolve_actor_identifier(actor_user, actor_upn);
    let mut actor_fc_cleanup_paths: Vec<String> = Vec::new();

    for ufolder in unique_folders {
        let target_rel_path = if base_sub.is_empty() {
            ufolder.relative_path.clone()
        } else {
            format!("{}/{}", base_sub, ufolder.relative_path.trim_matches('/'))
        };

        queue.push(StagingOp::BreakFolderInheritance {
            site_url: tgt_url.to_string(),
            library_title: tgt_lib_title.to_string(),
            relative_folder_path: target_rel_path.clone(),
            copy_parent_roles: false,
            clear_subscopes: true,
        });

        for ra in &ufolder.role_assignments {
            let (mapped_principal, mapped_principal_type) = map_source_principal(
                ra,
                group_name_map,
                src_m365_group_id,
                tgt_owner_grp,
                tgt_member_grp,
            );

            for role in &ra.roles {
                queue.push(StagingOp::AssignFolderRole {
                    site_url: tgt_url.to_string(),
                    library_title: tgt_lib_title.to_string(),
                    relative_folder_path: target_rel_path.clone(),
                    principal_name: mapped_principal.clone(),
                    principal_type: mapped_principal_type.clone(),
                    role_name: role.clone(),
                    create_group_if_missing: true,
                });
            }
        }

        if actor_ident.is_some()
            && !source_folder_grants_actor_full_control(
                &ufolder.role_assignments,
                actor_user,
                actor_upn,
            )
        {
            actor_fc_cleanup_paths.push(target_rel_path);
        }
    }

    // SharePoint's breakroleinheritance(copyRoleAssignments=false) auto-grants the calling user
    // direct Full Control on every folder. Remove it bottom-up (deepest child first) so a
    // non-SCA actor does not lose access to child folders before they are cleaned up.
    if let Some(ref ident) = actor_ident {
        for rel_path in actor_fc_cleanup_paths.into_iter().rev() {
            queue.push(StagingOp::RemoveFolderRole {
                site_url: tgt_url.to_string(),
                library_title: tgt_lib_title.to_string(),
                relative_folder_path: rel_path,
                principal_name: ident.clone(),
                principal_type: "User".to_string(),
                role_name: "Full Control".to_string(),
            });
        }
    }
}

pub(crate) fn find_missing_role_definitions<'a>(
    src_defs: &'a [SpoRoleDefinition],
    tgt_defs: &[SpoRoleDefinition],
) -> Vec<&'a SpoRoleDefinition> {
    src_defs
        .iter()
        .filter(|src| {
            let clean = src.name.trim();
            if src.role_type_kind == 1
                || clean.eq_ignore_ascii_case("Limited Access")
                || clean.eq_ignore_ascii_case("Acceso limitado")
                || clean.eq_ignore_ascii_case("System.LimitedView")
            {
                return false;
            }
            if src.hidden && !is_assignable_hidden_role(src) {
                return false;
            }
            !tgt_defs.iter().any(|tgt| {
                role_names_equivalent(&tgt.name, clean)
                    || (src.role_type_kind > 0 && tgt.role_type_kind == src.role_type_kind)
            })
        })
        .collect()
}

pub(crate) fn find_divergent_custom_role_definitions<'a>(
    src_defs: &'a [SpoRoleDefinition],
    tgt_defs: &[SpoRoleDefinition],
) -> Vec<(&'a SpoRoleDefinition, i64)> {
    src_defs
        .iter()
        .filter(|src| src.role_type_kind == 0 && !src.hidden)
        .filter_map(|src| {
            let clean = src.name.trim();
            let tgt = tgt_defs.iter().find(|t| {
                t.role_type_kind == 0 && t.name.trim().eq_ignore_ascii_case(clean)
            })?;
            if tgt.base_permissions_high != src.base_permissions_high
                || tgt.base_permissions_low != src.base_permissions_low
                || tgt.description != src.description
            {
                Some((src, tgt.id))
            } else {
                None
            }
        })
        .collect()
}

pub struct SiteClonerEngine {
    spo: SpoClient,
}

pub(crate) fn canonical_site_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        let decoded_path = urlencoding::decode(parsed.path())
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| parsed.path().to_string());
        let norm_path = decoded_path.trim_end_matches('/').to_ascii_lowercase();
        format!("{}://{}{}", parsed.scheme().to_ascii_lowercase(), host, norm_path)
    } else {
        trimmed.to_ascii_lowercase()
    }
}

impl SiteClonerEngine {
    pub fn new(spo: SpoClient) -> Self {
        Self { spo }
    }

    /// Build a complete `StagingQueue` of atomic operations to clone `source_site_url` into `target_site_url`.
    pub async fn plan_clone(&self, cfg: &CloneConfig) -> Result<StagingQueue> {
        self.plan_clone_with_progress(cfg, None).await
    }

    /// Build a complete `StagingQueue` while optionally emitting live phase/item progress events.
    pub async fn plan_clone_with_progress(
        &self,
        cfg: &CloneConfig,
        on_progress: Option<&(dyn Fn(crate::clone_log::ClonePlanProgressEvent) + Send + Sync)>,
    ) -> Result<StagingQueue> {
        use crate::clone_log::ClonePlanProgressEvent;
        use std::time::Instant;

        let emit = |ev: ClonePlanProgressEvent| {
            if let Some(cb) = on_progress {
                cb(ev);
            }
        };

        let mut queue = StagingQueue::new();
        let src_url = cfg.source_site_url.trim_end_matches('/');
        let tgt_url = cfg.target_site_url.trim_end_matches('/');

        if canonical_site_url(src_url) == canonical_site_url(tgt_url) {
            return Err(anyhow!(
                "El sitio origen y el sitio destino no pueden ser el mismo ('{}')",
                src_url
            ));
        }
        if !cfg.target_base_folder.trim().is_empty() {
            crate::api::validate_relative_folder_path(&cfg.target_base_folder)?;
        }

        let t_meta = Instant::now();
        emit(ClonePlanProgressEvent::PhaseStarted {
            key: "metadata",
            detail_es: "Consultando grupos, bibliotecas y metadatos de ambos sitios...".to_string(),
            detail_en: "Querying groups, libraries and metadata from both sites...".to_string(),
            ops_total: queue.len(),
            destructive_total: queue.destructive_ops_count(),
        });

        let src_groups = self.spo.get_site_groups(src_url).await?;
        let tgt_groups = self.spo.get_site_groups(tgt_url).await?;
        let mut src_libs = self.spo.get_document_libraries(src_url).await?;
        let mut tgt_libs = self.spo.get_document_libraries(tgt_url).await?;
        let (src_m365_res, tgt_m365_res, src_title_res, tgt_current_user_res) = tokio::join!(
            self.spo.get_site_m365_group_id(src_url),
            self.spo.get_site_m365_group_id(tgt_url),
            self.spo.get_web_title(src_url),
            self.spo.get_current_user(tgt_url)
        );
        let src_m365_group_id = src_m365_res.ok().flatten();
        let tgt_m365_group_id = tgt_m365_res.ok().flatten();
        let src_site_title = src_title_res
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        let tgt_current_user = tgt_current_user_res.ok();

        let mut deleted_tgt_lib_ids: HashSet<String> = HashSet::new();
        let mut deleted_tgt_group_titles: HashSet<String> = HashSet::new();
        let base_sub_clean = cfg.target_base_folder.trim_matches('/');

        let (src_web_sync, tgt_web_sync) =
            if cfg.mode == CloneMode::Destructive && base_sub_clean.is_empty() {
                let (pop_src, pop_tgt, src_ws, tgt_ws) = tokio::join!(
                    self.spo.populate_libraries_shortcut_status(src_url, src_libs),
                    self.spo.populate_libraries_shortcut_status(tgt_url, tgt_libs),
                    self.spo.get_web_offline_sync(src_url),
                    self.spo.get_web_offline_sync(tgt_url)
                );
                src_libs = pop_src;
                tgt_libs = pop_tgt;
                (src_ws.ok(), tgt_ws.ok())
            } else {
                (None, None)
            };

        emit(ClonePlanProgressEvent::PhaseCompleted {
            key: "metadata",
            detail_es: format!(
                "Origen: {} grupo(s), {} biblioteca(s) | Destino: {} grupo(s), {} biblioteca(s)",
                src_groups.len(),
                src_libs.len(),
                tgt_groups.len(),
                tgt_libs.len()
            ),
            detail_en: format!(
                "Source: {} group(s), {} library(ies) | Target: {} group(s), {} library(ies)",
                src_groups.len(),
                src_libs.len(),
                tgt_groups.len(),
                tgt_libs.len()
            ),
            ops_total: queue.len(),
            destructive_total: queue.destructive_ops_count(),
            duration_ms: t_meta.elapsed().as_millis() as u64,
        });

        // Step 0 (Destructive Mode only): Clean target groups/members and target libraries/folders/files
        if cfg.mode == CloneMode::Destructive {
            let t_dest = Instant::now();
            emit(ClonePlanProgressEvent::PhaseStarted {
                key: "destructive_cleanup",
                detail_es: "Evaluando elementos a eliminar en el sitio destino...".to_string(),
                detail_en: "Evaluating target items to delete...".to_string(),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
            });
            if cfg.include_groups {
                emit(ClonePlanProgressEvent::PhaseDetail {
                    key: "destructive_cleanup",
                    detail_es: "Inspeccionando grupos y miembros actuales en destino...".to_string(),
                    detail_en: "Inspecting existing groups and members on target...".to_string(),
                    ops_total: queue.len(),
                    destructive_total: queue.destructive_ops_count(),
                });
                let mut tgt_members_by_group: HashMap<i64, Vec<SpoUser>> = HashMap::new();
                for tgt_g in tgt_groups.iter().filter(|g| g.kind != GroupKind::Custom) {
                    let members = self
                        .spo
                        .get_group_members(tgt_url, tgt_g.id)
                        .await
                        .unwrap_or_default();
                    tgt_members_by_group.insert(tgt_g.id, members);
                }
                let actor_ident = resolve_actor_identifier(
                    tgt_current_user.as_ref(),
                    cfg.current_actor_upn.as_deref(),
                );
                deleted_tgt_group_titles = stage_destructive_group_cleanup(
                    tgt_url,
                    &tgt_groups,
                    &tgt_members_by_group,
                    tgt_m365_group_id.as_deref(),
                    actor_ident.as_deref(),
                    &mut queue,
                );
            }

            if cfg.include_files {
                emit(ClonePlanProgressEvent::PhaseDetail {
                    key: "destructive_cleanup",
                    detail_es: "Inspeccionando bibliotecas, carpetas y archivos en destino...".to_string(),
                    detail_en: "Inspecting existing libraries, folders and files on target...".to_string(),
                    ops_total: queue.len(),
                    destructive_total: queue.destructive_ops_count(),
                });
                if base_sub_clean.is_empty() {
                    for tgt_lib in &tgt_libs {
                        if !tgt_lib.is_default_documents {
                            deleted_tgt_lib_ids.insert(tgt_lib.id.to_lowercase());
                            queue.push(StagingOp::DeleteLibrary {
                                site_url: tgt_url.to_string(),
                                library_id: tgt_lib.id.clone(),
                                library_title: tgt_lib.title.clone(),
                            });
                        } else {
                            let root_items = self
                                .spo
                                .list_library_root_items(tgt_url, &tgt_lib.server_relative_url)
                                .await
                                .unwrap_or_default();
                            for item in root_items {
                                if item.is_folder {
                                    queue.push(StagingOp::DeleteFolder {
                                        site_url: tgt_url.to_string(),
                                        folder_server_relative_url: item.server_relative_url,
                                    });
                                } else {
                                    queue.push(StagingOp::DeleteFile {
                                        site_url: tgt_url.to_string(),
                                        file_server_relative_url: item.server_relative_url,
                                    });
                                }
                            }
                        }
                    }
                } else {
                    for tgt_lib in &tgt_libs {
                        let sub_url = format!(
                            "{}/{}",
                            tgt_lib.server_relative_url.trim_end_matches('/'),
                            base_sub_clean
                        );
                        if self.spo.folder_exists(tgt_url, &sub_url).await.unwrap_or(false) {
                            queue.push(StagingOp::DeleteFolder {
                                site_url: tgt_url.to_string(),
                                folder_server_relative_url: sub_url,
                            });
                        }
                    }
                }
            }
            emit(ClonePlanProgressEvent::PhaseCompleted {
                key: "destructive_cleanup",
                detail_es: format!(
                    "Limpieza destructiva planificada ({} operación(es) destructiva(s))",
                    queue.destructive_ops_count()
                ),
                detail_en: format!(
                    "Destructive cleanup planned ({} destructive op(s))",
                    queue.destructive_ops_count()
                ),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
                duration_ms: t_dest.elapsed().as_millis() as u64,
            });
        }

        let tgt_owner_grp = tgt_groups
            .iter()
            .find(|g| g.kind == GroupKind::AssociatedOwner);
        let tgt_member_grp = tgt_groups
            .iter()
            .find(|g| g.kind == GroupKind::AssociatedMember);
        let tgt_visitor_grp = tgt_groups
            .iter()
            .find(|g| g.kind == GroupKind::AssociatedVisitor);

        let tgt_group_by_title: HashMap<String, SpoGroup> = tgt_groups
            .iter()
            .map(|g| (g.title.to_lowercase(), g.clone()))
            .collect();

        // Step 0.5: Clone missing custom/template Permission Levels (RoleDefinitions) BEFORE assigning roles
        if cfg.include_groups || cfg.include_unique_permissions {
            let t_roles = Instant::now();
            emit(ClonePlanProgressEvent::PhaseStarted {
                key: "roles",
                detail_es: "Comparando definiciones de roles en origen y destino...".to_string(),
                detail_en: "Comparing role definitions between source and target...".to_string(),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
            });
            let (src_role_defs, tgt_role_defs) = tokio::try_join!(
                self.spo.get_role_definitions(src_url),
                self.spo.get_role_definitions(tgt_url)
            )?;
            let missing_roles = find_missing_role_definitions(&src_role_defs, &tgt_role_defs);
            let divergent_roles =
                find_divergent_custom_role_definitions(&src_role_defs, &tgt_role_defs);
            let missing_count = missing_roles.len();
            let divergent_count = divergent_roles.len();
            for rd in missing_roles {
                queue.push(StagingOp::CreateRoleDefinition {
                    site_url: tgt_url.to_string(),
                    role_name: rd.name.clone(),
                    description: rd.description.clone(),
                    order: rd.order,
                    base_permissions_high: rd.base_permissions_high,
                    base_permissions_low: rd.base_permissions_low,
                });
            }
            for (rd, tgt_id) in divergent_roles {
                queue.push(StagingOp::UpdateRoleDefinition {
                    site_url: tgt_url.to_string(),
                    role_def_id: Some(tgt_id),
                    role_name: rd.name.clone(),
                    new_name: None,
                    description: rd.description.clone(),
                    order: rd.order,
                    base_permissions_high: rd.base_permissions_high,
                    base_permissions_low: rd.base_permissions_low,
                });
            }
            emit(ClonePlanProgressEvent::PhaseCompleted {
                key: "roles",
                detail_es: format!(
                    "Roles analizados: {} por crear, {} por actualizar",
                    missing_count, divergent_count
                ),
                detail_en: format!(
                    "Roles analyzed: {} to create, {} to update",
                    missing_count, divergent_count
                ),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
                duration_ms: t_roles.elapsed().as_millis() as u64,
            });
        }

        // Always build the source -> target group name translation map (even if `include_groups == false`)
        // so Step 3 folder permissions referencing standard groups map cleanly to target standard groups.
        let src_stems = extract_standard_group_stems(src_site_title.as_deref(), &src_groups);
        let group_name_map = build_group_name_map(&src_groups, src_site_title.as_deref(), &tgt_groups);

        // Step 1: Clone Groups, Members, and Site-Level Role Assignments
        if cfg.include_groups {
            let t_groups = Instant::now();
            let ops_before_groups = queue.len();
            emit(ClonePlanProgressEvent::PhaseStarted {
                key: "groups",
                detail_es: format!("Analizando {} grupo(s) del sitio origen...", src_groups.len()),
                detail_en: format!("Analyzing {} source site group(s)...", src_groups.len()),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
            });
            struct StandardSlot<'a> {
                kind: GroupKind,
                tgt_grp: Option<&'a SpoGroup>,
                has_src: bool,
                src_roles: Vec<String>,
            }
            let mut slots = [
                StandardSlot {
                    kind: GroupKind::AssociatedOwner,
                    tgt_grp: tgt_owner_grp,
                    has_src: false,
                    src_roles: Vec::new(),
                },
                StandardSlot {
                    kind: GroupKind::AssociatedMember,
                    tgt_grp: tgt_member_grp,
                    has_src: false,
                    src_roles: Vec::new(),
                },
                StandardSlot {
                    kind: GroupKind::AssociatedVisitor,
                    tgt_grp: tgt_visitor_grp,
                    has_src: false,
                    src_roles: Vec::new(),
                },
            ];

            for src_grp in &src_groups {
                let kind = effective_standard_group_kind(src_grp, &src_stems);
                if let Some(slot) = kind.as_ref().and_then(|k| slots.iter_mut().find(|s| s.kind == *k)) {
                    slot.has_src = true;
                    for role in &src_grp.permission_levels {
                        if !slot.src_roles.iter().any(|r| role_names_equivalent(r, role)) {
                            slot.src_roles.push(role.clone());
                        }
                    }
                    if let Some(tgt_g) = slot.tgt_grp {
                        self.stage_group_members_sync(
                            src_url,
                            tgt_url,
                            src_grp.id,
                            &slot.kind,
                            tgt_g.id,
                            &tgt_g.title,
                            src_m365_group_id.as_deref(),
                            &mut queue,
                        )
                        .await?;
                    }
                } else {
                    let existing_tgt = tgt_group_by_title
                        .get(&src_grp.title.to_lowercase())
                        .filter(|_| !deleted_tgt_group_titles.contains(&src_grp.title.to_lowercase()));
                    if existing_tgt.is_none() {
                        queue.push(StagingOp::CreateGroup {
                            site_url: tgt_url.to_string(),
                            group_title: src_grp.title.clone(),
                            description: src_grp.description.clone(),
                        });
                    }
                    for role in &src_grp.permission_levels {
                        queue.push(StagingOp::AssignSiteRole {
                            site_url: tgt_url.to_string(),
                            group_title: src_grp.title.clone(),
                            role_name: role.clone(),
                        });
                    }
                    self.stage_group_members_sync(
                        src_url,
                        tgt_url,
                        src_grp.id,
                        &src_grp.kind,
                        existing_tgt.map(|g| g.id).unwrap_or(0),
                        &src_grp.title,
                        src_m365_group_id.as_deref(),
                        &mut queue,
                    )
                    .await?;
                }
            }

            for slot in &slots {
                if slot.has_src {
                    if let Some(tgt_g) = slot.tgt_grp {
                        stage_standard_group_site_roles(
                            tgt_url,
                            &slot.src_roles,
                            tgt_g,
                            &cfg.mode,
                            &mut queue,
                        );
                    }
                }
            }

            emit(ClonePlanProgressEvent::PhaseDetail {
                key: "groups",
                detail_es: "Comparando Administradores de Colección de Sitios (SCA)...".to_string(),
                detail_en: "Comparing Site Collection Administrators (SCAs)...".to_string(),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
            });
            let (src_admins_res, tgt_admins_res) = tokio::join!(
                self.spo.get_site_collection_admins(src_url),
                self.spo.get_site_collection_admins(tgt_url)
            );
            let src_admins = src_admins_res.unwrap_or_default();
            let tgt_admins = tgt_admins_res.unwrap_or_default();
            let actor_ident = resolve_actor_identifier(
                tgt_current_user.as_ref(),
                cfg.current_actor_upn.as_deref(),
            );
            stage_site_collection_admins_sync(
                tgt_url,
                &cfg.mode,
                &src_admins,
                &tgt_admins,
                src_m365_group_id.as_deref(),
                tgt_m365_group_id.as_deref(),
                actor_ident.as_deref(),
                &mut queue,
            );
            emit(ClonePlanProgressEvent::PhaseCompleted {
                key: "groups",
                detail_es: format!(
                    "Grupos y SCAs analizados (+{} operación(es))",
                    queue.len().saturating_sub(ops_before_groups)
                ),
                detail_en: format!(
                    "Groups & SCAs analyzed (+{} op(s))",
                    queue.len().saturating_sub(ops_before_groups)
                ),
                ops_total: queue.len(),
                destructive_total: queue.destructive_ops_count(),
                duration_ms: t_groups.elapsed().as_millis() as u64,
            });
        }

        if cfg.mode == CloneMode::Destructive && base_sub_clean.is_empty() {
            if let (Some((_, src_exclude)), Some((tgt_title, tgt_exclude))) =
                (src_web_sync, tgt_web_sync)
            {
                let tgt_title_display = if tgt_title.trim().is_empty() {
                    tgt_url
                } else {
                    tgt_title.trim()
                };
                stage_destructive_site_offline_sync(
                    tgt_url,
                    tgt_title_display,
                    src_exclude,
                    tgt_exclude,
                    &mut queue,
                );
            }
        }

        // Step 2: Document Libraries & Server-Side Copy of Folders and Files
        let t_libs = Instant::now();
        let ops_before_libs = queue.len();
        let matching_libs: Vec<&SpoLibrary> = src_libs
            .iter()
            .filter(|src_lib| match cfg.libraries_filter {
                Some(ref filter) if !filter.is_empty() => filter.iter().any(|f| {
                    f.eq_ignore_ascii_case("all") || f.eq_ignore_ascii_case(&src_lib.title)
                }),
                _ => true,
            })
            .collect();
        let total_libs = matching_libs.len();
        emit(ClonePlanProgressEvent::PhaseStarted {
            key: "libraries",
            detail_es: format!(
                "Analizando {} biblioteca(s) de documentos...",
                total_libs
            ),
            detail_en: format!(
                "Analyzing {} document library(ies)...",
                total_libs
            ),
            ops_total: queue.len(),
            destructive_total: queue.destructive_ops_count(),
        });

        let tgt_default_lib = tgt_libs
            .iter()
            .find(|l| l.is_default_documents && !deleted_tgt_lib_ids.contains(&l.id.to_lowercase()));

        for (lib_idx, src_lib) in matching_libs.into_iter().enumerate() {
            let lib_num = lib_idx + 1;

            // Map default Documents library across languages (e.g. "Documentos" <-> "Documents")
            let mapped_tgt_lib = if src_lib.is_default_documents {
                tgt_default_lib.or_else(|| {
                    tgt_libs.iter().find(|l| {
                        !deleted_tgt_lib_ids.contains(&l.id.to_lowercase())
                            && l.title.eq_ignore_ascii_case(&src_lib.title)
                    })
                })
            } else {
                tgt_libs.iter().find(|l| {
                    !deleted_tgt_lib_ids.contains(&l.id.to_lowercase())
                        && l.title.eq_ignore_ascii_case(&src_lib.title)
                })
            };

            let (tgt_lib_title, tgt_lib_root_url) = match mapped_tgt_lib {
                Some(tlib) => (tlib.title.clone(), tlib.server_relative_url.clone()),
                None => {
                    queue.push(StagingOp::CreateLibrary {
                        site_url: tgt_url.to_string(),
                        library_title: src_lib.title.clone(),
                        description: format!("Biblioteca clonada desde {}", src_url),
                    });
                    let tgt_site_path = url::Url::parse(tgt_url)
                        .map(|u| u.path().trim_end_matches('/').to_string())
                        .unwrap_or_default();
                    (
                        src_lib.title.clone(),
                        format!("{}/{}", tgt_site_path, src_lib.title),
                    )
                }
            };

            let base_sub = cfg.target_base_folder.trim_matches('/');
            if cfg.mode == CloneMode::Destructive && base_sub.is_empty() {
                stage_destructive_library_sync_and_shortcuts(
                    tgt_url,
                    src_lib,
                    mapped_tgt_lib,
                    &tgt_lib_title,
                    &mut queue,
                );
            }

            let effective_tgt_root = if base_sub.is_empty() {
                tgt_lib_root_url.trim_end_matches('/').to_string()
            } else {
                queue.push(StagingOp::CreateFolder {
                    site_url: tgt_url.to_string(),
                    library_title: tgt_lib_title.clone(),
                    relative_folder_path: base_sub.to_string(),
                });
                format!("{}/{}", tgt_lib_root_url.trim_end_matches('/'), base_sub)
            };

            if cfg.include_files {
                emit(ClonePlanProgressEvent::PhaseDetail {
                    key: "libraries",
                    detail_es: format!(
                        "[{}/{}] Biblioteca '{}' — listando elementos raíz...",
                        lib_num, total_libs, src_lib.title
                    ),
                    detail_en: format!(
                        "[{}/{}] Library '{}' — listing root items...",
                        lib_num, total_libs, src_lib.title
                    ),
                    ops_total: queue.len(),
                    destructive_total: queue.destructive_ops_count(),
                });
                let root_items = self
                    .spo
                    .list_library_root_items(src_url, &src_lib.server_relative_url)
                    .await
                    .unwrap_or_default();

                for item in root_items {
                    queue.push(StagingOp::ServerSideCopy {
                        source_site_url: src_url.to_string(),
                        target_site_url: tgt_url.to_string(),
                        source_server_relative_url: item.server_relative_url,
                        target_folder_server_relative_url: effective_tgt_root.clone(),
                        is_folder: item.is_folder,
                        overwrite: cfg.overwrite,
                    });
                }
            }

            let mut need_lib_actor_fc_cleanup = false;
            if cfg.mode == CloneMode::Destructive
                && cfg.include_unique_permissions
                && base_sub.is_empty()
            {
                let src_has_unique = self
                    .spo
                    .library_has_unique_roles(src_url, &src_lib.id)
                    .await
                    .unwrap_or(false);
                if src_has_unique {
                    let src_lib_assignments = self
                        .spo
                        .get_library_role_assignments(src_url, &src_lib.id)
                        .await
                        .unwrap_or_default();
                    need_lib_actor_fc_cleanup = stage_unique_library_permissions(
                        tgt_url,
                        &tgt_lib_title,
                        &src_lib_assignments,
                        &group_name_map,
                        src_m365_group_id.as_deref(),
                        tgt_owner_grp,
                        tgt_member_grp,
                        tgt_current_user.as_ref(),
                        cfg.current_actor_upn.as_deref(),
                        &mut queue,
                    );
                } else if let Some(tlib) = mapped_tgt_lib {
                    if self
                        .spo
                        .library_has_unique_roles(tgt_url, &tlib.id)
                        .await
                        .unwrap_or(false)
                    {
                        queue.push(StagingOp::ResetLibraryInheritance {
                            site_url: tgt_url.to_string(),
                            library_title: tgt_lib_title.clone(),
                        });
                    }
                }
            }

            // Step 3: Replicate Unique Folder Permissions (Broken Inheritance) top-down by depth
            if cfg.include_unique_permissions {
                emit(ClonePlanProgressEvent::PhaseDetail {
                    key: "libraries",
                    detail_es: format!(
                        "[{}/{}] Biblioteca '{}' — escaneando permisos únicos...",
                        lib_num, total_libs, src_lib.title
                    ),
                    detail_en: format!(
                        "[{}/{}] Library '{}' — scanning unique permissions...",
                        lib_num, total_libs, src_lib.title
                    ),
                    ops_total: queue.len(),
                    destructive_total: queue.destructive_ops_count(),
                });
                let unique_folders = self
                    .spo
                    .get_folders_with_unique_permissions(
                        src_url,
                        &src_lib.title,
                        &src_lib.server_relative_url,
                    )
                    .await
                    .unwrap_or_default();

                stage_unique_folder_permissions(
                    tgt_url,
                    &tgt_lib_title,
                    base_sub,
                    &unique_folders,
                    &group_name_map,
                    src_m365_group_id.as_deref(),
                    tgt_owner_grp,
                    tgt_member_grp,
                    tgt_current_user.as_ref(),
                    cfg.current_actor_upn.as_deref(),
                    &mut queue,
                );
            }

            if need_lib_actor_fc_cleanup {
                stage_library_actor_fc_cleanup(
                    tgt_url,
                    &tgt_lib_title,
                    tgt_current_user.as_ref(),
                    cfg.current_actor_upn.as_deref(),
                    &mut queue,
                );
            }
        }

        emit(ClonePlanProgressEvent::PhaseCompleted {
            key: "libraries",
            detail_es: format!(
                "{} biblioteca(s) analizadas (+{} operación(es))",
                total_libs,
                queue.len().saturating_sub(ops_before_libs)
            ),
            detail_en: format!(
                "{} library(ies) analyzed (+{} op(s))",
                total_libs,
                queue.len().saturating_sub(ops_before_libs)
            ),
            ops_total: queue.len(),
            destructive_total: queue.destructive_ops_count(),
            duration_ms: t_libs.elapsed().as_millis() as u64,
        });

        if cfg.include_homepage {
            queue.push(StagingOp::CopyHomePage {
                source_site_url: src_url.to_string(),
                target_site_url: tgt_url.to_string(),
                overwrite: cfg.overwrite,
            });
        }

        Ok(queue)
    }

    #[allow(clippy::too_many_arguments)]
    async fn stage_group_members_sync(
        &self,
        src_url: &str,
        tgt_url: &str,
        src_group_id: i64,
        src_group_kind: &GroupKind,
        tgt_group_id: i64,
        tgt_group_title: &str,
        src_m365_group_id: Option<&str>,
        queue: &mut StagingQueue,
    ) -> Result<()> {
        let members = self
            .spo
            .get_group_members(src_url, src_group_id)
            .await
            .unwrap_or_default();
        for user in members {
            if is_default_site_principal(&user, src_group_kind, src_m365_group_id, None) {
                continue;
            }
            let ident = member_principal_identifier(&user);
            if ident.is_empty() {
                continue;
            }
            queue.push(StagingOp::AddUserToGroup {
                site_url: tgt_url.to_string(),
                group_id: tgt_group_id,
                group_title: tgt_group_title.to_string(),
                user_identifier: ident,
                user_display_name: user.title,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role_def(id: i64, name: &str, role_type_kind: i32, hidden: bool) -> SpoRoleDefinition {
        SpoRoleDefinition {
            id,
            name: name.to_string(),
            description: format!("Desc {}", name),
            role_type_kind,
            hidden,
            order: id as i32,
            base_permissions_high: 176,
            base_permissions_low: 138612801,
        }
    }

    #[test]
    fn test_find_missing_role_definitions_queues_custom_and_restricted_view() {
        let src = vec![
            role_def(1, "Control total", 5, false),
            role_def(2, "Editar", 4, false),
            role_def(3, "Colaborar", 3, false),
            role_def(4, "Leer", 2, false),
            role_def(5, "Acceso limitado", 1, false),
            role_def(6, "HiddenSys", 0, true),
            role_def(7, "Vista restringida", 0, false),
            role_def(8, "Lectura Sin Descarga", 0, false),
            role_def(9, "YaExisteCustom", 0, false),
        ];
        // Target site in English with one matching custom role in different casing
        let tgt = vec![
            role_def(101, "Full Control", 5, false),
            role_def(102, "Edit", 4, false),
            role_def(103, "Contribute", 3, false),
            role_def(104, "Read", 2, false),
            role_def(105, "Limited Access", 1, false),
            role_def(106, "yaexistecustom", 0, false),
        ];

        let missing = find_missing_role_definitions(&src, &tgt);
        let missing_names: Vec<&str> = missing.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            missing_names,
            vec!["Vista restringida", "Lectura Sin Descarga"]
        );

        let mut tgt_div = tgt.clone();
        tgt_div[5].base_permissions_low = 999;
        let divergent = find_divergent_custom_role_definitions(&src, &tgt_div);
        assert_eq!(divergent.len(), 1);
        assert_eq!(divergent[0].0.name, "YaExisteCustom");
        assert_eq!(divergent[0].1, 106);
    }

    fn make_group(id: i64, title: &str, kind: GroupKind) -> SpoGroup {
        SpoGroup {
            id,
            title: title.to_string(),
            description: String::new(),
            owner_title: "Owner".to_string(),
            kind,
            permission_levels: Vec::new(),
        }
    }

    fn make_principal(
        id: i64,
        title: &str,
        email: &str,
        login_name: &str,
        principal_type: i32,
    ) -> SpoUser {
        SpoUser {
            id,
            title: title.to_string(),
            email: email.to_string(),
            login_name: login_name.to_string(),
            upn: if email.is_empty() {
                None
            } else {
                Some(email.to_string())
            },
            is_site_admin: false,
            principal_type,
        }
    }

    #[test]
    fn test_destructive_group_cleanup_deletes_all_custom_and_empties_default_groups_safely() {
        let tgt_url = "https://contoso.sharepoint.com/sites/TESTSPO";
        let tgt_m365_id = Some("11111111-1111-1111-1111-111111111111");
        let actor = Some("admin@contoso.com");

        let tgt_groups = vec![
            make_group(3, "Propietarios de TESTSPO", GroupKind::AssociatedOwner),
            make_group(5, "Integrantes de TESTSPO", GroupKind::AssociatedMember),
            make_group(4, "Visitantes de TESTSPO", GroupKind::AssociatedVisitor),
            make_group(10, "OldGroup", GroupKind::Custom),
            make_group(11, "01-RO", GroupKind::Custom),
        ];

        let mut members_by_group = HashMap::new();
        members_by_group.insert(
            3,
            vec![
                make_principal(
                    100,
                    "Propietarios de TESTSPO M365",
                    "",
                    "c:0o.c|federateddirectoryclaimprovider|11111111-1111-1111-1111-111111111111_o",
                    4,
                ),
                make_principal(
                    101,
                    "Admin",
                    "admin@contoso.com",
                    "i:0#.f|membership|admin@contoso.com",
                    1,
                ),
                make_principal(
                    102,
                    "SharePoint App",
                    "",
                    "i:0i.t|00000003-0000-0ff1-ce00-000000000000|app@sharepoint",
                    1,
                ),
                make_principal(
                    103,
                    "Extra Owner",
                    "extra.owner@contoso.com",
                    "i:0#.f|membership|extra.owner@contoso.com",
                    1,
                ),
            ],
        );
        members_by_group.insert(
            5,
            vec![
                make_principal(
                    200,
                    "Miembros TESTSPO M365",
                    "",
                    "c:0o.c|federateddirectoryclaimprovider|11111111-1111-1111-1111-111111111111",
                    4,
                ),
                make_principal(
                    201,
                    "External M365 Group",
                    "",
                    "c:0o.c|federateddirectoryclaimprovider|22222222-2222-2222-2222-222222222222",
                    4,
                ),
                make_principal(
                    202,
                    "Admin in Member",
                    "admin@contoso.com",
                    "i:0#.f|membership|admin@contoso.com",
                    1,
                ),
                make_principal(
                    203,
                    "Regular User",
                    "user@contoso.com",
                    "i:0#.f|membership|user@contoso.com",
                    1,
                ),
            ],
        );
        members_by_group.insert(
            4,
            vec![
                make_principal(
                    300,
                    "Security Group",
                    "",
                    "c:0t.c|tenant|33333333-3333-3333-3333-333333333333",
                    4,
                ),
                make_principal(
                    301,
                    "Guest",
                    "guest@contoso.com",
                    "i:0#.f|membership|guest@contoso.com",
                    1,
                ),
            ],
        );

        let mut queue = StagingQueue::new();
        let deleted = stage_destructive_group_cleanup(
            tgt_url,
            &tgt_groups,
            &members_by_group,
            tgt_m365_id,
            actor,
            &mut queue,
        );

        assert!(deleted.contains("oldgroup"));
        assert!(deleted.contains("01-ro"));
        assert_eq!(deleted.len(), 2);

        let deleted_groups: Vec<&str> = queue
            .ops
            .iter()
            .filter_map(|op| match op {
                StagingOp::DeleteGroup { group_title, .. } => Some(group_title.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(deleted_groups, vec!["OldGroup", "01-RO"]);

        let removed_members: Vec<(i64, &str)> = queue
            .ops
            .iter()
            .filter_map(|op| match op {
                StagingOp::RemoveUserFromGroup {
                    group_id,
                    user_identifier,
                    ..
                } => Some((*group_id, user_identifier.as_str())),
                _ => None,
            })
            .collect();

        assert_eq!(
            removed_members,
            vec![
                (3, "extra.owner@contoso.com"),
                (
                    5,
                    "c:0o.c|federateddirectoryclaimprovider|22222222-2222-2222-2222-222222222222"
                ),
                (5, "admin@contoso.com"),
                (5, "user@contoso.com"),
                (4, "c:0t.c|tenant|33333333-3333-3333-3333-333333333333"),
                (4, "guest@contoso.com"),
            ]
        );
    }

    #[test]
    fn test_is_default_site_principal_filters_source_m365_principals() {
        let src_m365_id = Some("{aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa}");
        let owner_m365 = make_principal(
            1,
            "Source Owners M365",
            "",
            "c:0o.c|federateddirectoryclaimprovider|aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa_o",
            4,
        );
        let member_m365 = make_principal(
            2,
            "Source Members M365",
            "",
            "c:0o.c|federateddirectoryclaimprovider|aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
            4,
        );
        let other_m365 = make_principal(
            3,
            "Other M365",
            "",
            "c:0o.c|federateddirectoryclaimprovider|bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
            4,
        );
        let normal_user = make_principal(
            4,
            "Ana",
            "ana@contoso.com",
            "i:0#.f|membership|ana@contoso.com",
            1,
        );

        assert!(is_default_site_principal(
            &owner_m365,
            &GroupKind::AssociatedOwner,
            src_m365_id,
            None,
        ));
        assert!(is_default_site_principal(
            &member_m365,
            &GroupKind::AssociatedMember,
            src_m365_id,
            None,
        ));
        assert!(!is_default_site_principal(
            &other_m365,
            &GroupKind::AssociatedMember,
            src_m365_id,
            None,
        ));
        assert!(!is_default_site_principal(
            &normal_user,
            &GroupKind::AssociatedMember,
            src_m365_id,
            None,
        ));
    }

    #[test]
    fn test_build_group_name_map_translates_associated_and_bilingual_standard_groups() {
        let src_groups = vec![
            make_group(
                1,
                "Propietarios de Plantillas SPO de Obras Construccion",
                GroupKind::AssociatedOwner,
            ),
            make_group(
                2,
                "Integrantes de Plantillas SPO de Obras Construccion",
                GroupKind::AssociatedMember,
            ),
            make_group(
                3,
                "Visitantes de Plantillas SPO de Obras Construccion",
                GroupKind::AssociatedVisitor,
            ),
            make_group(
                4,
                "Plantillas SPO de Obras Construccion Owners",
                GroupKind::Custom,
            ),
            make_group(
                5,
                "Plantillas SPO de Obras Construccion Members",
                GroupKind::Custom,
            ),
            make_group(
                6,
                "Plantillas SPO de Obras Construccion Visitors",
                GroupKind::Custom,
            ),
            make_group(7, "01-RO", GroupKind::Custom),
            make_group(8, "01-RW", GroupKind::Custom),
        ];

        let tgt_groups = vec![
            make_group(11, "Propietarios TEST SPO", GroupKind::AssociatedOwner),
            make_group(12, "Integrantes de la TEST SPO", GroupKind::AssociatedMember),
            make_group(13, "Visitantes TEST SPO", GroupKind::AssociatedVisitor),
        ];

        let map = build_group_name_map(
            &src_groups,
            Some("Plantillas SPO de Obras Construccion"),
            &tgt_groups,
        );

        assert_eq!(
            map.get("propietarios de plantillas spo de obras construccion").map(String::as_str),
            Some("Propietarios TEST SPO")
        );
        assert_eq!(
            map.get("integrantes de plantillas spo de obras construccion").map(String::as_str),
            Some("Integrantes de la TEST SPO")
        );
        assert_eq!(
            map.get("visitantes de plantillas spo de obras construccion").map(String::as_str),
            Some("Visitantes TEST SPO")
        );
        assert_eq!(
            map.get("plantillas spo de obras construccion owners").map(String::as_str),
            Some("Propietarios TEST SPO")
        );
        assert_eq!(
            map.get("plantillas spo de obras construccion members").map(String::as_str),
            Some("Integrantes de la TEST SPO")
        );
        assert_eq!(
            map.get("plantillas spo de obras construccion visitors").map(String::as_str),
            Some("Visitantes TEST SPO")
        );
        assert_eq!(map.get("01-ro").map(String::as_str), Some("01-RO"));
        assert_eq!(map.get("01-rw").map(String::as_str), Some("01-RW"));
    }

    #[test]
    fn test_stage_standard_group_site_roles_additive_and_destructive() {
        let tgt_url = "https://contoso.sharepoint.com/sites/TESTSPO";
        let mut tgt_members = make_group(5, "Integrantes de la TEST SPO", GroupKind::AssociatedMember);
        tgt_members.permission_levels = vec!["Editar".to_string(), "Read".to_string()];

        let src_roles = vec![
            "Editar sin borrado de N1".to_string(),
            "Leer".to_string(),
        ];

        let mut q_add = StagingQueue::new();
        stage_standard_group_site_roles(
            tgt_url,
            &src_roles,
            &tgt_members,
            &CloneMode::Additive,
            &mut q_add,
        );
        assert_eq!(q_add.ops.len(), 1);
        assert!(matches!(
            &q_add.ops[0],
            StagingOp::AssignSiteRole { group_title, role_name, .. }
                if group_title == "Integrantes de la TEST SPO" && role_name == "Editar sin borrado de N1"
        ));

        let mut q_dest = StagingQueue::new();
        stage_standard_group_site_roles(
            tgt_url,
            &src_roles,
            &tgt_members,
            &CloneMode::Destructive,
            &mut q_dest,
        );
        assert_eq!(q_dest.ops.len(), 2);
        assert!(matches!(
            &q_dest.ops[0],
            StagingOp::AssignSiteRole { role_name, .. } if role_name == "Editar sin borrado de N1"
        ));
        assert!(matches!(
            &q_dest.ops[1],
            StagingOp::RemoveSiteRole { role_name, .. } if role_name == "Editar"
        ));

        // AssociatedOwner must NEVER lose Control total / Full Control even if missing from src_roles
        let mut tgt_owners = make_group(3, "Propietarios TEST SPO", GroupKind::AssociatedOwner);
        tgt_owners.permission_levels = vec!["Control total".to_string(), "Editar".to_string()];
        let mut q_owner = StagingQueue::new();
        stage_standard_group_site_roles(
            tgt_url,
            &["Leer".to_string()],
            &tgt_owners,
            &CloneMode::Destructive,
            &mut q_owner,
        );
        assert!(!q_owner.ops.iter().any(|op| matches!(
            op,
            StagingOp::RemoveSiteRole { role_name, .. } if role_name == "Control total"
        )));
    }

    #[test]
    fn test_find_missing_role_definitions_handles_hidden_restricted_view() {
        let src = vec![
            role_def(7, "Vista restringida", 8, true),
            role_def(8, "HiddenSys", 0, true),
            role_def(5, "Acceso limitado", 1, true),
        ];
        // When target has no Restricted View / Vista restringida, Vista restringida IS queued
        let missing_empty = find_missing_role_definitions(&src, &[]);
        assert_eq!(
            missing_empty.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            vec!["Vista restringida"]
        );

        // When target already has English Restricted View (even with kind 8 or 0), do NOT duplicate
        let tgt_en_kind8 = vec![role_def(107, "Restricted View", 8, true)];
        assert!(find_missing_role_definitions(&src, &tgt_en_kind8).is_empty());

        let tgt_en_kind0 = vec![role_def(107, "Restricted View", 0, true)];
        assert!(find_missing_role_definitions(&src, &tgt_en_kind0).is_empty());
    }

    fn make_spo_folder(rel_path: &str, role_assignments: Vec<FolderPermissionEntry>) -> SpoFolder {
        let name = rel_path.rsplit('/').next().unwrap_or(rel_path).to_string();
        SpoFolder {
            name,
            server_relative_url: format!("/sites/SRC/Shared Documents/{}", rel_path),
            relative_path: rel_path.to_string(),
            item_id: None,
            item_count: 0,
            has_unique_role_assignments: true,
            role_assignments,
        }
    }

    fn make_folder_ra(
        title: &str,
        login_name: &str,
        principal_type: &str,
        roles: &[&str],
    ) -> FolderPermissionEntry {
        FolderPermissionEntry {
            principal_id: 1,
            principal_title: title.to_string(),
            principal_login_name: login_name.to_string(),
            principal_type: principal_type.to_string(),
            roles: roles.iter().map(|r| r.to_string()).collect(),
        }
    }

    #[test]
    fn test_stage_unique_folder_permissions_removes_actor_full_control_bottom_up() {
        let tgt_url = "https://contoso.sharepoint.com/sites/TGT";
        let actor = make_principal(
            42,
            "Admin",
            "admin@contoso.com",
            "i:0#.f|membership|admin@contoso.com",
            1,
        );
        let folders = vec![
            make_spo_folder(
                "01_Dir",
                vec![make_folder_ra("01-RO", "01-RO", "SharePointGroup", &["Leer"])],
            ),
            make_spo_folder(
                "01_Dir/Sub",
                vec![make_folder_ra("01-RW", "01-RW", "SharePointGroup", &["Editar"])],
            ),
        ];

        let mut queue = StagingQueue::new();
        stage_unique_folder_permissions(
            tgt_url,
            "Documentos",
            "Base",
            &folders,
            &HashMap::new(),
            None,
            None,
            None,
            Some(&actor),
            Some("admin@contoso.com"),
            &mut queue,
        );

        // Expect: Break(01_Dir), Assign(01_Dir), Break(01_Dir/Sub), Assign(01_Dir/Sub),
        // then RemoveFolderRole bottom-up: Base/01_Dir/Sub first, Base/01_Dir second.
        assert_eq!(queue.ops.len(), 6);
        assert!(matches!(
            &queue.ops[4],
            StagingOp::RemoveFolderRole {
                relative_folder_path,
                principal_name,
                principal_type,
                role_name,
                ..
            } if relative_folder_path == "Base/01_Dir/Sub"
                && principal_name == "admin@contoso.com"
                && principal_type == "User"
                && role_name == "Full Control"
        ));
        assert!(matches!(
            &queue.ops[5],
            StagingOp::RemoveFolderRole {
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } if relative_folder_path == "Base/01_Dir"
                && principal_name == "admin@contoso.com"
                && role_name == "Full Control"
        ));
    }

    #[test]
    fn test_stage_unique_folder_permissions_keeps_read_and_removes_auto_full_control() {
        let tgt_url = "https://contoso.sharepoint.com/sites/TGT";
        let actor = make_principal(
            42,
            "Admin",
            "admin@contoso.com",
            "i:0#.f|membership|admin@contoso.com",
            1,
        );
        let folders = vec![make_spo_folder(
            "01_Dir",
            vec![make_folder_ra(
                "Admin",
                "i:0#.f|membership|admin@contoso.com",
                "User",
                &["Read"],
            )],
        )];

        let mut queue = StagingQueue::new();
        stage_unique_folder_permissions(
            tgt_url,
            "Documentos",
            "",
            &folders,
            &HashMap::new(),
            None,
            None,
            None,
            Some(&actor),
            Some("admin@contoso.com"),
            &mut queue,
        );

        assert_eq!(queue.ops.len(), 3);
        assert!(matches!(
            &queue.ops[1],
            StagingOp::AssignFolderRole {
                principal_name,
                role_name,
                ..
            } if principal_name == "admin@contoso.com" && role_name == "Read"
        ));
        assert!(matches!(
            &queue.ops[2],
            StagingOp::RemoveFolderRole {
                principal_name,
                role_name,
                ..
            } if principal_name == "admin@contoso.com" && role_name == "Full Control"
        ));
    }

    #[test]
    fn test_stage_unique_folder_permissions_preserves_explicit_source_full_control() {
        let tgt_url = "https://contoso.sharepoint.com/sites/TGT";
        let actor = make_principal(
            42,
            "Admin",
            "admin@contoso.com",
            "i:0#.f|membership|admin@contoso.com",
            1,
        );
        let folders = vec![
            make_spo_folder(
                "01_En",
                vec![make_folder_ra(
                    "Admin",
                    "i:0#.f|membership|admin@contoso.com",
                    "User",
                    &["Full Control"],
                )],
            ),
            make_spo_folder(
                "02_Es",
                vec![make_folder_ra(
                    "Admin",
                    "i:0#.f|membership|ADMIN@CONTOSO.COM",
                    "User",
                    &["Control total"],
                )],
            ),
        ];

        let mut queue = StagingQueue::new();
        stage_unique_folder_permissions(
            tgt_url,
            "Documentos",
            "",
            &folders,
            &HashMap::new(),
            None,
            None,
            None,
            Some(&actor),
            Some("admin@contoso.com"),
            &mut queue,
        );

        assert!(!queue
            .ops
            .iter()
            .any(|op| matches!(op, StagingOp::RemoveFolderRole { .. })));
    }

    #[test]
    fn test_stage_unique_folder_permissions_group_full_control_still_cleans_direct_actor() {
        let tgt_url = "https://contoso.sharepoint.com/sites/TGT";
        let actor = make_principal(
            42,
            "Admin",
            "admin@contoso.com",
            "i:0#.f|membership|admin@contoso.com",
            1,
        );
        let tgt_owner = make_group(3, "Propietarios TGT", GroupKind::AssociatedOwner);
        let mut group_map = HashMap::new();
        group_map.insert(
            "propietarios src".to_string(),
            "Propietarios TGT".to_string(),
        );

        let folders = vec![make_spo_folder(
            "01_Dir",
            vec![make_folder_ra(
                "Propietarios SRC",
                "Propietarios SRC",
                "SharePointGroup",
                &["Control total"],
            )],
        )];

        let mut queue = StagingQueue::new();
        stage_unique_folder_permissions(
            tgt_url,
            "Documentos",
            "",
            &folders,
            &group_map,
            None,
            Some(&tgt_owner),
            None,
            Some(&actor),
            Some("admin@contoso.com"),
            &mut queue,
        );

        assert!(queue.ops.iter().any(|op| matches!(
            op,
            StagingOp::AssignFolderRole {
                principal_name,
                role_name,
                ..
            } if principal_name == "Propietarios TGT" && role_name == "Control total"
        )));
        assert!(queue.ops.iter().any(|op| matches!(
            op,
            StagingOp::RemoveFolderRole {
                principal_name,
                role_name,
                ..
            } if principal_name == "admin@contoso.com" && role_name == "Full Control"
        )));
    }

    #[test]
    fn test_resolve_actor_identifier_and_matching_handles_case_and_guest_ext() {
        let normal = make_principal(
            1,
            "Admin",
            "Admin@Contoso.com",
            "i:0#.f|membership|admin@contoso.com",
            1,
        );
        assert_eq!(
            resolve_actor_identifier(Some(&normal), None).as_deref(),
            Some("Admin@Contoso.com")
        );

        let guest = make_principal(
            2,
            "Guest",
            "guest@partner.com",
            "i:0#.f|membership|guest_partner.com#ext#@contoso.onmicrosoft.com",
            1,
        );
        // For #EXT# guests where email != login_name suffix, login_name is preserved
        assert_eq!(
            resolve_actor_identifier(Some(&guest), None).as_deref(),
            Some("i:0#.f|membership|guest_partner.com#ext#@contoso.onmicrosoft.com")
        );

        let guest_ra = make_folder_ra(
            "Guest",
            "i:0#.f|membership|GUEST_PARTNER.COM#EXT#@contoso.onmicrosoft.com",
            "User",
            &["Full Control"],
        );
        assert!(folder_entry_matches_actor(&guest_ra, Some(&guest), None));
        assert!(source_folder_grants_actor_full_control(
            &[guest_ra],
            Some(&guest),
            None
        ));
    }

    #[test]
    fn test_canonical_site_url_prevents_self_clone_bypass() {
        assert_eq!(
            canonical_site_url("https://Contoso.SharePoint.com/sites/Obra%201/"),
            canonical_site_url("https://contoso.sharepoint.com/sites/Obra 1")
        );
        assert_ne!(
            canonical_site_url("https://contoso.sharepoint.com/sites/Obra1"),
            canonical_site_url("https://contoso.sharepoint.com/sites/Obra2")
        );
    }

    #[test]
    fn test_stage_unique_library_permissions_purges_first_and_cleans_actor_fc() {
        let tgt_owner = make_group(3, "Propietarios TGT", GroupKind::AssociatedOwner);
        let tgt_member = make_group(5, "Integrantes TGT", GroupKind::AssociatedMember);
        let actor = make_principal(
            10,
            "Admin",
            "admin@contoso.com",
            "i:0#.f|membership|admin@contoso.com",
            1,
        );
        let mut group_map = HashMap::new();
        group_map.insert("propietarios src".to_string(), "Propietarios TGT".to_string());

        let src_assignments = vec![
            make_folder_ra("Propietarios SRC", "Propietarios SRC", "SharePointGroup", &["Full Control"]),
            make_folder_ra("CustomGrp", "CustomGrp", "SharePointGroup", &["Edit"]),
            make_folder_ra(
                "Ana",
                "i:0#.f|membership|ana@contoso.com",
                "User",
                &["Read"],
            ),
        ];

        let mut q = StagingQueue::new();
        let needs_cleanup = stage_unique_library_permissions(
            "https://contoso.sharepoint.com/sites/Tgt",
            "Documentos",
            &src_assignments,
            &group_map,
            None,
            Some(&tgt_owner),
            Some(&tgt_member),
            Some(&actor),
            Some("admin@contoso.com"),
            &mut q,
        );
        assert!(needs_cleanup);
        stage_library_actor_fc_cleanup(
            "https://contoso.sharepoint.com/sites/Tgt",
            "Documentos",
            Some(&actor),
            Some("admin@contoso.com"),
            &mut q,
        );

        assert!(matches!(
            &q.ops[0],
            StagingOp::ResetLibraryInheritance { library_title, .. } if library_title == "Documentos"
        ));
        assert!(matches!(
            &q.ops[1],
            StagingOp::BreakLibraryInheritance { library_title, copy_parent_roles: false, clear_subscopes: true, .. } if library_title == "Documentos"
        ));
        assert!(matches!(
            &q.ops[2],
            StagingOp::AssignLibraryRole { principal_name, role_name, .. } if principal_name == "Propietarios TGT" && role_name == "Full Control"
        ));
        assert!(matches!(
            &q.ops[3],
            StagingOp::AssignLibraryRole { principal_name, role_name, .. } if principal_name == "CustomGrp" && role_name == "Edit"
        ));
        assert!(matches!(
            &q.ops[4],
            StagingOp::AssignLibraryRole { principal_name, role_name, .. } if principal_name == "ana@contoso.com" && role_name == "Read"
        ));
        assert!(matches!(
            &q.ops[5],
            StagingOp::RemoveLibraryRole { principal_name, role_name, .. } if principal_name == "admin@contoso.com" && role_name == "Full Control"
        ));

        // When actor explicitly has Full Control on source library, no cleanup is needed
        let mut explicit_assignments = src_assignments.clone();
        explicit_assignments.push(make_folder_ra(
            "Admin",
            "i:0#.f|membership|admin@contoso.com",
            "User",
            &["Full Control"],
        ));
        let mut q2 = StagingQueue::new();
        let needs_cleanup2 = stage_unique_library_permissions(
            "https://contoso.sharepoint.com/sites/Tgt",
            "Documentos",
            &explicit_assignments,
            &group_map,
            None,
            Some(&tgt_owner),
            Some(&tgt_member),
            Some(&actor),
            Some("admin@contoso.com"),
            &mut q2,
        );
        assert!(!needs_cleanup2);
    }

    #[test]
    fn test_stage_site_collection_admins_sync_destructive_and_additive() {
        let src_m365 = "11111111-1111-1111-1111-111111111111";
        let tgt_m365 = "22222222-2222-2222-2222-222222222222";
        let src_admins = vec![
            make_principal(
                6,
                "Source M365 Owners",
                "src@contoso.onmicrosoft.com",
                "c:0o.c|federateddirectoryclaimprovider|11111111-1111-1111-1111-111111111111_o",
                4,
            ),
            make_principal(
                10,
                "Alice",
                "alice@contoso.com",
                "i:0#.f|membership|alice@contoso.com",
                1,
            ),
            make_principal(
                11,
                "Bob",
                "bob@contoso.com",
                "i:0#.f|membership|bob@contoso.com",
                1,
            ),
        ];
        let tgt_admins = vec![
            make_principal(
                6,
                "Target M365 Owners",
                "tgt@contoso.onmicrosoft.com",
                "c:0o.c|federateddirectoryclaimprovider|22222222-2222-2222-2222-222222222222_o",
                4,
            ),
            make_principal(
                9,
                "Actor",
                "actor@contoso.com",
                "i:0#.f|membership|actor@contoso.com",
                1,
            ),
            make_principal(
                11,
                "Bob",
                "bob@contoso.com",
                "i:0#.f|membership|bob@contoso.com",
                1,
            ),
            make_principal(
                12,
                "Stale Admin",
                "stale@contoso.com",
                "i:0#.f|membership|stale@contoso.com",
                1,
            ),
        ];

        // Destructive: purges Bob and Stale Admin (protecting Target M365 Owners and Actor), then adds Alice & Bob
        let mut q_dest = StagingQueue::new();
        stage_site_collection_admins_sync(
            "https://contoso.sharepoint.com/sites/Tgt",
            &CloneMode::Destructive,
            &src_admins,
            &tgt_admins,
            Some(src_m365),
            Some(tgt_m365),
            Some("actor@contoso.com"),
            &mut q_dest,
        );
        assert!(q_dest.ops.iter().any(|op| matches!(
            op,
            StagingOp::SetSiteAdmin { user_identifier, is_site_admin: false, .. }
            if user_identifier == "stale@contoso.com"
        )));
        assert!(!q_dest.ops.iter().any(|op| matches!(
            op,
            StagingOp::SetSiteAdmin { user_identifier, is_site_admin: false, .. }
            if user_identifier == "actor@contoso.com" || user_identifier.contains(tgt_m365)
        )));
        assert!(q_dest.ops.iter().any(|op| matches!(
            op,
            StagingOp::SetSiteAdmin { user_identifier, is_site_admin: true, .. }
            if user_identifier == "alice@contoso.com"
        )));
        // Bob is in both target and source, so Destructive purge + re-add neutralize each other in StagingQueue
        assert!(!q_dest.ops.iter().any(|op| matches!(
            op,
            StagingOp::SetSiteAdmin { user_identifier, .. }
            if user_identifier == "bob@contoso.com"
        )));
        assert!(!q_dest.ops.iter().any(|op| matches!(
            op,
            StagingOp::SetSiteAdmin { user_identifier, is_site_admin: true, .. }
            if user_identifier.contains(src_m365)
        )));

        // Additive: does NOT remove Stale Admin or re-add existing Bob, only adds Alice
        let mut q_add = StagingQueue::new();
        stage_site_collection_admins_sync(
            "https://contoso.sharepoint.com/sites/Tgt",
            &CloneMode::Additive,
            &src_admins,
            &tgt_admins,
            Some(src_m365),
            Some(tgt_m365),
            Some("actor@contoso.com"),
            &mut q_add,
        );
        assert_eq!(q_add.ops.len(), 1);
        assert!(matches!(
            &q_add.ops[0],
            StagingOp::SetSiteAdmin { user_identifier, is_site_admin: true, .. }
            if user_identifier == "alice@contoso.com"
        ));
    }

    fn make_lib(
        id: &str,
        title: &str,
        exclude_from_offline_client: bool,
        views_total: usize,
        views_hiding_sync: usize,
        views_hiding_shortcut: usize,
    ) -> SpoLibrary {
        SpoLibrary {
            id: id.to_string(),
            title: title.to_string(),
            server_relative_url: format!("/sites/Test/{}", title),
            item_count: 0,
            is_default_documents: title.eq_ignore_ascii_case("Documents")
                || title.eq_ignore_ascii_case("Documentos"),
            exclude_from_offline_client,
            views_total,
            views_hiding_shortcut,
            views_hiding_sync,
            shortcut_button_hidden: views_total > 0 && views_hiding_shortcut == views_total,
        }
    }

    #[test]
    fn test_stage_destructive_site_offline_sync() {
        let tgt_url = "https://contoso.sharepoint.com/sites/Tgt";

        let mut q_same = StagingQueue::new();
        stage_destructive_site_offline_sync(tgt_url, "Target", true, true, &mut q_same);
        assert!(q_same.is_empty());

        let mut q_disable = StagingQueue::new();
        stage_destructive_site_offline_sync(tgt_url, "Target", true, false, &mut q_disable);
        assert_eq!(q_disable.len(), 1);
        assert!(matches!(
            &q_disable.ops[0],
            StagingOp::SetSiteOfflineSync {
                exclude_from_offline_client: true,
                site_title,
                ..
            } if site_title == "Target"
        ));

        let mut q_enable = StagingQueue::new();
        stage_destructive_site_offline_sync(tgt_url, "Target", false, true, &mut q_enable);
        assert_eq!(q_enable.len(), 1);
        assert!(matches!(
            &q_enable.ops[0],
            StagingOp::SetSiteOfflineSync {
                exclude_from_offline_client: false,
                ..
            }
        ));
    }

    #[test]
    fn test_stage_destructive_library_sync_and_shortcuts_surviving_target() {
        let tgt_url = "https://contoso.sharepoint.com/sites/Tgt";

        // 1. Source disables both sync and shortcuts; target has both enabled -> stages both ops
        let src_disabled = make_lib("src-1", "Documents", true, 2, 2, 2);
        let tgt_enabled = make_lib("tgt-1", "Documentos", false, 2, 0, 0);
        let mut q1 = StagingQueue::new();
        stage_destructive_library_sync_and_shortcuts(
            tgt_url,
            &src_disabled,
            Some(&tgt_enabled),
            "Documentos",
            &mut q1,
        );
        assert_eq!(q1.len(), 2);
        assert!(matches!(
            &q1.ops[0],
            StagingOp::SetLibraryOfflineSync {
                library_id,
                library_title,
                exclude_from_offline_client: true,
                apply_view_formatting: false,
                ..
            } if library_id == "tgt-1" && library_title == "Documentos"
        ));
        assert!(matches!(
            &q1.ops[1],
            StagingOp::SetLibraryOneDriveShortcuts {
                library_id,
                library_title,
                hide_shortcut_button: true,
                ..
            } if library_id == "tgt-1" && library_title == "Documentos"
        ));

        // 2. Source enables both; target has both disabled -> stages both re-enable ops
        let src_enabled = make_lib("src-1", "Documents", false, 2, 0, 0);
        let tgt_disabled = make_lib("tgt-1", "Documentos", true, 2, 2, 2);
        let mut q2 = StagingQueue::new();
        stage_destructive_library_sync_and_shortcuts(
            tgt_url,
            &src_enabled,
            Some(&tgt_disabled),
            "Documentos",
            &mut q2,
        );
        assert_eq!(q2.len(), 2);
        assert!(matches!(
            &q2.ops[0],
            StagingOp::SetLibraryOfflineSync {
                exclude_from_offline_client: false,
                apply_view_formatting: false,
                ..
            }
        ));
        assert!(matches!(
            &q2.ops[1],
            StagingOp::SetLibraryOneDriveShortcuts {
                hide_shortcut_button: false,
                ..
            }
        ));

        // 3. Partial sync-view mismatch on target (flag matches, but 1 of 2 views still hides sync)
        let tgt_partial_views = make_lib("tgt-1", "Documentos", false, 2, 1, 0);
        let mut q3 = StagingQueue::new();
        stage_destructive_library_sync_and_shortcuts(
            tgt_url,
            &src_enabled,
            Some(&tgt_partial_views),
            "Documentos",
            &mut q3,
        );
        assert_eq!(q3.len(), 1);
        assert!(matches!(
            &q3.ops[0],
            StagingOp::SetLibraryOfflineSync {
                exclude_from_offline_client: false,
                apply_view_formatting: false,
                ..
            }
        ));

        // 4. Matching states -> no-op
        let mut q4 = StagingQueue::new();
        stage_destructive_library_sync_and_shortcuts(
            tgt_url,
            &src_disabled,
            Some(&tgt_disabled),
            "Documentos",
            &mut q4,
        );
        assert!(q4.is_empty());
    }

    #[test]
    fn test_stage_destructive_library_sync_and_shortcuts_new_library() {
        let tgt_url = "https://contoso.sharepoint.com/sites/Tgt";

        // Newly created library with defaults enabled in source -> nothing staged
        let src_default = make_lib("src-2", "Planos", false, 1, 0, 0);
        let mut q_default = StagingQueue::new();
        stage_destructive_library_sync_and_shortcuts(
            tgt_url,
            &src_default,
            None,
            "Planos",
            &mut q_default,
        );
        assert!(q_default.is_empty());

        // Newly created library with both disabled in source -> staged with empty library_id
        let src_locked = make_lib("src-3", "Confidencial", true, 1, 1, 1);
        let mut q_locked = StagingQueue::new();
        stage_destructive_library_sync_and_shortcuts(
            tgt_url,
            &src_locked,
            None,
            "Confidencial",
            &mut q_locked,
        );
        assert_eq!(q_locked.len(), 2);
        assert!(matches!(
            &q_locked.ops[0],
            StagingOp::SetLibraryOfflineSync {
                library_id,
                library_title,
                exclude_from_offline_client: true,
                apply_view_formatting: false,
                ..
            } if library_id.is_empty() && library_title == "Confidencial"
        ));
        assert!(matches!(
            &q_locked.ops[1],
            StagingOp::SetLibraryOneDriveShortcuts {
                library_id,
                library_title,
                hide_shortcut_button: true,
                ..
            } if library_id.is_empty() && library_title == "Confidencial"
        ));
    }
}
