use crate::api::spo::SpoClient;
use crate::api::spo_folders::role_names_equivalent;
use crate::models::{
    CloneConfig, CloneMode, GroupKind, SpoGroup, SpoRoleDefinition, SpoUser, StagingOp,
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

pub struct SiteClonerEngine {
    spo: SpoClient,
}

impl SiteClonerEngine {
    pub fn new(spo: SpoClient) -> Self {
        Self { spo }
    }

    /// Build a complete `StagingQueue` of atomic operations to clone `source_site_url` into `target_site_url`.
    pub async fn plan_clone(&self, cfg: &CloneConfig) -> Result<StagingQueue> {
        let mut queue = StagingQueue::new();
        let src_url = cfg.source_site_url.trim_end_matches('/');
        let tgt_url = cfg.target_site_url.trim_end_matches('/');

        if src_url.eq_ignore_ascii_case(tgt_url) {
            return Err(anyhow!(
                "El sitio origen y el sitio destino no pueden ser el mismo ('{}')",
                src_url
            ));
        }

        let src_groups = self.spo.get_site_groups(src_url).await?;
        let tgt_groups = self.spo.get_site_groups(tgt_url).await?;
        let src_libs = self.spo.get_document_libraries(src_url).await?;
        let tgt_libs = self.spo.get_document_libraries(tgt_url).await?;
        let (src_m365_res, tgt_m365_res, src_title_res) = tokio::join!(
            self.spo.get_site_m365_group_id(src_url),
            self.spo.get_site_m365_group_id(tgt_url),
            self.spo.get_web_title(src_url)
        );
        let src_m365_group_id = src_m365_res.ok().flatten();
        let tgt_m365_group_id = tgt_m365_res.ok().flatten();
        let src_site_title = src_title_res
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());

        let mut deleted_tgt_lib_ids: HashSet<String> = HashSet::new();
        let mut deleted_tgt_group_titles: HashSet<String> = HashSet::new();
        let base_sub_clean = cfg.target_base_folder.trim_matches('/');

        // Step 0 (Destructive Mode only): Clean target groups/members and target libraries/folders/files
        if cfg.mode == CloneMode::Destructive {
            if cfg.include_groups {
                let mut tgt_members_by_group: HashMap<i64, Vec<SpoUser>> = HashMap::new();
                for tgt_g in tgt_groups.iter().filter(|g| g.kind != GroupKind::Custom) {
                    let members = self
                        .spo
                        .get_group_members(tgt_url, tgt_g.id)
                        .await
                        .unwrap_or_default();
                    tgt_members_by_group.insert(tgt_g.id, members);
                }
                deleted_tgt_group_titles = stage_destructive_group_cleanup(
                    tgt_url,
                    &tgt_groups,
                    &tgt_members_by_group,
                    tgt_m365_group_id.as_deref(),
                    cfg.current_actor_upn.as_deref(),
                    &mut queue,
                );
            }

            if cfg.include_files {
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
            let (src_role_defs, tgt_role_defs) = tokio::try_join!(
                self.spo.get_role_definitions(src_url),
                self.spo.get_role_definitions(tgt_url)
            )?;
            for rd in find_missing_role_definitions(&src_role_defs, &tgt_role_defs) {
                queue.push(StagingOp::CreateRoleDefinition {
                    site_url: tgt_url.to_string(),
                    role_name: rd.name.clone(),
                    description: rd.description.clone(),
                    order: rd.order,
                    base_permissions_high: rd.base_permissions_high,
                    base_permissions_low: rd.base_permissions_low,
                });
            }
        }

        // Always build the source -> target group name translation map (even if `include_groups == false`)
        // so Step 3 folder permissions referencing standard groups map cleanly to target standard groups.
        let src_stems = extract_standard_group_stems(src_site_title.as_deref(), &src_groups);
        let group_name_map = build_group_name_map(&src_groups, src_site_title.as_deref(), &tgt_groups);

        // Step 1: Clone Groups, Members, and Site-Level Role Assignments
        if cfg.include_groups {
            let mut has_owner_src = false;
            let mut has_member_src = false;
            let mut has_visitor_src = false;
            let mut owner_src_roles: Vec<String> = Vec::new();
            let mut member_src_roles: Vec<String> = Vec::new();
            let mut visitor_src_roles: Vec<String> = Vec::new();

            for src_grp in &src_groups {
                match effective_standard_group_kind(src_grp, &src_stems) {
                    Some(GroupKind::AssociatedOwner) => {
                        has_owner_src = true;
                        for role in &src_grp.permission_levels {
                            if !owner_src_roles.iter().any(|r| role_names_equivalent(r, role)) {
                                owner_src_roles.push(role.clone());
                            }
                        }
                        if let Some(tgt_g) = tgt_owner_grp {
                            self.stage_group_members_sync(
                                src_url,
                                tgt_url,
                                src_grp.id,
                                &GroupKind::AssociatedOwner,
                                tgt_g.id,
                                &tgt_g.title,
                                src_m365_group_id.as_deref(),
                                &mut queue,
                            )
                            .await?;
                        }
                    }
                    Some(GroupKind::AssociatedMember) => {
                        has_member_src = true;
                        for role in &src_grp.permission_levels {
                            if !member_src_roles.iter().any(|r| role_names_equivalent(r, role)) {
                                member_src_roles.push(role.clone());
                            }
                        }
                        if let Some(tgt_g) = tgt_member_grp {
                            self.stage_group_members_sync(
                                src_url,
                                tgt_url,
                                src_grp.id,
                                &GroupKind::AssociatedMember,
                                tgt_g.id,
                                &tgt_g.title,
                                src_m365_group_id.as_deref(),
                                &mut queue,
                            )
                            .await?;
                        }
                    }
                    Some(GroupKind::AssociatedVisitor) => {
                        has_visitor_src = true;
                        for role in &src_grp.permission_levels {
                            if !visitor_src_roles.iter().any(|r| role_names_equivalent(r, role)) {
                                visitor_src_roles.push(role.clone());
                            }
                        }
                        if let Some(tgt_g) = tgt_visitor_grp {
                            self.stage_group_members_sync(
                                src_url,
                                tgt_url,
                                src_grp.id,
                                &GroupKind::AssociatedVisitor,
                                tgt_g.id,
                                &tgt_g.title,
                                src_m365_group_id.as_deref(),
                                &mut queue,
                            )
                            .await?;
                        }
                    }
                    Some(GroupKind::Custom) | None => {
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
            }

            if has_owner_src {
                if let Some(tgt_g) = tgt_owner_grp {
                    stage_standard_group_site_roles(
                        tgt_url,
                        &owner_src_roles,
                        tgt_g,
                        &cfg.mode,
                        &mut queue,
                    );
                }
            }
            if has_member_src {
                if let Some(tgt_g) = tgt_member_grp {
                    stage_standard_group_site_roles(
                        tgt_url,
                        &member_src_roles,
                        tgt_g,
                        &cfg.mode,
                        &mut queue,
                    );
                }
            }
            if has_visitor_src {
                if let Some(tgt_g) = tgt_visitor_grp {
                    stage_standard_group_site_roles(
                        tgt_url,
                        &visitor_src_roles,
                        tgt_g,
                        &cfg.mode,
                        &mut queue,
                    );
                }
            }
        }

        // Step 2: Document Libraries & Server-Side Copy of Folders and Files
        let tgt_default_lib = tgt_libs
            .iter()
            .find(|l| l.is_default_documents && !deleted_tgt_lib_ids.contains(&l.id.to_lowercase()));

        for src_lib in &src_libs {
            if let Some(ref filter) = cfg.libraries_filter {
                if !filter.is_empty()
                    && !filter
                        .iter()
                        .any(|f| f.eq_ignore_ascii_case("all") || f.eq_ignore_ascii_case(&src_lib.title))
                {
                    continue;
                }
            }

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

            // Step 3: Replicate Unique Folder Permissions (Broken Inheritance) top-down by depth
            if cfg.include_unique_permissions {
                let unique_folders = self
                    .spo
                    .get_folders_with_unique_permissions(
                        src_url,
                        &src_lib.title,
                        &src_lib.server_relative_url,
                    )
                    .await
                    .unwrap_or_default();

                for ufolder in unique_folders {
                    let target_rel_path = if base_sub.is_empty() {
                        ufolder.relative_path.clone()
                    } else {
                        format!("{}/{}", base_sub, ufolder.relative_path.trim_matches('/'))
                    };

                    queue.push(StagingOp::BreakFolderInheritance {
                        site_url: tgt_url.to_string(),
                        library_title: tgt_lib_title.clone(),
                        relative_folder_path: target_rel_path.clone(),
                        copy_parent_roles: false,
                        clear_subscopes: true,
                    });

                    for ra in ufolder.role_assignments {
                        let (mapped_principal, mapped_principal_type) =
                            if ra.principal_type == "SharePointGroup" {
                                let name = group_name_map
                                    .get(&ra.principal_title.trim().to_lowercase())
                                    .cloned()
                                    .unwrap_or_else(|| ra.principal_title.clone());
                                (name, ra.principal_type.clone())
                            } else if ra.principal_type == "SecurityGroup" {
                                match match_src_m365_group_slot(
                                    &ra.principal_login_name,
                                    src_m365_group_id.as_deref(),
                                ) {
                                    Some(GroupKind::AssociatedOwner) => {
                                        if let Some(tgt_g) = tgt_owner_grp {
                                            (tgt_g.title.clone(), "SharePointGroup".to_string())
                                        } else {
                                            (
                                                ra.principal_login_name.clone(),
                                                ra.principal_type.clone(),
                                            )
                                        }
                                    }
                                    Some(GroupKind::AssociatedMember) => {
                                        if let Some(tgt_g) = tgt_member_grp {
                                            (tgt_g.title.clone(), "SharePointGroup".to_string())
                                        } else {
                                            (
                                                ra.principal_login_name.clone(),
                                                ra.principal_type.clone(),
                                            )
                                        }
                                    }
                                    _ => (
                                        ra.principal_login_name.clone(),
                                        ra.principal_type.clone(),
                                    ),
                                }
                            } else {
                                let user_ident = ra
                                    .principal_login_name
                                    .split('|')
                                    .next_back()
                                    .unwrap_or(&ra.principal_login_name)
                                    .to_string();
                                (user_ident, ra.principal_type.clone())
                            };

                        for role in ra.roles {
                            queue.push(StagingOp::AssignFolderRole {
                                site_url: tgt_url.to_string(),
                                library_title: tgt_lib_title.clone(),
                                relative_folder_path: target_rel_path.clone(),
                                principal_name: mapped_principal.clone(),
                                principal_type: mapped_principal_type.clone(),
                                role_name: role,
                                create_group_if_missing: true,
                            });
                        }
                    }
                }
            }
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
}
