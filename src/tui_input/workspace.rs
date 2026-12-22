use super::site_info::handle_tab_site_info_keys;
use crate::app::{
    App, InfoSection, Modal, PaneFocus, Screen, SyncMenuScope, TextInputKind, WorkspaceTab,
};
use crate::i18n::Lang;
use crate::models::StagingOp;
use crossterm::event::{KeyCode, KeyEvent};
use std::collections::HashSet;

pub(super) fn handle_workspace_keys(app: &mut App, key: KeyEvent) {
    // Global Workspace navigation keys
    match key.code {
        KeyCode::Backspace => {
            if app.tab == WorkspaceTab::LibrariesAndFolders && app.navigate_up_folder() {
                return;
            }
            if app.tab == WorkspaceTab::SiteInfo
                && app.info_section == InfoSection::StorageMetrics
                && app.info_storage_navigate_up()
            {
                return;
            }
            app.screen = Screen::SiteSelector;
            return;
        }
        KeyCode::Esc => {
            app.screen = Screen::SiteSelector;
            return;
        }
        KeyCode::Char('q') => {
            app.should_quit = true;
            return;
        }
        KeyCode::Char('1') | KeyCode::F(1) => {
            app.tab = WorkspaceTab::GroupsAndUsers;
            app.focus = PaneFocus::Left;
            return;
        }
        KeyCode::Char('2') | KeyCode::F(2) => {
            app.tab = WorkspaceTab::LibrariesAndFolders;
            app.focus = PaneFocus::Left;
            return;
        }
        KeyCode::Char('3') | KeyCode::F(3) => {
            app.tab = WorkspaceTab::CloneSite;
            return;
        }
        KeyCode::Char('4') | KeyCode::F(4) => {
            app.tab = WorkspaceTab::SiteInfo;
            app.focus = PaneFocus::Left;
            if app.info_section == InfoSection::StorageMetrics
                && app.info_storage_metrics.is_none()
            {
                app.trigger_load_storage_metrics(None, None, None);
            } else if app.info_section == InfoSection::RecycleBin
                && app.info_recycle_bin.is_none()
            {
                app.trigger_load_recycle_bin();
            }
            return;
        }
        KeyCode::Char('5') | KeyCode::F(5) | KeyCode::Char('H') | KeyCode::Char('C') => {
            app.tab = WorkspaceTab::StagingAndHistory;
            app.refresh_transactions_from_db();
            return;
        }
        KeyCode::Char('A') => {
            if app.staging.is_empty() {
                app.status_toast = Some((
                    app.lang
                        .tr(
                            "No hay cambios pendientes en la cola de Staging para aplicar",
                            "No pending changes in Staging queue to apply",
                        )
                        .to_string(),
                    true,
                ));
            } else {
                app.modal = Modal::ConfirmApplyStaging {
                    note: String::new(),
                };
            }
            return;
        }
        KeyCode::Char('O') => {
            app.open_sync_menu(SyncMenuScope::SiteAndLibraries);
            return;
        }
        KeyCode::Tab | KeyCode::Left | KeyCode::Right | KeyCode::Char('h') | KeyCode::Char('l') => {
            app.focus = match app.focus {
                PaneFocus::Left => PaneFocus::Right,
                PaneFocus::Right => PaneFocus::Left,
            };
            return;
        }
        _ => {}
    }

    match app.tab {
        WorkspaceTab::GroupsAndUsers => handle_tab_groups_keys(app, key),
        WorkspaceTab::LibrariesAndFolders => handle_tab_folders_keys(app, key),
        WorkspaceTab::CloneSite => handle_tab_clone_keys(app, key),
        WorkspaceTab::StagingAndHistory => handle_tab_staging_history_keys(app, key),
        WorkspaceTab::SiteInfo => handle_tab_site_info_keys(app, key),
    }
}

