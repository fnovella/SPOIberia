use crate::api::spo::SpoClient;
use crate::models::{
    CloneConfig, CloneMode, GroupKind, SpoGroup, SpoRoleDefinition, SpoUser, StagingOp,
};
use crate::staging::StagingQueue;
use anyhow::{anyhow, Result};
use std::collections::{HashMap, HashSet};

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
            if src.hidden
                || src.role_type_kind == 1
                || clean.eq_ignore_ascii_case("Limited Access")
                || clean.eq_ignore_ascii_case("Acceso limitado")
                || clean.eq_ignore_ascii_case("System.LimitedView")
            {
                return false;
            }
            !tgt_defs.iter().any(|tgt| {
                tgt.name.trim().eq_ignore_ascii_case(clean)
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
        let (src_m365_res, tgt_m365_res) = tokio::join!(
            self.spo.get_site_m365_group_id(src_url),
            self.spo.get_site_m365_group_id(tgt_url)
        );
        let src_m365_group_id = src_m365_res.ok().flatten();
        let tgt_m365_group_id = tgt_m365_res.ok().flatten();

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

        // Map source group title -> target group title (handling associated Owner/Member/Visitor groups automatically)
        let mut group_name_map: HashMap<String, String> = HashMap::new();

        // Step 1: Clone Groups, Members, and Site-Level Role Assignments
        if cfg.include_groups {
            for src_grp in &src_groups {
                match src_grp.kind {
                    GroupKind::AssociatedOwner => {
                        if let Some(tgt_g) = tgt_owner_grp {
                            group_name_map.insert(src_grp.title.clone(), tgt_g.title.clone());
                            self.stage_group_members_sync(
                                src_url,
                                tgt_url,
                                src_grp.id,
                                &src_grp.kind,
                                tgt_g.id,
                                &tgt_g.title,
                                src_m365_group_id.as_deref(),
                                &mut queue,
                            )
                            .await?;
                        }
                    }
                    GroupKind::AssociatedMember => {
                        if let Some(tgt_g) = tgt_member_grp {
                            group_name_map.insert(src_grp.title.clone(), tgt_g.title.clone());
                            self.stage_group_members_sync(
                                src_url,
                                tgt_url,
                                src_grp.id,
                                &src_grp.kind,
                                tgt_g.id,
                                &tgt_g.title,
                                src_m365_group_id.as_deref(),
                                &mut queue,
                            )
                            .await?;
                        }
                    }
                    GroupKind::AssociatedVisitor => {
                        if let Some(tgt_g) = tgt_visitor_grp {
                            group_name_map.insert(src_grp.title.clone(), tgt_g.title.clone());
                            self.stage_group_members_sync(
                                src_url,
                                tgt_url,
                                src_grp.id,
                                &src_grp.kind,
                                tgt_g.id,
                                &tgt_g.title,
                                src_m365_group_id.as_deref(),
                                &mut queue,
                            )
                            .await?;
                        }
                    }
                    GroupKind::Custom => {
                        group_name_map.insert(src_grp.title.clone(), src_grp.title.clone());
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
                        let mapped_principal = if ra.principal_type == "SharePointGroup" {
                            group_name_map
                                .get(&ra.principal_title)
                                .cloned()
                                .unwrap_or(ra.principal_title.clone())
                        } else {
                            ra.principal_login_name
                                .split('|')
                                .next_back()
                                .unwrap_or(&ra.principal_login_name)
                                .to_string()
                        };

                        for role in ra.roles {
                            queue.push(StagingOp::AssignFolderRole {
                                site_url: tgt_url.to_string(),
                                library_title: tgt_lib_title.clone(),
                                relative_folder_path: target_rel_path.clone(),
                                principal_name: mapped_principal.clone(),
                                principal_type: ra.principal_type.clone(),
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
}
