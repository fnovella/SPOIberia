use crate::cloner::SiteClonerEngine;
use crate::i18n::Lang;
use crate::importer::MatrixImporter;
use crate::models::{
    CloneConfig, CloneMode, SpoGroup, SpoSite,
};
use crate::staging::TransactionExecutor;
use std::path::PathBuf;


use super::*;

pub(super) fn resolve_target_group_id(
    groups: &[SpoGroup],
    preferred_group_id: Option<i64>,
) -> Option<i64> {
    preferred_group_id
        .filter(|id| groups.iter().any(|g| g.id == *id))
        .or_else(|| groups.first().map(|g| g.id))
}

impl App {
    pub fn trigger_browser_login(&mut self) {
        let Some(target) = self.resolve_login_target_or_toast() else {
            return;
        };
        self.busy_message = Some(
            self.lang
                .tr(
                    "Resolviendo tenant e iniciando sesión en el navegador (PKCE)...",
                    "Resolving tenant and signing in via browser (PKCE)...",
                )
                .to_string(),
        );
        let auth = self.auth.clone();
        let graph = self.graph.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            match auth.login_interactive_browser(Some(&target), None).await {
                Ok(_) => match graph.get_me_and_root_site().await {
                    Ok((me, root)) => {
                        let _ = tx.send(AsyncEvent::AuthCompleted {
                            user_upn: me.user_principal_name.or(me.mail).unwrap_or_default(),
                            display_name: me.display_name.unwrap_or_default(),
                            root_url: root.web_url,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::Error(e.to_string()));
                    }
                },
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_device_code_login(&mut self) {
        let Some(target) = self.resolve_login_target_or_toast() else {
            return;
        };
        self.busy_message = Some(
            self.lang
                .tr(
                    "Resolviendo tenant y solicitando código de dispositivo a Entra ID...",
                    "Resolving tenant and requesting device code from Entra ID...",
                )
                .to_string(),
        );
        let auth = self.auth.clone();
        let graph = self.graph.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            match auth.start_device_code(Some(&target), None).await {
                Ok((prompt, tenant, client_id)) => {
                    let _ = tx.send(AsyncEvent::DeviceCodeReady(prompt.clone()));
                    match auth.poll_device_code(&prompt, &tenant, &client_id).await {
                        Ok(_) => match graph.get_me_and_root_site().await {
                            Ok((me, root)) => {
                                let _ = tx.send(AsyncEvent::AuthCompleted {
                                    user_upn: me
                                        .user_principal_name
                                        .or(me.mail)
                                        .unwrap_or_default(),
                                    display_name: me.display_name.unwrap_or_default(),
                                    root_url: root.web_url,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::Error(e.to_string()));
                            }
                        },
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::Error(e.to_string()));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_discover_sites(&mut self, keyword: Option<String>) {
        let lang = self.lang;
        self.busy_message = Some(match &keyword {
            Some(k) => match lang {
                Lang::Es => format!(
                    "Buscando sitios SharePoint ('{}') y verificando rol Admin/Owner...",
                    k
                ),
                Lang::En => format!(
                    "Searching SharePoint sites ('{}') and checking Admin/Owner role...",
                    k
                ),
            },
            None => lang
                .tr(
                    "Descubriendo sitios SharePoint donde eres Administrador o Propietario...",
                    "Discovering SharePoint sites where you are Admin or Owner...",
                )
                .to_string(),
        });
        let spo = self.spo.clone();
        let graph = self.graph.clone();
        let db = self.db.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            match spo
                .discover_admin_and_owner_sites(&graph, keyword.as_deref())
                .await
            {
                Ok(sites) => {
                    let _ = db.save_cached_sites(&sites);
                    let _ = tx.send(AsyncEvent::SitesDiscovered(sites));
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_check_manual_site(&mut self, url: String) {
        let lang = self.lang;
        self.busy_message = Some(match lang {
            Lang::Es => format!("Verificando acceso y permisos en '{}'...", url),
            Lang::En => format!("Checking access and permissions on '{}'...", url),
        });
        let spo = self.spo.clone();
        let db = self.db.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            match spo.check_user_site_role(&url).await {
                Ok(Some(site)) => {
                    let _ = db.save_cached_sites(std::slice::from_ref(&site));
                    let _ = tx.send(AsyncEvent::SingleSiteChecked(site));
                }
                Ok(None) => {
                    let _ = tx.send(AsyncEvent::Error(match lang {
                        Lang::Es => format!(
                            "No tienes permisos de Administrador ni Propietario en '{}'",
                            url
                        ),
                        Lang::En => format!(
                            "You do not have Admin or Owner permissions on '{}'",
                            url
                        ),
                    }));
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn enter_site_workspace(&mut self, site: SpoSite) {
        let site_url = site.url.clone();
        self.current_site = Some(site);
        self.site_exclude_from_offline_client = None;
        self.site_members_can_share = None;
        self.screen = Screen::SiteWorkspace;
        self.tab = WorkspaceTab::GroupsAndUsers;
        self.focus = PaneFocus::Left;
        self.groups.clear();
        self.marked_group_ids.clear();
        self.group_members.clear();
        self.site_role_definitions.clear();
        self.libraries.clear();
        self.current_folder_path.clear();
        self.folder_ancestors.clear();
        self.folders.clear();
        self.selected_group_idx = 0;
        self.selected_member_idx = 0;
        self.selected_library_idx = 0;
        self.selected_folder_idx = 0;
        self.trigger_reload_workspace(&site_url);
    }

    pub fn trigger_reload_workspace(&mut self, site_url: &str) {
        self.busy_message = Some(match self.lang {
            Lang::Es => format!("Cargando grupos, miembros y bibliotecas de '{}'...", site_url),
            Lang::En => format!("Loading groups, members, and libraries from '{}'...", site_url),
        });
        let spo = self.spo.clone();
        let db = self.db.clone();
        let tx = self.tx_sender.clone();
        let url = site_url.to_string();
        let lang = self.lang;
        let preferred_group_id = self.selected_group().map(|g| g.id);
        let preferred_lib_title = self.selected_library().map(|l| l.title.clone());
        let preferred_folder_path = self.current_folder_path.clone();

        tokio::spawn(async move {
            let (groups_res, libs_res, web_sync_res, role_defs_res) = tokio::join!(
                spo.get_site_groups(&url),
                spo.get_document_libraries(&url),
                spo.get_web_sync_and_sharing(&url),
                spo.get_role_definitions(&url)
            );
            match groups_res {
                Ok(mut groups) => {
                    groups.insert(0, make_sca_virtual_group(lang));
                    let role_definitions = role_defs_res
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|rd| rd.role_type_kind != 1 && rd.role_type_kind != 7)
                        .collect();
                    let target_group_id = resolve_target_group_id(&groups, preferred_group_id);
                    let initial_members = match target_group_id {
                        Some(crate::models::SITE_COLLECTION_ADMINS_GROUP_ID) => spo
                            .get_site_collection_admins(&url)
                            .await
                            .unwrap_or_default(),
                        Some(grp_id) => spo
                            .get_group_members(&url, grp_id)
                            .await
                            .unwrap_or_default(),
                        None => Vec::new(),
                    };
                    let libraries = spo
                        .populate_libraries_shortcut_status(&url, libs_res.unwrap_or_default())
                        .await;
                    let target_lib_title = preferred_lib_title
                        .filter(|t| libraries.iter().any(|l| l.title.eq_ignore_ascii_case(t)))
                        .or_else(|| libraries.first().map(|l| l.title.clone()));

                    let (loaded_folder_path, initial_ancestors, initial_folders) =
                        if let Some(ref lib_title) = target_lib_title {
                            let sub = if preferred_folder_path.is_empty() {
                                None
                            } else {
                                Some(preferred_folder_path.as_str())
                            };
                            match spo.list_folders_with_context(&url, lib_title, sub).await {
                                Ok((anc, flds)) => (preferred_folder_path, anc, flds),
                                Err(_) if sub.is_some() => {
                                    let (anc, flds) = spo
                                        .list_folders_with_context(&url, lib_title, None)
                                        .await
                                        .unwrap_or_default();
                                    (String::new(), anc, flds)
                                }
                                Err(_) => (String::new(), Vec::new(), Vec::new()),
                            }
                        } else {
                            (String::new(), Vec::new(), Vec::new())
                        };
                    let transactions = db.list_transactions(Some(&url), 50).unwrap_or_default();
                    let (site_exclude_from_offline_client, site_members_can_share) =
                        match web_sync_res.ok() {
                            Some((_, ex, sh)) => (Some(ex), Some(sh)),
                            None => (None, None),
                        };
                    let _ = tx.send(AsyncEvent::SiteWorkspaceLoaded {
                        groups,
                        loaded_group_id: target_group_id,
                        initial_members,
                        libraries,
                        loaded_library_title: target_lib_title,
                        loaded_folder_path,
                        initial_ancestors,
                        initial_folders,
                        transactions,
                        site_exclude_from_offline_client,
                        site_members_can_share,
                        role_definitions,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }


    pub fn trigger_load_role_definitions(&mut self) {
        let Some(ref site) = self.current_site else {
            return;
        };
        let site_url = site.url.clone();
        self.busy_message = Some(
            self.lang
                .tr(
                    "Cargando niveles de permiso (roles)...",
                    "Loading permission levels (roles)...",
                )
                .to_string(),
        );
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();
        tokio::spawn(async move {
            match spo.get_role_definitions(&site_url).await {
                Ok(defs) => {
                    let _ = tx.send(AsyncEvent::RoleDefinitionsLoaded(defs));
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_load_group_members(&mut self, group_id: i64) {
        let Some(ref site) = self.current_site else {
            return;
        };
        let site_url = site.url.clone();
        self.busy_message = Some(
            self.lang
                .tr(
                    "Cargando miembros del grupo...",
                    "Loading group members...",
                )
                .to_string(),
        );
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let res = if group_id == crate::models::SITE_COLLECTION_ADMINS_GROUP_ID {
                spo.get_site_collection_admins(&site_url).await
            } else {
                spo.get_group_members(&site_url, group_id).await
            };
            match res {
                Ok(members) => {
                    let _ = tx.send(AsyncEvent::GroupMembersLoaded { group_id, members });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }
}

fn make_sca_virtual_group(lang: Lang) -> SpoGroup {
    SpoGroup {
        id: crate::models::SITE_COLLECTION_ADMINS_GROUP_ID,
        title: lang
            .tr(
                "Administradores de colección de sitios (SCA)",
                "Site Collection Administrators (SCA)",
            )
            .to_string(),
        description: lang
            .tr(
                "Administradores principales de toda la colección de sitios",
                "Primary Site Collection Administrators",
            )
            .to_string(),
        owner_title: "SharePoint".to_string(),
        kind: crate::models::GroupKind::SiteCollectionAdmin,
        permission_levels: vec!["Site Admin".to_string()],
    }
}

impl App {

    pub fn trigger_load_library_folders(
        &mut self,
        library_title: String,
        relative_subpath: Option<String>,
        select_folder_name: Option<String>,
    ) {
        let Some(ref site) = self.current_site else {
            return;
        };
        let clean_sub = relative_subpath
            .as_deref()
            .unwrap_or("")
            .trim_matches('/')
            .to_string();
        self.current_folder_path = clean_sub.clone();
        let site_url = site.url.clone();
        self.busy_message = Some(match (clean_sub.is_empty(), self.lang) {
            (true, Lang::Es) => format!("Cargando carpetas de '{}'...", library_title),
            (true, Lang::En) => format!("Loading folders from '{}'...", library_title),
            (false, Lang::Es) => format!("Cargando carpetas de '{}/{}'...", library_title, clean_sub),
            (false, Lang::En) => format!("Loading folders from '{}/{}'...", library_title, clean_sub),
        });
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let sub_opt = if clean_sub.is_empty() {
                None
            } else {
                Some(clean_sub.as_str())
            };
            match spo
                .list_folders_with_context(&site_url, &library_title, sub_opt)
                .await
            {
                Ok((ancestors, folders)) => {
                    let _ = tx.send(AsyncEvent::LibraryFoldersLoaded {
                        library_title,
                        relative_subpath: clean_sub,
                        ancestors,
                        folders,
                        select_folder_name,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn navigate_into_selected_folder(&mut self) {
        if self.is_parent_row_selected() {
            self.navigate_up_folder();
            return;
        }
        let Some(lib_title) = self.selected_library().map(|l| l.title.clone()) else {
            return;
        };
        let Some(folder) = self.selected_folder().cloned() else {
            return;
        };
        self.trigger_load_library_folders(lib_title, Some(folder.relative_path), None);
    }

    pub fn navigate_up_folder(&mut self) -> bool {
        if self.current_folder_path.is_empty() {
            return false;
        }
        let Some(lib_title) = self.selected_library().map(|l| l.title.clone()) else {
            return false;
        };
        let clean = self.current_folder_path.trim_matches('/').to_string();
        let (parent_opt, child_name) = match clean.rsplit_once('/') {
            Some((parent, child)) => (Some(parent.to_string()), child.to_string()),
            None => (None, clean),
        };
        self.trigger_load_library_folders(lib_title, parent_opt, Some(child_name));
        true
    }

    pub fn trigger_search_directory_users(&mut self, query: String) {
        let site_url = self.current_site.as_ref().map(|s| s.url.clone());
        let graph = self.graph.clone();
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let mut results = graph.search_directory_users(&query).await.unwrap_or_default();
            if results.is_empty() {
                if let Some(ref url) = site_url {
                    results = spo.search_people_picker(url, &query).await.unwrap_or_default();
                }
            }
            let _ = tx.send(AsyncEvent::DirectoryUsersFound { query, results });
        });
    }

    pub fn trigger_import_matrix_file(&mut self, file_path: String) {
        let Some(ref site) = self.current_site else {
            return;
        };
        let site_url = site.url.clone();
        let default_lib = self.selected_library().map(|l| l.title.clone());
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let path = PathBuf::from(file_path.trim());
            match MatrixImporter::load_from_file(&path, default_lib.as_deref()) {
                Ok(specs) => {
                    let q = MatrixImporter::specs_to_staging_queue(&site_url, &specs);
                    let src_name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("matrix")
                        .to_string();
                    let _ = tx.send(AsyncEvent::MatrixImported {
                        queue_ops: q.ops,
                        source_file: src_name,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_export_matrix_file(&mut self, file_path: String) {
        let Some(ref site) = self.current_site else {
            return;
        };
        let site_url = site.url.clone();
        let lib_title = self
            .selected_library()
            .map(|l| l.title.clone())
            .unwrap_or_else(|| "Documents".to_string());
        self.busy_message = Some(match self.lang {
            Lang::Es => format!(
                "Exportando permisos únicos de '{}' a '{}'...",
                lib_title, file_path
            ),
            Lang::En => format!(
                "Exporting unique permissions from '{}' to '{}'...",
                lib_title, file_path
            ),
        });
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let path = PathBuf::from(file_path.trim());
            match MatrixImporter::export_library_permissions_to_file(&spo, &site_url, &lib_title, &path).await {
                Ok(count) => {
                    let _ = tx.send(AsyncEvent::MatrixExported {
                        count,
                        path: path.display().to_string(),
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_export_group_members(&mut self, file_path: String, all_groups: bool) {
        let Some(ref site) = self.current_site else {
            return;
        };
        let target_groups: Vec<SpoGroup> = if all_groups {
            self.groups.clone()
        } else if !self.marked_group_ids.is_empty() {
            self.groups
                .iter()
                .filter(|g| self.marked_group_ids.contains(&g.id))
                .cloned()
                .collect()
        } else {
            self.selected_group().into_iter().cloned().collect()
        };

        if target_groups.is_empty() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "No hay grupos seleccionados para exportar.",
                        "No groups selected to export.",
                    )
                    .to_string(),
                true,
            ));
            return;
        }

        let site_url = site.url.clone();
        let count = target_groups.len();
        self.busy_message = Some(match self.lang {
            Lang::Es => format!(
                "Exportando miembros de {} grupo(s) a '{}'...",
                count, file_path
            ),
            Lang::En => format!(
                "Exporting members of {} group(s) to '{}'...",
                count, file_path
            ),
        });
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let path = PathBuf::from(file_path.trim());
            match crate::group_export::collect_groups_members(&spo, &site_url, &target_groups).await
            {
                Ok(report) => {
                    let opts = crate::group_export::GroupExportOptions::default();
                    match crate::group_export::write_group_members_export(
                        &report, &path, None, &opts,
                    ) {
                        Ok(summary) => {
                            let _ = tx.send(AsyncEvent::GroupMembersExported {
                                groups_count: summary.groups_count,
                                total_rows: summary.total_rows,
                                unique_users: summary.unique_users,
                                path: summary.path,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::Error(e.to_string()));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_plan_clone(&mut self) {
        let Some(ref target_site) = self.current_site else {
            return;
        };
        if self.clone_source_url.trim().is_empty() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "Indica primero la URL del sitio SharePoint Origen (pulsa 's')",
                        "Enter the Source SharePoint site URL first (press 's')",
                    )
                    .to_string(),
                true,
            ));
            return;
        }
        let cfg = CloneConfig {
            source_site_url: self.clone_source_url.trim().to_string(),
            target_site_url: target_site.url.clone(),
            libraries_filter: None,
            target_base_folder: self.clone_target_base_folder.clone(),
            include_groups: self.clone_include_groups,
            include_files: self.clone_include_files,
            include_unique_permissions: self.clone_include_unique_perms,
            include_homepage: self.clone_include_homepage,
            overwrite: self.clone_overwrite,
            note: Some(format!(
                "Clonado {} desde {}",
                if self.clone_destructive {
                    "DESTRUCTIVO"
                } else {
                    "aditivo"
                },
                self.clone_source_url
            )),
            mode: if self.clone_destructive {
                CloneMode::Destructive
            } else {
                CloneMode::Additive
            },
            current_actor_upn: if self.user_upn.is_empty() {
                None
            } else {
                Some(self.user_upn.clone())
            },
        };

        self.busy_message = None;
        self.clone_plan_state = Some(crate::clone_log::ClonePlanningState::new(&cfg, None));
        self.modal = Modal::ClonePlanningProgress;
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let cloner = SiteClonerEngine::new(spo);
            let tx_prog = tx.clone();
            let cb = move |ev| {
                let _ = tx_prog.send(AsyncEvent::ClonePlanProgress(ev));
            };
            match cloner.plan_clone_with_progress(&cfg, Some(&cb)).await {
                Ok(q) => {
                    let _ = tx.send(AsyncEvent::ClonePlanned {
                        queue_ops: q.ops,
                        source_url: cfg.source_site_url,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_export_clone_plan(&mut self, output_path: std::path::PathBuf) {
        let Some(ref target_site) = self.current_site else {
            return;
        };
        if self.clone_source_url.trim().is_empty() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "Indica primero la URL del sitio SharePoint Origen (pulsa 's')",
                        "Enter the Source SharePoint site URL first (press 's')",
                    )
                    .to_string(),
                true,
            ));
            return;
        }
        let mode = if self.clone_destructive {
            CloneMode::Destructive
        } else {
            CloneMode::Additive
        };
        let cfg = CloneConfig {
            source_site_url: self.clone_source_url.trim().to_string(),
            target_site_url: target_site.url.clone(),
            libraries_filter: None,
            target_base_folder: self.clone_target_base_folder.clone(),
            include_groups: self.clone_include_groups,
            include_files: self.clone_include_files,
            include_unique_permissions: self.clone_include_unique_perms,
            include_homepage: self.clone_include_homepage,
            overwrite: self.clone_overwrite,
            note: Some(format!(
                "Plan {} desde {}",
                if self.clone_destructive {
                    "DESTRUCTIVO"
                } else {
                    "aditivo"
                },
                self.clone_source_url
            )),
            mode,
            current_actor_upn: if self.user_upn.is_empty() {
                None
            } else {
                Some(self.user_upn.clone())
            },
        };

        let export_label = output_path.display().to_string();
        self.busy_message = None;
        self.clone_plan_state = Some(crate::clone_log::ClonePlanningState::new(
            &cfg,
            Some(export_label.clone()),
        ));
        self.modal = Modal::ClonePlanningProgress;
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let cloner = SiteClonerEngine::new(spo);
            let tx_prog = tx.clone();
            let cb = move |ev| {
                let _ = tx_prog.send(AsyncEvent::ClonePlanProgress(ev));
            };
            match cloner.plan_clone_with_progress(&cfg, Some(&cb)).await {
                Ok(q) => {
                    let _ = tx.send(AsyncEvent::ClonePlanProgress(
                        crate::clone_log::ClonePlanProgressEvent::PhaseStarted {
                            key: "export",
                            detail_es: format!("Escribiendo plan JSON en '{}'...", export_label),
                            detail_en: format!("Writing JSON plan to '{}'...", export_label),
                            ops_total: q.len(),
                            destructive_total: q.destructive_ops_count(),
                        },
                    ));
                    let plan = crate::clone_plan::ClonePlanFile::from_queue(
                        cfg.source_site_url,
                        cfg.target_site_url,
                        cfg.mode,
                        cfg.note,
                        &q,
                    );
                    let total_ops = plan.summary.total_ops;
                    let destructive_ops = plan.summary.destructive_ops;
                    match crate::clone_plan::export_clone_plan_to_file(&output_path, &plan) {
                        Ok(path) => {
                            let _ = tx.send(AsyncEvent::ClonePlanExported {
                                path,
                                total_ops,
                                destructive_ops,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::Error(e.to_string()));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_apply_staging(&mut self, note: Option<String>) {
        let Some(ref site) = self.current_site else {
            return;
        };
        if self.staging.is_empty() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "No hay cambios pendientes en Staging",
                        "No pending changes in Staging",
                    )
                    .to_string(),
                true,
            ));
            return;
        }

        let queue_clone = self.staging.clone();
        let actor = if self.user_upn.is_empty() {
            "tui-user".to_string()
        } else {
            self.user_upn.clone()
        };
        let site_url = site.url.clone();
        let site_title = site.title.clone();
        let source = self.last_staging_source.clone();
        let is_clone = source.starts_with("SITE_CLONE:");
        let lang = self.lang;

        let spo = self.spo.clone();
        let db = self.db.clone();
        let tx = self.tx_sender.clone();

        if is_clone {
            let source_url = source.strip_prefix("SITE_CLONE:").unwrap_or("").to_string();
            let exec_state = CloneExecutionState::new(
                source_url,
                site_url.clone(),
                site_title.clone(),
                actor.clone(),
                note.clone(),
                &queue_clone.ops,
                lang,
            );
            self.clone_exec = Some(exec_state);
            self.modal = Modal::CloneExecutionLog;
            self.busy_message = None;
            self.status_toast = None;
            self.scroll.modal_clone_log.set(0);

            tokio::spawn(async move {
                let executor = TransactionExecutor::new(spo, db);
                let tx_prog = tx.clone();
                let progress_cb = move |ev: ExecutionProgressEvent| {
                    let _ = tx_prog.send(AsyncEvent::CloneExecProgress(ev));
                };
                match executor
                    .apply_queue_with_progress(
                        &queue_clone,
                        &actor,
                        &site_url,
                        &site_title,
                        &source,
                        note.as_deref(),
                        false,
                        true,
                        lang,
                        Some(&progress_cb),
                    )
                    .await
                {
                    Ok(report) => {
                        let _ = tx.send(AsyncEvent::CloneExecFinished { report });
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::CloneExecFailed(e.to_string()));
                    }
                }
            });
            return;
        }

        self.busy_message = Some(match lang {
            Lang::Es => format!(
                "Aplicando {} operación(es) en SharePoint y registrando transacción en SQLite...",
                queue_clone.len()
            ),
            Lang::En => format!(
                "Applying {} operation(s) in SharePoint and recording transaction in SQLite...",
                queue_clone.len()
            ),
        });

        tokio::spawn(async move {
            let executor = TransactionExecutor::new(spo, db);
            match executor
                .apply_queue(
                    &queue_clone,
                    &actor,
                    &site_url,
                    &site_title,
                    &source,
                    note.as_deref(),
                    false,
                )
                .await
            {
                Ok(report) => {
                    let _ = tx.send(AsyncEvent::StagingApplied { report });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_revert_transaction(&mut self, tx_id: i64, only_op_id: Option<i64>) {
        let lang = self.lang;
        self.busy_message = Some(match lang {
            Lang::Es => format!(
                "Revirtiendo (Rollback) transacción #{} contra SharePoint Online...",
                tx_id
            ),
            Lang::En => format!(
                "Reverting (Rollback) transaction #{} against SharePoint Online...",
                tx_id
            ),
        });
        let spo = self.spo.clone();
        let db = self.db.clone();
        let tx = self.tx_sender.clone();

        tokio::spawn(async move {
            let executor = TransactionExecutor::new(spo, db);
            match executor.revert_transaction(tx_id, only_op_id, false).await {
                Ok((updated_tx, ops)) => {
                    let reverted_cnt = ops.iter().filter(|o| o.status == "REVERTED").count();
                    let _ = tx.send(AsyncEvent::TransactionReverted {
                        tx: updated_tx,
                        message: match lang {
                            Lang::Es => format!(
                                "Rollback completado: {} operación(es) revertida(s) en transacción #{}",
                                reverted_cnt, tx_id
                            ),
                            Lang::En => format!(
                                "Rollback complete: {} operation(s) reverted in transaction #{}",
                                reverted_cnt, tx_id
                            ),
                        },
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_load_storage_metrics(
        &mut self,
        library: Option<String>,
        relative_path: Option<String>,
        select_entry_name: Option<String>,
    ) {
        let Some(site) = self.current_site.clone() else {
            return;
        };
        self.busy_message = Some(
            self.lang
                .tr(
                    "Calculando métricas de almacenamiento del sitio...",
                    "Loading site storage metrics...",
                )
                .to_string(),
        );
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();
        tokio::spawn(async move {
            match spo
                .get_site_storage_metrics(&site.url, library.as_deref(), relative_path.as_deref())
                .await
            {
                Ok(metrics) => {
                    let _ = tx.send(AsyncEvent::StorageMetricsLoaded {
                        metrics,
                        select_entry_name,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_check_user_permissions(
        &mut self,
        user_identifier: String,
        library: Option<String>,
        relative_path: Option<String>,
    ) {
        let Some(site) = self.current_site.clone() else {
            return;
        };
        let include_folders = self.info_perm_include_folders;
        let include_inherited = self.info_perm_include_inherited;
        self.info_perm_user_query = user_identifier.clone();
        self.busy_message = Some(
            match (self.lang, include_folders || include_inherited) {
                (Lang::Es, true) => format!(
                    "Comprobando permisos efectivos y carpetas accesibles de '{}'...",
                    user_identifier
                ),
                (Lang::En, true) => format!(
                    "Checking effective permissions and accessible folders for '{}'...",
                    user_identifier
                ),
                (Lang::Es, false) => format!(
                    "Comprobando permisos efectivos de '{}'...",
                    user_identifier
                ),
                (Lang::En, false) => format!(
                    "Checking effective permissions for '{}'...",
                    user_identifier
                ),
            },
        );
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();
        tokio::spawn(async move {
            match spo
                .check_user_permissions_with_folders(
                    &site.url,
                    &user_identifier,
                    library.as_deref(),
                    relative_path.as_deref(),
                    include_folders,
                    include_inherited,
                    None,
                )
                .await
            {
                Ok(report) => {
                    let _ = tx.send(AsyncEvent::UserPermissionsChecked(report));
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_send_access_email(
        &mut self,
        to: String,
        cc: String,
        subject: String,
        method: crate::access_email::EmailSendMethod,
    ) {
        let Some(ref report) = self.info_perm_report else {
            return;
        };
        let draft = match crate::access_email::build_access_email_draft(
            report,
            self.lang,
            Some(&to),
            Some(&cc),
            Some(&subject),
        ) {
            Ok(d) => d,
            Err(e) => {
                self.status_toast = Some((format!("✗ {}", e), true));
                return;
            }
        };
        let site_url = report.site_url.clone();
        self.busy_message = Some(match self.lang {
            Lang::Es => format!("Enviando correo de accesos a {}...", draft.to.join(", ")),
            Lang::En => format!("Sending access email to {}...", draft.to.join(", ")),
        });
        let graph = self.graph.clone();
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();
        tokio::spawn(async move {
            match crate::access_email::send_access_email(&graph, &spo, &site_url, &draft, method)
                .await
            {
                Ok(res) => {
                    let _ = tx.send(AsyncEvent::AccessEmailSent {
                        to: res.to.join(", "),
                        method_used: res.method_used,
                        fallback_note: res.fallback_note,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn info_storage_navigate_up(&mut self) -> bool {
        let Some(lib) = self.info_storage_library.clone() else {
            return false;
        };
        let trimmed = self.info_storage_path.trim_matches('/').to_string();
        if trimmed.is_empty() {
            // Return from library root to site root, re-selecting the library
            self.trigger_load_storage_metrics(None, None, Some(lib));
        } else if let Some((parent, child)) = trimmed.rsplit_once('/') {
            self.trigger_load_storage_metrics(
                Some(lib),
                Some(parent.to_string()),
                Some(child.to_string()),
            );
        } else {
            // Return to library root, re-selecting the top-level folder
            self.trigger_load_storage_metrics(Some(lib), None, Some(trimmed));
        }
        true
    }

    pub fn trigger_load_recycle_bin(&mut self) {
        let Some(site) = self.current_site.clone() else {
            return;
        };
        self.busy_message = Some(
            self.lang
                .tr(
                    "Cargando elementos de la papelera de reciclaje...",
                    "Loading Recycle Bin items...",
                )
                .to_string(),
        );
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();
        tokio::spawn(async move {
            match spo.get_recycle_bin_items(&site.url).await {
                Ok(report) => {
                    let _ = tx.send(AsyncEvent::RecycleBinLoaded(report));
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_restore_recycle_bin_items(&mut self, items: Vec<RecycleBinItem>) {
        let Some(site) = self.current_site.clone() else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let count = items.len();
        self.busy_message = Some(match self.lang {
            Lang::Es => format!(
                "Restaurando {} elemento(s) de la papelera de reciclaje...",
                count
            ),
            Lang::En => format!("Restoring {} item(s) from the Recycle Bin...", count),
        });
        let spo = self.spo.clone();
        let tx = self.tx_sender.clone();
        tokio::spawn(async move {
            let mut restored_count = 0usize;
            let mut failed = Vec::new();
            for item in items {
                match spo.restore_recycle_bin_item(&site.url, &item.id).await {
                    Ok(()) => restored_count += 1,
                    Err(e) => failed.push((item.leaf_name, e.to_string())),
                }
            }
            let _ = tx.send(AsyncEvent::RecycleBinItemsRestored {
                restored_count,
                failed,
            });
        });
    }
}