fn handle_tab_groups_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Down
        | KeyCode::Char('j')
        | KeyCode::Up
        | KeyCode::Char('k')
        | KeyCode::PageDown
        | KeyCode::PageUp
        | KeyCode::Home
        | KeyCode::End => match app.focus {
            PaneFocus::Left => {
                if !app.groups.is_empty() {
                    let next = super::move_list_index(app.selected_group_idx, app.groups.len(), key.code);
                    if next != app.selected_group_idx {
                        app.selected_group_idx = next;
                        if let Some(grp_id) = app.selected_group().map(|g| g.id) {
                            app.trigger_load_group_members(grp_id);
                        }
                    }
                }
            }
            PaneFocus::Right => {
                if !app.group_members.is_empty() {
                    app.selected_member_idx =
                        super::move_list_index(app.selected_member_idx, app.group_members.len(), key.code);
                }
            }
        },
        KeyCode::Char('a') => {
            if let Some(grp) = app.selected_group() {
                app.modal = Modal::AddUserToGroup {
                    group_id: grp.id,
                    group_title: grp.title.clone(),
                    query: String::new(),
                    results: Vec::new(),
                    selected_idx: 0,
                    marked_identifiers: HashSet::new(),
                    searching: false,
                };
            }
        }
        KeyCode::Char('d') | KeyCode::Delete | KeyCode::Char('x') => {
            let Some(ref site) = app.current_site else {
                return;
            };
            let Some(grp) = app.selected_group().cloned() else {
                return;
            };
            if app.focus == PaneFocus::Left {
                if grp.kind != crate::models::GroupKind::Custom {
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "No se puede borrar '{}' ({}): solo se pueden eliminar grupos custom.",
                                grp.title,
                                grp.kind.badge()
                            ),
                            Lang::En => format!(
                                "Cannot delete '{}' ({}): only custom groups can be deleted.",
                                grp.title,
                                grp.kind.badge()
                            ),
                        },
                        true,
                    ));
                    return;
                }
                app.modal = Modal::ConfirmDeleteGroup {
                    site_url: site.url.clone(),
                    group_id: grp.id,
                    group_title: grp.title.clone(),
                };
                return;
            }
            if let Some(member) = app.group_members.get(app.selected_member_idx).cloned() {
                let ident = member.clean_identifier();
                if grp.id == crate::models::SITE_COLLECTION_ADMINS_GROUP_ID {
                    app.staging.push(StagingOp::SetSiteAdmin {
                        site_url: site.url.clone(),
                        user_identifier: ident,
                        user_display_name: member.title.clone(),
                        is_site_admin: false,
                    });
                } else {
                    app.staging.push(StagingOp::RemoveUserFromGroup {
                        site_url: site.url.clone(),
                        group_id: grp.id,
                        group_title: grp.title.clone(),
                        user_id: Some(member.id),
                        user_identifier: ident,
                        user_display_name: member.title.clone(),
                    });
                }
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "Encolada baja de '{}' en '{}'. Pulsa 'A' para Aplicar.",
                            member.title, grp.title
                        ),
                        Lang::En => format!(
                            "Queued removal of '{}' from '{}'. Press 'A' to Apply.",
                            member.title, grp.title
                        ),
                    },
                    false,
                ));
            }
        }
        KeyCode::Char('g') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Crear Nuevo Grupo de SharePoint",
                        "Create New SharePoint Group",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Nombre del nuevo grupo de SharePoint a crear en el sitio:",
                        "Name of the new SharePoint group to create on the site:",
                    )
                    .to_string(),
                value: String::new(),
                kind: TextInputKind::CreateSharePointGroup,
            };
        }
        KeyCode::Char('p') => {
            app.open_manage_group_site_roles_modal();
        }
        KeyCode::Char(' ') if app.focus == PaneFocus::Left => {
            if let Some(grp_id) = app.selected_group().map(|g| g.id) {
                if !app.marked_group_ids.remove(&grp_id) {
                    app.marked_group_ids.insert(grp_id);
                }
            }
        }
        KeyCode::Char('e') => {
            let Some(ref site) = app.current_site else {
                return;
            };
            let marked_count = app
                .groups
                .iter()
                .filter(|g| app.marked_group_ids.contains(&g.id))
                .count();
            let single_title = if marked_count == 0 {
                app.selected_group().map(|g| g.title.as_str())
            } else {
                None
            };
            let default_path =
                crate::group_export::default_export_filename(&site.url, single_title);
            let prompt = if marked_count > 0 {
                match app.lang {
                    Lang::Es => format!(
                        "Exportar miembros de {} grupo(s) marcado(s) a CSV o JSON (.csv / .json):",
                        marked_count
                    ),
                    Lang::En => format!(
                        "Export members of {} marked group(s) to CSV or JSON (.csv / .json):",
                        marked_count
                    ),
                }
            } else if let Some(grp) = app.selected_group() {
                match app.lang {
                    Lang::Es => format!(
                        "Exportar miembros de '{}' a CSV o JSON (.csv / .json):",
                        grp.title
                    ),
                    Lang::En => format!(
                        "Export members of '{}' to CSV or JSON (.csv / .json):",
                        grp.title
                    ),
                }
            } else {
                return;
            };
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr("Exportar Usuarios de Grupo(s)", "Export Group Members")
                    .to_string(),
                prompt,
                value: default_path,
                kind: TextInputKind::ExportGroupMembersFilePath { all_groups: false },
            };
        }
        KeyCode::Char('E') => {
            let Some(ref site) = app.current_site else {
                return;
            };
            if app.groups.is_empty() {
                return;
            }
            let default_path = crate::group_export::default_export_filename(&site.url, None);
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Exportar Usuarios de Todos los Grupos",
                        "Export All Site Group Members",
                    )
                    .to_string(),
                prompt: match app.lang {
                    Lang::Es => format!(
                        "Exportar miembros de los {} grupos del sitio (incl. [SCA]) a CSV o JSON (.csv / .json):",
                        app.groups.len()
                    ),
                    Lang::En => format!(
                        "Export members of all {} site groups (incl. [SCA]) to CSV or JSON (.csv / .json):",
                        app.groups.len()
                    ),
                },
                value: default_path,
                kind: TextInputKind::ExportGroupMembersFilePath { all_groups: true },
            };
        }
        KeyCode::Char('r') => {
            if let Some(site_url) = app.current_site.as_ref().map(|s| s.url.clone()) {
                app.trigger_reload_workspace(&site_url);
            }
        }
        _ => {}
    }
}

fn handle_tab_folders_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Down
        | KeyCode::Char('j')
        | KeyCode::Up
        | KeyCode::Char('k')
        | KeyCode::PageDown
        | KeyCode::PageUp
        | KeyCode::Home
        | KeyCode::End => match app.focus {
            PaneFocus::Left => {
                if !app.libraries.is_empty() {
                    let next =
                        super::move_list_index(app.selected_library_idx, app.libraries.len(), key.code);
                    if next != app.selected_library_idx {
                        app.selected_library_idx = next;
                        app.current_folder_path.clear();
                        app.folder_ancestors.clear();
                        if let Some(lib_title) = app.selected_library().map(|l| l.title.clone()) {
                            app.trigger_load_library_folders(lib_title, None, None);
                        }
                    }
                }
            }
            PaneFocus::Right => {
                let total = app.folder_list_row_count();
                if total > 0 {
                    app.selected_folder_idx =
                        super::move_list_index(app.selected_folder_idx, total, key.code);
                }
            }
        },
        KeyCode::Enter => match app.focus {
            PaneFocus::Left => {
                app.focus = PaneFocus::Right;
            }
            PaneFocus::Right => {
                app.navigate_into_selected_folder();
            }
        },
        KeyCode::Char('u') => {
            app.navigate_up_folder();
        }
        KeyCode::Char('n') => {
            let lib_title = app
                .selected_library()
                .map(|l| l.title.as_str())
                .unwrap_or("Documents");
            let current_loc = if app.current_folder_path.is_empty() {
                lib_title.to_string()
            } else {
                format!("{}/{}", lib_title, app.current_folder_path)
            };
            app.modal = Modal::TextInput {
                title: match app.lang {
                    Lang::Es => format!("Crear Nueva Carpeta en '{}'", current_loc),
                    Lang::En => format!("Create New Folder in '{}'", current_loc),
                },
                prompt: app
                    .lang
                    .tr(
                        "Nombre o subruta (relativa al nivel actual; empieza con '/' para raíz):",
                        "Name or subpath (relative to current level; start with '/' for root):",
                    )
                    .to_string(),
                value: String::new(),
                kind: TextInputKind::CreateFolderRelativePath,
            };
        }
        KeyCode::Char('b') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Crear Nueva Biblioteca de Documentos",
                        "Create New Document Library",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Título de la nueva Biblioteca de Documentos:",
                        "Title of the new Document Library:",
                    )
                    .to_string(),
                value: String::new(),
                kind: TextInputKind::CreateDocumentLibrary,
            };
        }
        KeyCode::Char('D') => {
            let Some(lib) = app.selected_library().cloned() else {
                app.status_toast = Some((
                    app.lang
                        .tr(
                            "Selecciona primero una biblioteca para eliminarla",
                            "Select a library first to delete it",
                        )
                        .to_string(),
                    true,
                ));
                return;
            };
            if lib.is_default_documents {
                app.status_toast = Some((
                    app.lang
                        .tr(
                            "Protegido: no se puede eliminar la biblioteca predeterminada",
                            "Protected: cannot delete the default Documents library",
                        )
                        .to_string(),
                    true,
                ));
                return;
            }
            if let Some(site) = app.selected_site() {
                app.modal = Modal::ConfirmDeleteLibrary {
                    site_url: site.url.clone(),
                    library_id: lib.id,
                    library_title: lib.title,
                    item_count: lib.item_count.max(0) as u64,
                };
            }
        }
        KeyCode::Char('o') => {
            app.open_sync_menu(SyncMenuScope::SelectedLibrary);
        }
        KeyCode::Char('p') | KeyCode::Char('d') | KeyCode::Delete => {
            app.open_manage_folder_permissions_modal();
        }
        KeyCode::Char('P') => {
            let Some((
                lib_title,
                rel_path,
                target_has_unique_roles,
                target_current_roles,
                inheritance,
            )) = app.target_folder_context()
            else {
                app.status_toast = Some((
                    app.lang
                        .tr(
                            "Selecciona o crea primero una carpeta para asignarle permisos",
                            "Select or create a folder first to grant permissions",
                        )
                        .to_string(),
                    true,
                ));
                return;
            };
            app.open_grant_folder_permission_modal(
                lib_title,
                rel_path,
                target_has_unique_roles,
                target_current_roles,
                inheritance,
            );
        }
        KeyCode::Char('x') => {
            let Some((lib_title, rel_path, target_has_unique_roles, _, inheritance)) =
                app.target_folder_context()
            else {
                app.status_toast = Some((
                    app.lang
                        .tr(
                            "Selecciona primero una carpeta para restaurar su herencia",
                            "Select a folder first to restore its inheritance",
                        )
                        .to_string(),
                    true,
                ));
                return;
            };
            if !target_has_unique_roles {
                app.status_toast = Some((
                    if rel_path.is_empty() {
                        match app.lang {
                            Lang::Es => format!(
                                "La biblioteca '{}' ya hereda permisos de {}",
                                lib_title, inheritance.inherited_from_label
                            ),
                            Lang::En => format!(
                                "Library '{}' already inherits permissions from {}",
                                lib_title, inheritance.inherited_from_label
                            ),
                        }
                    } else {
                        match app.lang {
                            Lang::Es => format!(
                                "La carpeta '{}' ya hereda permisos de {}",
                                rel_path, inheritance.inherited_from_label
                            ),
                            Lang::En => format!(
                                "Folder '{}' already inherits permissions from {}",
                                rel_path, inheritance.inherited_from_label
                            ),
                        }
                    },
                    false,
                ));
                return;
            }
            app.modal = Modal::ConfirmResetFolderInheritance {
                library_title: lib_title,
                relative_folder_path: rel_path,
                inheritance,
            };
        }
        KeyCode::Char('i') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Importar Matriz de Carpetas y Permisos (CSV / JSON)",
                        "Import Folders & Permissions Matrix (CSV / JSON)",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Ruta del archivo externo (.csv o .json):",
                        "Path to external file (.csv or .json):",
                    )
                    .to_string(),
                value: "./examples/sample-permissions.csv".to_string(),
                kind: TextInputKind::ImportMatrixFilePath,
            };
        }
        KeyCode::Char('e') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Exportar Matriz de Permisos Únicos (CSV / JSON)",
                        "Export Unique Permissions Matrix (CSV / JSON)",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Ruta del archivo de salida (.csv o .json):",
                        "Output file path (.csv or .json):",
                    )
                    .to_string(),
                value: "./exported-permissions.json".to_string(),
                kind: TextInputKind::ExportMatrixFilePath,
            };
        }
        KeyCode::Char('r') => {
            if let Some(lib_title) = app.selected_library().map(|l| l.title.clone()) {
                let sub = if app.current_folder_path.is_empty() {
                    None
                } else {
                    Some(app.current_folder_path.clone())
                };
                app.trigger_load_library_folders(lib_title, sub, None);
            }
        }
        _ => {}
    }
}

fn handle_tab_clone_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => {
            app.clone_selected_option = (app.clone_selected_option + 1) % 6;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.clone_selected_option = app.clone_selected_option.checked_sub(1).unwrap_or(5);
        }
        KeyCode::Char(' ') => match app.clone_selected_option {
            0 => app.clone_include_groups = !app.clone_include_groups,
            1 => app.clone_include_files = !app.clone_include_files,
            2 => app.clone_include_unique_perms = !app.clone_include_unique_perms,
            3 => app.clone_include_homepage = !app.clone_include_homepage,
            4 => app.clone_overwrite = !app.clone_overwrite,
            5 => app.clone_destructive = !app.clone_destructive,
            _ => {}
        },
        KeyCode::Char('s') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Sitio SharePoint Origen para Clonado",
                        "Source SharePoint Site for Cloning",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "URL del sitio SharePoint Origen desde el que copiar grupos, datos y permisos:",
                        "URL of the Source SharePoint site to copy groups, data and permissions from:",
                    )
                    .to_string(),
                value: app.clone_source_url.clone(),
                kind: TextInputKind::SetCloneSourceUrl,
            };
        }
        KeyCode::Enter => {
            if app.clone_destructive {
                if app.clone_source_url.trim().is_empty() {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "Indica primero la URL del sitio SharePoint Origen (pulsa 's')",
                                "Enter the Source SharePoint site URL first (press 's')",
                            )
                            .to_string(),
                        true,
                    ));
                    return;
                }
                let target_url = app
                    .current_site
                    .as_ref()
                    .map(|s| s.url.clone())
                    .unwrap_or_default();
                app.modal = Modal::ConfirmDestructiveClone {
                    source_url: app.clone_source_url.trim().to_string(),
                    target_url,
                    typed_confirm: String::new(),
                };
            } else {
                app.trigger_plan_clone();
            }
        }
        KeyCode::Char('L') if app.clone_exec.is_some() => {
            app.modal = Modal::CloneExecutionLog;
        }
        KeyCode::Char('e') => {
            let has_staged_plan = !app.staging.is_empty()
                && (app.last_staging_source.starts_with("SITE_CLONE:")
                    || app.last_staging_source.starts_with("CLONE_PLAN:")
                    || app.clone_source_url.trim().is_empty());
            if app.clone_source_url.trim().is_empty() && !has_staged_plan {
                app.status_toast = Some((
                    app.lang
                        .tr(
                            "Indica primero la URL del sitio Origen ('s') o ten operaciones en Staging",
                            "Enter the Source site URL ('s') first or have operations in Staging",
                        )
                        .to_string(),
                    true,
                ));
                return;
            }
            let default_name = format!(
                "exported-clone-plan-{}.json",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            );
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Exportar Plan de Clonado (.json)",
                        "Export Clone Plan (.json)",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Ruta del fichero JSON donde guardar el plan de clonado completo:",
                        "JSON file path to save the full clone plan:",
                    )
                    .to_string(),
                value: default_name,
                kind: TextInputKind::ExportClonePlanPath,
            };
        }
        KeyCode::Char('i') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Importar Plan de Clonado (.json)",
                        "Import Clone Plan (.json)",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Ruta del fichero clone-plan.json a validar y cargar en Staging:",
                        "Path to the clone-plan.json file to validate and load into Staging:",
                    )
                    .to_string(),
                value: String::new(),
                kind: TextInputKind::ImportClonePlanPath,
            };
        }
        _ => {}
    }
}

fn handle_tab_staging_history_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => match app.focus {
            PaneFocus::Left => {
                if !app.staging.is_empty() {
                    app.selected_staging_idx =
                        (app.selected_staging_idx + 1) % app.staging.len();
                }
            }
            PaneFocus::Right => {
                if !app.transactions.is_empty() {
                    app.selected_tx_idx = (app.selected_tx_idx + 1) % app.transactions.len();
                    if let Some(tx) = app.transactions.get(app.selected_tx_idx) {
                        app.selected_tx_ops = app
                            .db
                            .get_transaction_operations(tx.id)
                            .unwrap_or_default();
                        app.selected_tx_op_idx = 0;
                    }
                }
            }
        },
        KeyCode::Up | KeyCode::Char('k') => match app.focus {
            PaneFocus::Left => {
                if !app.staging.is_empty() {
                    app.selected_staging_idx = app
                        .selected_staging_idx
                        .checked_sub(1)
                        .unwrap_or(app.staging.len() - 1);
                }
            }
            PaneFocus::Right => {
                if !app.transactions.is_empty() {
                    app.selected_tx_idx = app
                        .selected_tx_idx
                        .checked_sub(1)
                        .unwrap_or(app.transactions.len() - 1);
                    if let Some(tx) = app.transactions.get(app.selected_tx_idx) {
                        app.selected_tx_ops = app
                            .db
                            .get_transaction_operations(tx.id)
                            .unwrap_or_default();
                        app.selected_tx_op_idx = 0;
                    }
                }
            }
        },
        KeyCode::PageDown | KeyCode::Char('J') => {
            if app.focus == PaneFocus::Right && !app.selected_tx_ops.is_empty() {
                app.selected_tx_op_idx =
                    (app.selected_tx_op_idx + 1).min(app.selected_tx_ops.len() - 1);
            } else if app.focus == PaneFocus::Left && !app.staging.is_empty() {
                app.selected_staging_idx =
                    (app.selected_staging_idx + 10).min(app.staging.len() - 1);
            }
        }
        KeyCode::PageUp | KeyCode::Char('K') => {
            if app.focus == PaneFocus::Right && !app.selected_tx_ops.is_empty() {
                app.selected_tx_op_idx = app.selected_tx_op_idx.saturating_sub(1);
            } else if app.focus == PaneFocus::Left && !app.staging.is_empty() {
                app.selected_staging_idx = app.selected_staging_idx.saturating_sub(10);
            }
        }
        KeyCode::Char('d') | KeyCode::Delete => {
            if app.focus == PaneFocus::Left && !app.staging.is_empty() {
                app.staging.remove_at(app.selected_staging_idx);
                if app.selected_staging_idx >= app.staging.len() && !app.staging.is_empty() {
                    app.selected_staging_idx = app.staging.len() - 1;
                }
            }
        }
        KeyCode::Char('X') => {
            app.staging.clear();
            app.selected_staging_idx = 0;
            app.last_staging_source = "TUI".to_string();
            app.status_toast = Some((
                app.lang
                    .tr("Cola de Staging vaciada", "Staging queue cleared")
                    .to_string(),
                false,
            ));
        }
        KeyCode::Char('L') if app.clone_exec.is_some() => {
            app.modal = Modal::CloneExecutionLog;
        }
        KeyCode::Char('R') => {
            if let Some(tx) = app.transactions.get(app.selected_tx_idx) {
                app.modal = Modal::ConfirmRevertTransaction {
                    tx_id: tx.id,
                    only_op_id: None,
                    summary: tx.summary.clone(),
                };
            }
        }
        KeyCode::Char('r') => {
            if let Some(tx) = app.transactions.get(app.selected_tx_idx) {
                if let Some(op) = app.selected_tx_ops.get(app.selected_tx_op_idx) {
                    app.modal = Modal::ConfirmRevertTransaction {
                        tx_id: tx.id,
                        only_op_id: Some(op.id),
                        summary: op.target_label.clone(),
                    };
                }
            }
        }
        _ => {}
    }
}


pub(super) fn queue_reset_folder_inheritance(
    app: &mut App,
    library_title: String,
    relative_folder_path: String,
) {
    if let Some(ref site) = app.current_site {
        let is_library_root = relative_folder_path.trim_matches('/').is_empty();
        let target_label = if is_library_root {
            library_title.clone()
        } else {
            relative_folder_path.clone()
        };
        if is_library_root {
            app.staging.push(StagingOp::ResetLibraryInheritance {
                site_url: site.url.clone(),
                library_title,
            });
        } else {
            app.staging.push(StagingOp::ResetFolderInheritance {
                site_url: site.url.clone(),
                library_title,
                relative_folder_path: relative_folder_path.clone(),
            });
        }
        app.status_toast = Some((
            match app.lang {
                Lang::Es => format!(
                    "✓ Encolada restauración de herencia en '{}'. Pulsa 'A' para Aplicar.",
                    target_label
                ),
                Lang::En => format!(
                    "✓ Queued inheritance reset on '{}'. Press 'A' to Apply.",
                    target_label
                ),
            },
            false,
        ));
    }
}

