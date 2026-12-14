use crate::app::{
    App, FolderAccessStatus, FolderAddGroupPicker, InfoSection, Modal, PaneFocus,
    RecycleBinSortBy, RecycleBinStageFilter, RecycleBinTypeFilter, RoleEditField, Screen,
    SyncMenuScope, TextInputKind, WorkspaceTab, STANDARD_ROLES,
};
use crate::i18n::Lang;
use crate::models::{analyze_permission_change_impact, CloneMode, StagingOp};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashSet;

pub fn handle_key_event(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    // 1. Handle active modal first
    if !matches!(app.modal, Modal::None) {
        handle_modal_key(app, key);
        return;
    }

    if key.code == KeyCode::Char('?') {
        app.modal = Modal::Help;
        return;
    }

    match app.screen {
        Screen::Auth => match key.code {
            KeyCode::Esc => app.should_quit = true,
            KeyCode::Enter => app.trigger_browser_login(),
            KeyCode::F(2) => app.trigger_device_code_login(),
            KeyCode::Char('d') | KeyCode::Char('D')
                if key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                app.trigger_device_code_login();
            }
            KeyCode::Backspace => {
                app.login_email_input.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                app.login_email_input.push(c);
            }
            _ => {}
        },
        Screen::SiteSelector => handle_site_selector_keys(app, key),
        Screen::SiteWorkspace => handle_workspace_keys(app, key),
    }
}

fn move_list_index(current: usize, len: usize, code: KeyCode) -> usize {
    if len == 0 {
        return 0;
    }
    match code {
        KeyCode::Down | KeyCode::Char('j') => (current + 1) % len,
        KeyCode::Up | KeyCode::Char('k') => current.checked_sub(1).unwrap_or(len - 1),
        KeyCode::PageDown => (current + 10).min(len - 1),
        KeyCode::PageUp => current.saturating_sub(10),
        KeyCode::Home => 0,
        KeyCode::End => len - 1,
        _ => current,
    }
}

fn handle_site_selector_keys(app: &mut App, key: KeyEvent) {
    let total = app.filtered_sites().len();
    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Down
        | KeyCode::Char('j')
        | KeyCode::Up
        | KeyCode::Char('k')
        | KeyCode::PageDown
        | KeyCode::PageUp
        | KeyCode::Home
        | KeyCode::End => {
            if total > 0 {
                app.selected_site_idx = move_list_index(app.selected_site_idx, total, key.code);
            }
        }
        KeyCode::Enter => {
            if let Some(site) = app.selected_site() {
                app.enter_site_workspace(site);
            }
        }
        KeyCode::Char('/') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr("Filtrar Sitios Localmente", "Filter Sites Locally")
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Escribe parte del título, URL o rol (deja vacío para mostrar todos):",
                        "Type part of the title, URL or role (leave empty to show all):",
                    )
                    .to_string(),
                value: app.site_filter.clone(),
                kind: TextInputKind::FilterSitesLocal,
            };
        }
        KeyCode::Char('s') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Buscar Sitios en el Tenant M365",
                        "Search Sites in M365 Tenant",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Palabra clave a buscar en SharePoint Search (verifica rol Admin/Owner):",
                        "Keyword to search in SharePoint Search (verifies Admin/Owner role):",
                    )
                    .to_string(),
                value: String::new(),
                kind: TextInputKind::SearchSitesTenant,
            };
        }
        KeyCode::Char('u') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr("Abrir Sitio SharePoint por URL", "Open SharePoint Site by URL")
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Introduce la URL completa del sitio SharePoint:",
                        "Enter the full SharePoint site URL:",
                    )
                    .to_string(),
                value: "https://".to_string(),
                kind: TextInputKind::ManualSiteUrl,
            };
        }
        KeyCode::Char('c') => {
            if let Some(site) = app.selected_site() {
                app.clone_source_url = site.url.clone();
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "✓ Sitio '{}' fijado como Origen para Clonado",
                            site.title
                        ),
                        Lang::En => format!(
                            "✓ Site '{}' set as Clone Source",
                            site.title
                        ),
                    },
                    false,
                ));
            }
        }
        KeyCode::Char('r') => {
            app.trigger_discover_sites(None);
        }
        _ => {}
    }
}

fn handle_workspace_keys(app: &mut App, key: KeyEvent) {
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
                    let next = move_list_index(app.selected_group_idx, app.groups.len(), key.code);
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
                        move_list_index(app.selected_member_idx, app.group_members.len(), key.code);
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
                        move_list_index(app.selected_library_idx, app.libraries.len(), key.code);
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
                        move_list_index(app.selected_folder_idx, total, key.code);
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

fn handle_tab_site_info_keys(app: &mut App, key: KeyEvent) {
    if app.focus == PaneFocus::Left {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                app.info_section = match app.info_section {
                    InfoSection::StorageMetrics => InfoSection::CheckPermissions,
                    InfoSection::CheckPermissions => InfoSection::RecycleBin,
                    InfoSection::RecycleBin => InfoSection::RoleDefinitions,
                    InfoSection::RoleDefinitions => InfoSection::StorageMetrics,
                };
                if app.info_section == InfoSection::StorageMetrics
                    && app.info_storage_metrics.is_none()
                {
                    app.trigger_load_storage_metrics(None, None, None);
                } else if app.info_section == InfoSection::RecycleBin
                    && app.info_recycle_bin.is_none()
                {
                    app.trigger_load_recycle_bin();
                } else if app.info_section == InfoSection::RoleDefinitions
                    && app.site_role_definitions.is_empty()
                {
                    app.trigger_load_role_definitions();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.info_section = match app.info_section {
                    InfoSection::StorageMetrics => InfoSection::RoleDefinitions,
                    InfoSection::CheckPermissions => InfoSection::StorageMetrics,
                    InfoSection::RecycleBin => InfoSection::CheckPermissions,
                    InfoSection::RoleDefinitions => InfoSection::RecycleBin,
                };
                if app.info_section == InfoSection::StorageMetrics
                    && app.info_storage_metrics.is_none()
                {
                    app.trigger_load_storage_metrics(None, None, None);
                } else if app.info_section == InfoSection::RecycleBin
                    && app.info_recycle_bin.is_none()
                {
                    app.trigger_load_recycle_bin();
                } else if app.info_section == InfoSection::RoleDefinitions
                    && app.site_role_definitions.is_empty()
                {
                    app.trigger_load_role_definitions();
                }
            }
            KeyCode::Enter => {
                app.focus = PaneFocus::Right;
                if app.info_section == InfoSection::StorageMetrics
                    && app.info_storage_metrics.is_none()
                {
                    app.trigger_load_storage_metrics(None, None, None);
                } else if app.info_section == InfoSection::CheckPermissions
                    && app.info_perm_report.is_none()
                {
                    app.modal = Modal::CheckUserPermissionsPicker {
                        query: app.info_perm_user_query.clone(),
                        results: Vec::new(),
                        selected_idx: 0,
                        searching: false,
                    };
                } else if app.info_section == InfoSection::RecycleBin
                    && app.info_recycle_bin.is_none()
                {
                    app.trigger_load_recycle_bin();
                } else if app.info_section == InfoSection::RoleDefinitions
                    && app.site_role_definitions.is_empty()
                {
                    app.trigger_load_role_definitions();
                }
            }
            KeyCode::Char('r') if app.info_section == InfoSection::StorageMetrics => {
                app.trigger_load_storage_metrics(
                    app.info_storage_library.clone(),
                    if app.info_storage_path.is_empty() {
                        None
                    } else {
                        Some(app.info_storage_path.clone())
                    },
                    None,
                );
            }
            KeyCode::Char('r') if app.info_section == InfoSection::RecycleBin => {
                app.trigger_load_recycle_bin();
            }
            KeyCode::Char('r') if app.info_section == InfoSection::RoleDefinitions => {
                app.trigger_load_role_definitions();
            }
            _ => {}
        }
        return;
    }

    // Right pane focused
    match app.info_section {
        InfoSection::StorageMetrics => match key.code {
            KeyCode::Down
            | KeyCode::Char('j')
            | KeyCode::Up
            | KeyCode::Char('k')
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                let len = app.info_storage_row_count();
                if len > 0 {
                    app.info_storage_selected_idx =
                        move_list_index(app.info_storage_selected_idx, len, key.code);
                }
            }
            KeyCode::Enter => {
                if app.is_in_storage_sublevel() && app.info_storage_selected_idx == 0 {
                    app.info_storage_navigate_up();
                } else {
                    let entry_idx = app
                        .info_storage_selected_idx
                        .saturating_sub(usize::from(app.is_in_storage_sublevel()));
                    let selected = app
                        .info_storage_metrics
                        .as_ref()
                        .and_then(|m| m.entries.get(entry_idx))
                        .cloned();
                    if let Some(entry) = selected {
                        if entry.is_library {
                            app.trigger_load_storage_metrics(Some(entry.name), None, None);
                        } else if let Some(lib) = app.info_storage_library.clone() {
                            app.trigger_load_storage_metrics(
                                Some(lib),
                                Some(entry.relative_path),
                                None,
                            );
                        }
                    }
                }
            }
            KeyCode::Char('u') => {
                app.info_storage_navigate_up();
            }
            KeyCode::Char('r') => {
                app.trigger_load_storage_metrics(
                    app.info_storage_library.clone(),
                    if app.info_storage_path.is_empty() {
                        None
                    } else {
                        Some(app.info_storage_path.clone())
                    },
                    None,
                );
            }
            _ => {}
        },
        InfoSection::CheckPermissions => match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                app.scroll
                    .info_perms
                    .set(app.scroll.info_perms.get().saturating_add(1));
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.scroll
                    .info_perms
                    .set(app.scroll.info_perms.get().saturating_sub(1));
            }
            KeyCode::PageDown => {
                app.scroll
                    .info_perms
                    .set(app.scroll.info_perms.get().saturating_add(10));
            }
            KeyCode::PageUp => {
                app.scroll
                    .info_perms
                    .set(app.scroll.info_perms.get().saturating_sub(10));
            }
            KeyCode::Home => {
                app.scroll.info_perms.set(0);
            }
            KeyCode::End => {
                app.scroll.info_perms.set(usize::MAX);
            }
            KeyCode::Char('u') | KeyCode::Enter => {
                app.modal = Modal::CheckUserPermissionsPicker {
                    query: app.info_perm_user_query.clone(),
                    results: Vec::new(),
                    selected_idx: 0,
                    searching: false,
                };
            }
            KeyCode::Char('s') => {
                if app.libraries.is_empty() {
                    app.info_perm_scope_library_idx = None;
                } else {
                    app.info_perm_scope_library_idx = match app.info_perm_scope_library_idx {
                        None => Some(0),
                        Some(idx) if idx + 1 < app.libraries.len() => Some(idx + 1),
                        Some(_) => None,
                    };
                }
                app.info_perm_scope_path.clear();
            }
            KeyCode::Char('p') => {
                if app.info_perm_scope_library_idx.is_some() {
                    app.modal = Modal::TextInput {
                        title: app
                            .lang
                            .tr(
                                "Carpeta para comprobar permisos",
                                "Folder path for permission check",
                            )
                            .to_string(),
                        prompt: app
                            .lang
                            .tr(
                                "Ruta relativa dentro de la biblioteca (vacío = raíz de biblioteca):",
                                "Relative folder path inside library (empty = library root):",
                            )
                            .to_string(),
                        value: app.info_perm_scope_path.clone(),
                        kind: TextInputKind::CheckPermFolderPath,
                    };
                } else {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "Pulsa 's' primero para seleccionar una biblioteca",
                                "Press 's' first to select a library",
                            )
                            .to_string(),
                        true,
                    ));
                }
            }
            KeyCode::Char('r') if !app.info_perm_user_query.trim().is_empty() => {
                let lib = app
                    .info_perm_scope_library_idx
                    .and_then(|idx| app.libraries.get(idx))
                    .map(|l| l.title.clone());
                let path = if app.info_perm_scope_path.trim().is_empty() {
                    None
                } else {
                    Some(app.info_perm_scope_path.trim().to_string())
                };
                app.trigger_check_user_permissions(
                    app.info_perm_user_query.clone(),
                    lib,
                    path,
                );
            }
            _ => {}
        },
        InfoSection::RecycleBin => match key.code {
            KeyCode::Down
            | KeyCode::Char('j')
            | KeyCode::Up
            | KeyCode::Char('k')
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                let len = app.filtered_recycle_bin_items().len();
                if len > 0 {
                    app.info_recycle_bin_selected_idx =
                        move_list_index(app.info_recycle_bin_selected_idx, len, key.code);
                }
            }
            KeyCode::Char(' ') => {
                let maybe_id = app
                    .filtered_recycle_bin_items()
                    .get(app.info_recycle_bin_selected_idx)
                    .map(|item| item.id.clone());
                if let Some(id) = maybe_id {
                    if !app.info_recycle_bin_marked.remove(&id) {
                        app.info_recycle_bin_marked.insert(id);
                    }
                }
            }
            KeyCode::Enter | KeyCode::Char('R') => {
                let items: Vec<_> = if !app.info_recycle_bin_marked.is_empty() {
                    app.info_recycle_bin
                        .as_ref()
                        .map(|rb| {
                            rb.items
                                .iter()
                                .filter(|i| app.info_recycle_bin_marked.contains(&i.id))
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default()
                } else {
                    app.filtered_recycle_bin_items()
                        .get(app.info_recycle_bin_selected_idx)
                        .map(|i| vec![(*i).clone()])
                        .unwrap_or_default()
                };
                if !items.is_empty() {
                    app.modal = Modal::ConfirmRestoreRecycleBin { items };
                }
            }
            KeyCode::Char('/') => {
                app.modal = Modal::TextInput {
                    title: app
                        .lang
                        .tr("Filtrar papelera de reciclaje", "Filter Recycle Bin")
                        .to_string(),
                    prompt: app
                        .lang
                        .tr(
                            "Nombre, ruta original o usuario que eliminó (vacío = limpiar):",
                            "Name, original path or deleted-by user (empty = clear):",
                        )
                        .to_string(),
                    value: app.info_recycle_bin_filter.clone(),
                    kind: TextInputKind::FilterRecycleBin,
                };
            }
            KeyCode::Char('s') => {
                app.info_recycle_bin_stage_filter = match app.info_recycle_bin_stage_filter {
                    RecycleBinStageFilter::All => RecycleBinStageFilter::FirstStage,
                    RecycleBinStageFilter::FirstStage => RecycleBinStageFilter::SecondStage,
                    RecycleBinStageFilter::SecondStage => RecycleBinStageFilter::All,
                };
                app.info_recycle_bin_selected_idx = 0;
                app.scroll.info_recycle_bin.set(0);
            }
            KeyCode::Char('t') => {
                app.info_recycle_bin_type_filter = match app.info_recycle_bin_type_filter {
                    RecycleBinTypeFilter::All => RecycleBinTypeFilter::Folders,
                    RecycleBinTypeFilter::Folders => RecycleBinTypeFilter::Files,
                    RecycleBinTypeFilter::Files => RecycleBinTypeFilter::All,
                };
                app.info_recycle_bin_selected_idx = 0;
                app.scroll.info_recycle_bin.set(0);
            }
            KeyCode::Char('o') => {
                let (next_sort, default_desc) = match app.info_recycle_bin_sort_by {
                    RecycleBinSortBy::DeletedDate => (RecycleBinSortBy::Name, false),
                    RecycleBinSortBy::Name => (RecycleBinSortBy::Size, true),
                    RecycleBinSortBy::Size => (RecycleBinSortBy::Location, false),
                    RecycleBinSortBy::Location => (RecycleBinSortBy::DeletedDate, true),
                };
                app.info_recycle_bin_sort_by = next_sort;
                app.info_recycle_bin_sort_desc = default_desc;
                app.info_recycle_bin_selected_idx = 0;
                app.scroll.info_recycle_bin.set(0);
            }
            KeyCode::Char('d') => {
                app.info_recycle_bin_sort_desc = !app.info_recycle_bin_sort_desc;
                app.info_recycle_bin_selected_idx = 0;
                app.scroll.info_recycle_bin.set(0);
            }
            KeyCode::Char('c') => {
                if !app.info_recycle_bin_marked.is_empty() {
                    app.info_recycle_bin_marked.clear();
                } else if !app.info_recycle_bin_filter.is_empty() {
                    app.info_recycle_bin_filter.clear();
                    app.info_recycle_bin_selected_idx = 0;
                    app.scroll.info_recycle_bin.set(0);
                }
            }
            KeyCode::Char('r') => {
                app.trigger_load_recycle_bin();
            }
            _ => {}
        },
        InfoSection::RoleDefinitions => match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if !app.site_role_definitions.is_empty() {
                    app.selected_role_def_idx = (app.selected_role_def_idx + 1)
                        .min(app.site_role_definitions.len().saturating_sub(1));
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.selected_role_def_idx = app.selected_role_def_idx.saturating_sub(1);
            }
            KeyCode::Char('r') => {
                app.trigger_load_role_definitions();
            }
            KeyCode::Char('n') => {
                let (base_h, base_l, base_desc) = app
                    .site_role_definitions
                    .get(app.selected_role_def_idx)
                    .map(|r| (r.base_permissions_high, r.base_permissions_low, r.description.clone()))
                    .unwrap_or((0, 1, String::new()));
                app.modal = Modal::EditRoleDefinition {
                    is_new: true,
                    role_def_id: None,
                    original_name: String::new(),
                    name: String::new(),
                    description: base_desc,
                    order: 128,
                    high: base_h,
                    low: base_l,
                    cursor: 0,
                    editing_field: Some(RoleEditField::Name),
                };
            }
            KeyCode::Char('e') | KeyCode::Enter => {
                if let Some(rd) = app.site_role_definitions.get(app.selected_role_def_idx).cloned() {
                    if rd.role_type_kind != 0 {
                        app.status_toast = Some((
                            app.lang
                                .tr(
                                    "Los niveles integrados (Built-in) no se pueden editar; pulsa 'n' para crear uno nuevo copiando sus permisos",
                                    "Built-in permission levels cannot be edited; press 'n' to create a new one copying its permissions",
                                )
                                .to_string(),
                            true,
                        ));
                    } else {
                        app.modal = Modal::EditRoleDefinition {
                            is_new: false,
                            role_def_id: Some(rd.id),
                            original_name: rd.name.clone(),
                            name: rd.name,
                            description: rd.description,
                            order: rd.order,
                            high: rd.base_permissions_high,
                            low: rd.base_permissions_low,
                            cursor: 0,
                            editing_field: None,
                        };
                    }
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(rd) = app.site_role_definitions.get(app.selected_role_def_idx).cloned() {
                    if rd.role_type_kind != 0 {
                        app.status_toast = Some((
                            app.lang
                                .tr(
                                    "No se puede eliminar un nivel de permiso integrado (Built-in)",
                                    "Cannot delete a built-in permission level",
                                )
                                .to_string(),
                            true,
                        ));
                    } else if let Some(ref site) = app.current_site {
                        app.staging.push(StagingOp::DeleteRoleDefinition {
                            site_url: site.url.clone(),
                            role_def_id: Some(rd.id),
                            role_name: rd.name.clone(),
                        });
                        app.status_toast = Some((
                            match app.lang {
                                Lang::Es => format!(
                                    "Encolada eliminación de rol '{}' en Staging (pulsa A para aplicar)",
                                    rd.name
                                ),
                                Lang::En => format!(
                                    "Queued deletion of role '{}' in Staging (press A to apply)",
                                    rd.name
                                ),
                            },
                            false,
                        ));
                    }
                }
            }
            KeyCode::Char('x') => {
                app.modal = Modal::TextInput {
                    title: app
                        .lang
                        .tr(
                            "Exportar Niveles de Permiso (JSON)",
                            "Export Permission Levels (JSON)",
                        )
                        .to_string(),
                    prompt: app
                        .lang
                        .tr(
                            "Ruta del fichero .json a exportar (ej. ./roles.json):",
                            "Output .json file path (e.g. ./roles.json):",
                        )
                        .to_string(),
                    value: "./roles-export.json".to_string(),
                    kind: TextInputKind::ExportRoleDefinitions,
                };
            }
            KeyCode::Char('i') => {
                app.modal = Modal::TextInput {
                    title: app
                        .lang
                        .tr(
                            "Importar Niveles de Permiso (JSON)",
                            "Import Permission Levels (JSON)",
                        )
                        .to_string(),
                    prompt: app
                        .lang
                        .tr(
                            "Ruta del fichero .json a importar en Staging:",
                            "Path to .json file to import into Staging:",
                        )
                        .to_string(),
                    value: "./roles-export.json".to_string(),
                    kind: TextInputKind::ImportRoleDefinitions,
                };
            }
            _ => {}
        },
    }
}

fn handle_manage_folder_permissions_modal_key(app: &mut App, key: KeyEvent) {
    let (
        library_title,
        relative_folder_path,
        target_has_unique_roles,
        entries,
        available_roles,
        mut selected_idx,
        has_picker,
    ) = match &app.modal {
        Modal::ManageFolderPermissions {
            library_title,
            relative_folder_path,
            target_has_unique_roles,
            entries,
            available_roles,
            selected_idx,
            add_picker,
            ..
        } => (
            library_title.clone(),
            relative_folder_path.clone(),
            *target_has_unique_roles,
            entries.clone(),
            available_roles.clone(),
            *selected_idx,
            add_picker.is_some(),
        ),
        _ => return,
    };

    if has_picker {
        let mut picker_submit: Option<(String, String)> = None;
        let mut close_picker = false;
        let mut empty_name_err = false;

        if let Modal::ManageFolderPermissions {
            add_picker: Some(picker),
            ..
        } = &mut app.modal
        {
            let q = picker.filter.trim().to_lowercase();
            let filtered: Vec<String> = picker
                .available_groups
                .iter()
                .filter(|g| q.is_empty() || g.to_lowercase().contains(&q))
                .cloned()
                .collect();
            let roles_len = if available_roles.is_empty() {
                STANDARD_ROLES.len()
            } else {
                available_roles.len()
            };

            match key.code {
                KeyCode::Esc => {
                    close_picker = true;
                }
                KeyCode::Down
                | KeyCode::Up
                | KeyCode::PageDown
                | KeyCode::PageUp
                | KeyCode::Home
                | KeyCode::End => {
                    if !filtered.is_empty() {
                        picker.selected_group_idx =
                            move_list_index(picker.selected_group_idx, filtered.len(), key.code);
                    }
                }
                KeyCode::Left => {
                    picker.role_idx = picker.role_idx.checked_sub(1).unwrap_or(roles_len - 1);
                }
                KeyCode::Right => {
                    picker.role_idx = (picker.role_idx + 1) % roles_len;
                }
                KeyCode::Backspace => {
                    picker.filter.pop();
                    picker.selected_group_idx = 0;
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    picker.filter.push(c);
                    picker.selected_group_idx = 0;
                }
                KeyCode::Enter => {
                    let chosen_group = filtered
                        .get(picker.selected_group_idx)
                        .cloned()
                        .unwrap_or_else(|| picker.filter.trim().to_string());
                    if chosen_group.is_empty() {
                        empty_name_err = true;
                    } else {
                        let role_name = available_roles
                            .get(picker.role_idx)
                            .cloned()
                            .or_else(|| {
                                STANDARD_ROLES.get(picker.role_idx).map(|r| (*r).to_string())
                            })
                            .unwrap_or_else(|| "Read".to_string());
                        picker_submit = Some((chosen_group, role_name));
                        close_picker = true;
                    }
                }
                _ => {}
            }
        }

        if empty_name_err {
            app.status_toast = Some((
                app.lang
                    .tr(
                        "El nombre del grupo no puede estar vacío",
                        "Group name cannot be empty",
                    )
                    .to_string(),
                true,
            ));
            return;
        }

        if close_picker {
            if let Modal::ManageFolderPermissions { add_picker, .. } = &mut app.modal {
                *add_picker = None;
            }
        }

        if let Some((chosen_group, role_name)) = picker_submit {
            let site_url = app
                .current_site
                .as_ref()
                .map(|s| s.url.clone())
                .unwrap_or_default();
            if !site_url.is_empty() {
                let group_exists = app
                    .groups
                    .iter()
                    .filter(|g| g.kind != crate::models::GroupKind::SiteCollectionAdmin)
                    .any(|g| g.title.eq_ignore_ascii_case(&chosen_group));
                if !group_exists {
                    app.staging.push(StagingOp::CreateGroup {
                        site_url: site_url.clone(),
                        group_title: chosen_group.clone(),
                        description: format!("Grupo para carpeta {}", relative_folder_path),
                    });
                }
                app.stage_folder_group_role_change(
                    &library_title,
                    &relative_folder_path,
                    target_has_unique_roles,
                    &chosen_group,
                    "SharePointGroup",
                    None,
                    None,
                    &role_name,
                );
                let updated_rows = app.folder_access_rows(
                    &site_url,
                    &library_title,
                    &relative_folder_path,
                    &entries,
                );
                if let Some(new_idx) = updated_rows
                    .iter()
                    .position(|r| {
                        r.principal_name.eq_ignore_ascii_case(&chosen_group)
                            && r.original_role.is_none()
                    })
                    .or_else(|| {
                        updated_rows
                            .iter()
                            .position(|r| r.principal_name.eq_ignore_ascii_case(&chosen_group))
                    })
                {
                    if let Modal::ManageFolderPermissions {
                        selected_idx: idx_ref,
                        ..
                    } = &mut app.modal
                    {
                        *idx_ref = new_idx;
                    }
                }
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "✓ Encolado añadir '{}' con nivel [{}] en '{}'. Pulsa 'A' para Aplicar.",
                            chosen_group, role_name, relative_folder_path
                        ),
                        Lang::En => format!(
                            "✓ Queued adding '{}' with [{}] on '{}'. Press 'A' to Apply.",
                            chosen_group, role_name, relative_folder_path
                        ),
                    },
                    false,
                ));
            }
        }
        return;
    }

    let site_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("");
    let rows = app.folder_access_rows(site_url, &library_title, &relative_folder_path, &entries);

    match key.code {
        KeyCode::Esc => app.modal = Modal::None,
        KeyCode::Down
        | KeyCode::Char('j')
        | KeyCode::Up
        | KeyCode::Char('k')
        | KeyCode::PageDown
        | KeyCode::PageUp
        | KeyCode::Home
        | KeyCode::End => {
            if !rows.is_empty() {
                selected_idx = move_list_index(selected_idx, rows.len(), key.code);
                if let Modal::ManageFolderPermissions {
                    selected_idx: idx_ref,
                    ..
                } = &mut app.modal
                {
                    *idx_ref = selected_idx;
                }
            }
        }
        KeyCode::Left | KeyCode::Right => {
            if let Some(row) = rows.get(selected_idx) {
                if row.status == FolderAccessStatus::Removed || available_roles.is_empty() {
                    return;
                }
                let target_kind = crate::api::spo::SpoClient::role_name_to_kind(&row.effective_role);
                let cur_idx = available_roles
                    .iter()
                    .position(|r| {
                        r.eq_ignore_ascii_case(&row.effective_role)
                            || (target_kind.is_some()
                                && crate::api::spo::SpoClient::role_name_to_kind(r) == target_kind)
                    })
                    .unwrap_or(0);
                let next_idx = if key.code == KeyCode::Right {
                    (cur_idx + 1) % available_roles.len()
                } else {
                    cur_idx.checked_sub(1).unwrap_or(available_roles.len() - 1)
                };
                let new_role = available_roles[next_idx].clone();
                app.stage_folder_group_role_change(
                    &library_title,
                    &relative_folder_path,
                    target_has_unique_roles,
                    &row.principal_name,
                    &row.principal_type,
                    row.original_role.as_deref(),
                    Some(row.effective_role.as_str()),
                    &new_role,
                );
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "Nivel de acceso para '{}' → [{}]. Pulsa 'A' para Aplicar.",
                            row.principal_name, new_role
                        ),
                        Lang::En => format!(
                            "Access level for '{}' → [{}]. Press 'A' to Apply.",
                            row.principal_name, new_role
                        ),
                    },
                    false,
                ));
            }
        }
        KeyCode::Char('d') | KeyCode::Delete => {
            if let Some(row) = rows.get(selected_idx).cloned() {
                let was_added_only = row.original_role.is_none();
                let was_removed = row.status == FolderAccessStatus::Removed;
                app.stage_folder_group_toggle_remove(
                    &library_title,
                    &relative_folder_path,
                    target_has_unique_roles,
                    &row,
                );
                if was_added_only && selected_idx > 0 && selected_idx + 1 >= rows.len() {
                    if let Modal::ManageFolderPermissions {
                        selected_idx: idx_ref,
                        ..
                    } = &mut app.modal
                    {
                        *idx_ref -= 1;
                    }
                }
                app.status_toast = Some((
                    match (was_added_only || was_removed, app.lang) {
                        (true, Lang::Es) => format!(
                            "Cancelada modificación de '{}' en '{}'.",
                            row.principal_name, relative_folder_path
                        ),
                        (true, Lang::En) => format!(
                            "Cancelled change for '{}' on '{}'.",
                            row.principal_name, relative_folder_path
                        ),
                        (false, Lang::Es) => format!(
                            "✓ Encolado quitar '{}' de '{}'. Pulsa 'A' para Aplicar.",
                            row.principal_name, relative_folder_path
                        ),
                        (false, Lang::En) => format!(
                            "✓ Queued removing '{}' from '{}'. Press 'A' to Apply.",
                            row.principal_name, relative_folder_path
                        ),
                    },
                    false,
                ));
            }
        }
        KeyCode::Char('a') => {
            let available_groups: Vec<String> = app
                .groups
                .iter()
                .filter(|g| g.kind != crate::models::GroupKind::SiteCollectionAdmin)
                .map(|g| g.title.clone())
                .filter(|title| {
                    !rows
                        .iter()
                        .any(|r| r.principal_name.eq_ignore_ascii_case(title))
                })
                .collect();
            let default_role_idx = available_roles
                .iter()
                .position(|r| matches!(r.trim().to_lowercase().as_str(), "edit" | "editar"))
                .or_else(|| {
                    available_roles
                        .iter()
                        .position(|r| matches!(r.trim().to_lowercase().as_str(), "read" | "leer"))
                })
                .unwrap_or(0);
            app.scroll.modal_folder_add_group.set(0);
            if let Modal::ManageFolderPermissions { add_picker, .. } = &mut app.modal {
                *add_picker = Some(FolderAddGroupPicker {
                    filter: String::new(),
                    available_groups,
                    selected_group_idx: 0,
                    role_idx: default_role_idx,
                });
            }
        }
        _ => {}
    }
}

fn handle_modal_key(app: &mut App, key: KeyEvent) {
    if matches!(app.modal, Modal::ManageFolderPermissions { .. }) {
        handle_manage_folder_permissions_modal_key(app, key);
        return;
    }
    if matches!(app.modal, Modal::CloneExecutionLog) {
        handle_clone_execution_log_modal_key(app, key);
        return;
    }

    match &mut app.modal {
        Modal::None => {}
        Modal::Help => {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') | KeyCode::Char('q')
            ) {
                app.modal = Modal::None;
            }
        }
        Modal::TextInput { value, kind, .. } => match key.code {
            KeyCode::Esc => {
                if *kind == TextInputKind::ExportCloneLogPath && app.clone_exec.is_some() {
                    app.modal = Modal::CloneExecutionLog;
                } else {
                    app.modal = Modal::None;
                }
            }
            KeyCode::Backspace => {
                value.pop();
            }
            KeyCode::Char(c) => {
                value.push(c);
            }
            KeyCode::Enter => {
                let trimmed = value.trim().to_string();
                let kind = *kind;
                app.modal = Modal::None;
                submit_text_input_modal(app, trimmed, kind);
            }
            _ => {}
        },
        Modal::AddUserToGroup {
            group_id,
            group_title,
            query,
            results,
            selected_idx,
            marked_identifiers,
            searching,
        } => match key.code {
            KeyCode::Esc => app.modal = Modal::None,
            KeyCode::Down
            | KeyCode::Up
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                if !results.is_empty() {
                    *selected_idx = move_list_index(*selected_idx, results.len(), key.code);
                }
            }
            KeyCode::Tab | KeyCode::Insert => {
                if let Some(u) = results.get(*selected_idx) {
                    let ident = u.identifier().to_string();
                    if !marked_identifiers.remove(&ident) {
                        marked_identifiers.insert(ident);
                    }
                }
            }
            KeyCode::Backspace => {
                query.pop();
                let should_search = query.trim().len() >= 2;
                let q_clone = query.clone();
                *searching = should_search;
                if !should_search {
                    results.clear();
                    *selected_idx = 0;
                }
                if should_search {
                    app.trigger_search_directory_users(q_clone);
                }
            }
            KeyCode::Char(c) => {
                if key.modifiers.contains(KeyModifiers::CONTROL) && c == 's' {
                    if !query.trim().is_empty() {
                        *searching = true;
                        let q_clone = query.clone();
                        app.trigger_search_directory_users(q_clone);
                    }
                    return;
                }
                query.push(c);
                let should_search = !c.is_whitespace() && query.trim().len() >= 2;
                let q_clone = query.clone();
                *searching = should_search;
                if should_search {
                    app.trigger_search_directory_users(q_clone);
                }
            }
            KeyCode::Enter => {
                let group_id = *group_id;
                let group_title = group_title.clone();
                let query = query.clone();
                let results = std::mem::take(results);
                let selected_idx = *selected_idx;
                let marked_identifiers = std::mem::take(marked_identifiers);
                app.modal = Modal::None;

                let Some(site_url) = app.current_site.as_ref().map(|s| s.url.clone()) else {
                    return;
                };
                let mut added_cnt = 0usize;
                let push_add = |staging: &mut crate::staging::StagingQueue, ident: String, disp: String| {
                    if group_id == crate::models::SITE_COLLECTION_ADMINS_GROUP_ID {
                        staging.push(StagingOp::SetSiteAdmin {
                            site_url: site_url.clone(),
                            user_identifier: ident,
                            user_display_name: disp,
                            is_site_admin: true,
                        });
                    } else {
                        staging.push(StagingOp::AddUserToGroup {
                            site_url: site_url.clone(),
                            group_id,
                            group_title: group_title.clone(),
                            user_identifier: ident,
                            user_display_name: disp,
                        });
                    }
                };
                if !marked_identifiers.is_empty() {
                    for ident in &marked_identifiers {
                        let disp = results
                            .iter()
                            .find(|r| r.identifier() == ident)
                            .map(|r| r.display_name.clone())
                            .unwrap_or_else(|| ident.clone());
                        push_add(&mut app.staging, ident.clone(), disp);
                        added_cnt += 1;
                    }
                } else if let Some(u) = results.get(selected_idx) {
                    push_add(&mut app.staging, u.identifier().to_string(), u.display_name.clone());
                    added_cnt = 1;
                } else if !query.trim().is_empty() {
                    let raw_ident = query.trim().to_string();
                    push_add(&mut app.staging, raw_ident.clone(), raw_ident);
                    added_cnt = 1;
                }
                if added_cnt > 0 {
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "✓ {} usuario(s) encolados para añadir a '{}'. Pulsa 'A' para Aplicar.",
                                added_cnt, group_title
                            ),
                            Lang::En => format!(
                                "✓ {} user(s) queued to add to '{}'. Press 'A' to Apply.",
                                added_cnt, group_title
                            ),
                        },
                        false,
                    ));
                }
            }
            _ => {}
        },
        Modal::CheckUserPermissionsPicker {
            query,
            results,
            selected_idx,
            searching,
        } => match key.code {
            KeyCode::Esc => app.modal = Modal::None,
            KeyCode::Down
            | KeyCode::Up
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                if !results.is_empty() {
                    *selected_idx = move_list_index(*selected_idx, results.len(), key.code);
                }
            }
            KeyCode::Tab => {
                if !query.trim().is_empty() {
                    *searching = true;
                    let q_clone = query.clone();
                    app.trigger_search_directory_users(q_clone);
                }
            }
            KeyCode::Backspace => {
                query.pop();
                let should_search = query.trim().len() >= 2;
                let q_clone = query.clone();
                *searching = should_search;
                if !should_search {
                    results.clear();
                    *selected_idx = 0;
                }
                if should_search {
                    app.trigger_search_directory_users(q_clone);
                }
            }
            KeyCode::Char(c) => {
                if key.modifiers.contains(KeyModifiers::CONTROL) && c == 's' {
                    if !query.trim().is_empty() {
                        *searching = true;
                        let q_clone = query.clone();
                        app.trigger_search_directory_users(q_clone);
                    }
                    return;
                }
                query.push(c);
                let should_search = !c.is_whitespace() && query.trim().len() >= 2;
                let q_clone = query.clone();
                *searching = should_search;
                if should_search {
                    app.trigger_search_directory_users(q_clone);
                }
            }
            KeyCode::Enter => {
                let picked = results
                    .get(*selected_idx)
                    .map(|u| u.identifier().to_string())
                    .or_else(|| {
                        let q = query.trim();
                        if q.contains('@') || q.contains('|') {
                            Some(q.to_string())
                        } else {
                            None
                        }
                    });
                if let Some(ident) = picked {
                    app.modal = Modal::None;
                    let lib = app
                        .info_perm_scope_library_idx
                        .and_then(|idx| app.libraries.get(idx))
                        .map(|l| l.title.clone());
                    let path = if app.info_perm_scope_path.trim().is_empty() {
                        None
                    } else {
                        Some(app.info_perm_scope_path.trim().to_string())
                    };
                    app.trigger_check_user_permissions(ident, lib, path);
                } else if !query.trim().is_empty() {
                    *searching = true;
                    let q_clone = query.clone();
                    app.trigger_search_directory_users(q_clone);
                }
            }
            _ => {}
        },
        Modal::ManageGroupSiteRoles {
            group_title,
            roles,
            selected_idx,
            ..
        } => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.modal = Modal::None;
            }
            KeyCode::Down
            | KeyCode::Char('j')
            | KeyCode::Up
            | KeyCode::Char('k')
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                if !roles.is_empty() {
                    *selected_idx = move_list_index(*selected_idx, roles.len(), key.code);
                }
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                if let (Some((role_name, _, currently_assigned)), Some(site_url)) = (
                    roles.get(*selected_idx).cloned(),
                    app.current_site.as_ref().map(|s| s.url.clone()),
                ) {
                    let effective = app
                        .staging
                        .site_role_staging_state(&site_url, group_title, &role_name)
                        .unwrap_or(currently_assigned);
                    if effective {
                        app.staging.push(StagingOp::RemoveSiteRole {
                            site_url: site_url.clone(),
                            group_title: group_title.clone(),
                            role_name: role_name.clone(),
                        });
                    } else {
                        app.staging.push(StagingOp::AssignSiteRole {
                            site_url: site_url.clone(),
                            group_title: group_title.clone(),
                            role_name: role_name.clone(),
                        });
                    }
                    let new_state = app
                        .staging
                        .site_role_staging_state(&site_url, group_title, &role_name);
                    let msg = match (new_state, app.lang) {
                        (Some(true), Lang::Es) => format!(
                            "Encolado asignar '{}' al grupo '{}'. Pulsa 'A' para Aplicar.",
                            role_name, group_title
                        ),
                        (Some(true), Lang::En) => format!(
                            "Queued granting '{}' to group '{}'. Press 'A' to Apply.",
                            role_name, group_title
                        ),
                        (Some(false), Lang::Es) => format!(
                            "Encolado revocar '{}' del grupo '{}'. Pulsa 'A' para Aplicar.",
                            role_name, group_title
                        ),
                        (Some(false), Lang::En) => format!(
                            "Queued revoking '{}' from group '{}'. Press 'A' to Apply.",
                            role_name, group_title
                        ),
                        (None, Lang::Es) => format!(
                            "Cancelado cambio pendiente de '{}' en '{}' (neutralizado en Staging).",
                            role_name, group_title
                        ),
                        (None, Lang::En) => format!(
                            "Cancelled pending '{}' change on '{}' (neutralized in Staging).",
                            role_name, group_title
                        ),
                    };
                    app.status_toast = Some((msg, false));
                }
            }
            _ => {}
        },
        Modal::GrantFolderPermission {
            library_title,
            relative_folder_path,
            target_has_unique_roles,
            target_current_roles,
            inheritance,
            group_name,
            available_groups,
            group_picker_idx,
            available_roles,
            role_idx,
            copy_parent_roles,
            replace_inherited_roles,
            clear_subscopes,
            create_group_if_missing,
            active_field,
        } => match key.code {
            KeyCode::Esc => app.modal = Modal::None,
            KeyCode::Tab | KeyCode::Down => {
                *active_field = (*active_field + 1) % 5;
            }
            KeyCode::Up => {
                *active_field = active_field.checked_sub(1).unwrap_or(4);
            }
            KeyCode::Left if *active_field == 0 => {
                if !available_groups.is_empty() {
                    let next = match *group_picker_idx {
                        Some(idx) => idx.checked_sub(1).unwrap_or(available_groups.len() - 1),
                        None => available_groups.len() - 1,
                    };
                    *group_picker_idx = Some(next);
                    *group_name = available_groups[next].clone();
                }
            }
            KeyCode::Right if *active_field == 0 => {
                if !available_groups.is_empty() {
                    let next = match *group_picker_idx {
                        Some(idx) => (idx + 1) % available_groups.len(),
                        None => 0,
                    };
                    *group_picker_idx = Some(next);
                    *group_name = available_groups[next].clone();
                }
            }
            KeyCode::Left if *active_field == 1 => {
                let len = if available_roles.is_empty() {
                    STANDARD_ROLES.len()
                } else {
                    available_roles.len()
                };
                *role_idx = role_idx.checked_sub(1).unwrap_or(len - 1);
            }
            KeyCode::Right if *active_field == 1 => {
                let len = if available_roles.is_empty() {
                    STANDARD_ROLES.len()
                } else {
                    available_roles.len()
                };
                *role_idx = (*role_idx + 1) % len;
            }
            KeyCode::Char(' ') if *active_field >= 2 => {
                if *active_field == 2 {
                    *copy_parent_roles = !*copy_parent_roles;
                } else if *active_field == 3 {
                    *replace_inherited_roles = !*replace_inherited_roles;
                } else if *active_field == 4 {
                    *clear_subscopes = !*clear_subscopes;
                }
            }
            KeyCode::Backspace if *active_field == 0 => {
                group_name.pop();
                *group_picker_idx = None;
            }
            KeyCode::Char(c) if *active_field == 0 => {
                group_name.push(c);
                *group_picker_idx = None;
            }
            KeyCode::Enter => {
                let grp = group_name.trim().to_string();
                if grp.is_empty() {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "El nombre del grupo no puede estar vacío",
                                "Group name cannot be empty",
                            )
                            .to_string(),
                        true,
                    ));
                    return;
                }
                let role_name = available_roles
                    .get(*role_idx)
                    .cloned()
                    .or_else(|| STANDARD_ROLES.get(*role_idx).map(|r| (*r).to_string()))
                    .unwrap_or_else(|| "Read".to_string());
                let group_exists_on_site = available_groups
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&grp));
                let should_create_group = *create_group_if_missing && !group_exists_on_site;
                let library_title = library_title.clone();
                let relative_folder_path = relative_folder_path.clone();
                let target_has_unique_roles = *target_has_unique_roles;
                let target_current_roles = std::mem::take(target_current_roles);
                let inheritance = inheritance.clone();
                let copy_parent_roles = *copy_parent_roles;
                let replace_inherited_roles = *replace_inherited_roles;
                let clear_subscopes = *clear_subscopes;
                app.modal = Modal::None;

                let impact = analyze_permission_change_impact(
                    target_has_unique_roles,
                    &target_current_roles,
                    &inheritance,
                    &grp,
                    &role_name,
                    copy_parent_roles,
                    clear_subscopes,
                );
                let matched_principal_type = if target_has_unique_roles {
                    &target_current_roles
                } else {
                    &inheritance.inherited_roles
                }
                .iter()
                .find(|e| {
                    e.principal_title.eq_ignore_ascii_case(&grp)
                        || e.principal_login_name.eq_ignore_ascii_case(&grp)
                })
                .map(|e| e.principal_type.clone())
                .unwrap_or_else(|| "SharePointGroup".to_string());

                if let Some(ref site) = app.current_site {
                    let is_library_root = relative_folder_path.trim_matches('/').is_empty();
                    let target_label = if is_library_root {
                        format!("{} (raíz)", library_title)
                    } else {
                        relative_folder_path.clone()
                    };
                    if should_create_group {
                        app.staging.push(StagingOp::CreateGroup {
                            site_url: site.url.clone(),
                            group_title: grp.clone(),
                            description: format!("Grupo para {}", target_label),
                        });
                    }
                    if is_library_root {
                        if !target_has_unique_roles || clear_subscopes {
                            app.staging.push(StagingOp::BreakLibraryInheritance {
                                site_url: site.url.clone(),
                                library_title: library_title.clone(),
                                copy_parent_roles,
                                clear_subscopes,
                            });
                        }
                        if replace_inherited_roles {
                            for old_role in &impact.conflicting_roles {
                                app.staging.push(StagingOp::RemoveLibraryRole {
                                    site_url: site.url.clone(),
                                    library_title: library_title.clone(),
                                    principal_name: grp.clone(),
                                    principal_type: matched_principal_type.clone(),
                                    role_name: old_role.clone(),
                                });
                            }
                        }
                        app.staging.push(StagingOp::AssignLibraryRole {
                            site_url: site.url.clone(),
                            library_title,
                            principal_name: grp.clone(),
                            principal_type: matched_principal_type,
                            role_name: role_name.clone(),
                            create_group_if_missing: should_create_group,
                        });
                    } else {
                        if !target_has_unique_roles || clear_subscopes {
                            app.staging.push(StagingOp::BreakFolderInheritance {
                                site_url: site.url.clone(),
                                library_title: library_title.clone(),
                                relative_folder_path: relative_folder_path.clone(),
                                copy_parent_roles,
                                clear_subscopes,
                            });
                        }
                        if replace_inherited_roles {
                            for old_role in &impact.conflicting_roles {
                                app.staging.push(StagingOp::RemoveFolderRole {
                                    site_url: site.url.clone(),
                                    library_title: library_title.clone(),
                                    relative_folder_path: relative_folder_path.clone(),
                                    principal_name: grp.clone(),
                                    principal_type: matched_principal_type.clone(),
                                    role_name: old_role.clone(),
                                });
                            }
                        }
                        app.staging.push(StagingOp::AssignFolderRole {
                            site_url: site.url.clone(),
                            library_title,
                            relative_folder_path: relative_folder_path.clone(),
                            principal_name: grp.clone(),
                            principal_type: matched_principal_type,
                            role_name: role_name.clone(),
                            create_group_if_missing: should_create_group,
                        });
                    }
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "✓ Permiso [{}] para '{}' en '{}' encolado en Staging. Pulsa 'A' para Aplicar.",
                                role_name, grp, target_label
                            ),
                            Lang::En => format!(
                                "✓ Permission [{}] for '{}' on '{}' queued in Staging. Press 'A' to Apply.",
                                role_name, grp, target_label
                            ),
                        },
                        false,
                    ));
                }
            }
            _ => {}
        },
        Modal::ManageFolderPermissions { .. } => {}
        Modal::ConfirmResetFolderInheritance {
            library_title,
            relative_folder_path,
            ..
        } => {
            if is_cancel_key(key.code) {
                app.modal = Modal::None;
            } else if is_confirm_key(key.code, app.lang) {
                let library_title = library_title.clone();
                let relative_folder_path = relative_folder_path.clone();
                app.modal = Modal::None;
                queue_reset_folder_inheritance(app, library_title, relative_folder_path);
            }
        }
        Modal::ConfirmApplyStaging { note } => match key.code {
            KeyCode::Esc => app.modal = Modal::None,
            KeyCode::Backspace => {
                note.pop();
            }
            KeyCode::Char(c) => {
                note.push(c);
            }
            KeyCode::Enter => {
                let opt_note = if note.trim().is_empty() {
                    None
                } else {
                    Some(note.trim().to_string())
                };
                app.modal = Modal::None;
                app.trigger_apply_staging(opt_note);
            }
            _ => {}
        },
        Modal::ConfirmRevertTransaction {
            tx_id,
            only_op_id,
            ..
        } => {
            if is_cancel_key(key.code) {
                app.modal = Modal::None;
            } else if is_confirm_key(key.code, app.lang) {
                let (tx_id, only_op_id) = (*tx_id, *only_op_id);
                app.modal = Modal::None;
                app.trigger_revert_transaction(tx_id, only_op_id);
            }
        }
        Modal::SyncControlMenu {
            scope,
            selected_idx,
        } => {
            let max_items = if *scope == SyncMenuScope::SiteAndLibraries {
                5
            } else {
                3
            };
            match key.code {
                KeyCode::Esc => app.modal = Modal::None,
                KeyCode::Up | KeyCode::Char('k') => {
                    *selected_idx = selected_idx.checked_sub(1).unwrap_or(max_items - 1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *selected_idx = (*selected_idx + 1) % max_items;
                }
                KeyCode::Char(c @ '1'..='5') => {
                    let choice = (c as usize) - ('1' as usize);
                    if choice < max_items {
                        let scope = *scope;
                        app.modal = Modal::None;
                        apply_sync_menu_choice(app, scope, choice);
                    }
                }
                KeyCode::Enter => {
                    let (scope, choice) = (*scope, *selected_idx);
                    app.modal = Modal::None;
                    apply_sync_menu_choice(app, scope, choice);
                }
                _ => {}
            }
        }
        Modal::ConfirmDestructiveClone { typed_confirm, .. } => match key.code {
            KeyCode::Esc => app.modal = Modal::None,
            KeyCode::Backspace => {
                typed_confirm.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                typed_confirm.push(c);
            }
            KeyCode::Enter => {
                let confirmed = typed_confirm.trim().eq_ignore_ascii_case("BORRAR")
                    || typed_confirm.trim().eq_ignore_ascii_case("DELETE");
                if confirmed {
                    app.modal = Modal::None;
                    app.trigger_plan_clone();
                } else {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "Debes escribir exactamente BORRAR para confirmar el clonado destructivo",
                                "You must type DELETE to confirm destructive cloning",
                            )
                            .to_string(),
                        true,
                    ));
                }
            }
            _ => {}
        },
        Modal::ConfirmDestructiveCloneImport {
            plan_path,
            ops,
            destructive_count,
            typed_confirm,
            ..
        } => match key.code {
            KeyCode::Esc => app.modal = Modal::None,
            KeyCode::Backspace => {
                typed_confirm.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                typed_confirm.push(c);
            }
            KeyCode::Enter => {
                let confirmed = typed_confirm.trim().eq_ignore_ascii_case("BORRAR")
                    || typed_confirm.trim().eq_ignore_ascii_case("DELETE");
                if confirmed {
                    let count = ops.len();
                    let d_count = *destructive_count;
                    let src_tag = format!("CLONE_PLAN:{}", plan_path);
                    let imported_ops = std::mem::take(ops);
                    app.modal = Modal::None;
                    app.staging.ops.extend(imported_ops);
                    app.last_staging_source = src_tag;
                    app.tab = WorkspaceTab::StagingAndHistory;
                    app.focus = PaneFocus::Left;
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "⚠ Plan destructivo importado en Staging ({} ops, {} destructiva(s)). Revisa y pulsa 'A' para Aplicar.",
                                count, d_count
                            ),
                            Lang::En => format!(
                                "⚠ Destructive plan imported to Staging ({} ops, {} destructive). Review and press 'A' to Apply.",
                                count, d_count
                            ),
                        },
                        false,
                    ));
                } else {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "Debes escribir exactamente BORRAR para confirmar la importación destructiva",
                                "You must type DELETE to confirm destructive plan import",
                            )
                            .to_string(),
                        true,
                    ));
                }
            }
            _ => {}
        },
        Modal::ConfirmRestoreRecycleBin { items } => {
            if is_cancel_key(key.code) {
                app.modal = Modal::None;
            } else if is_confirm_key(key.code, app.lang) {
                let to_restore = items.clone();
                app.modal = Modal::None;
                app.trigger_restore_recycle_bin_items(to_restore);
            }
        }
        Modal::EditRoleDefinition { .. } => handle_edit_role_definition_modal_key(app, key),
        Modal::ClonePlanningProgress => {}
        Modal::CloneExecutionLog => {}
    }
}

fn is_confirm_key(code: KeyCode, lang: Lang) -> bool {
    matches!(code, KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y'))
        || (lang == Lang::Es && matches!(code, KeyCode::Char('s') | KeyCode::Char('S')))
}

fn is_cancel_key(code: KeyCode) -> bool {
    matches!(code, KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N'))
}

fn handle_clone_execution_log_modal_key(app: &mut App, key: KeyEvent) {
    let mut open_export = false;
    let mut close_modal = false;
    if let Some(ref mut exec) = app.clone_exec {
        let total = exec.steps.len();
        match key.code {
            KeyCode::Down
            | KeyCode::Char('j')
            | KeyCode::Up
            | KeyCode::Char('k')
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                if total > 0 {
                    exec.selected_idx = move_list_index(exec.selected_idx, total, key.code);
                    exec.auto_scroll = matches!(key.code, KeyCode::End);
                }
            }
            KeyCode::Char('f') | KeyCode::Char('F') => {
                exec.auto_scroll = true;
                if let Some(idx) = exec.active_step_index() {
                    exec.selected_idx = idx;
                } else if total > 0 {
                    exec.selected_idx = total - 1;
                }
            }
            KeyCode::Char('e') | KeyCode::Char('E') if exec.finished => {
                open_export = true;
            }
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') if exec.finished => {
                close_modal = true;
            }
            _ => {}
        }
    } else {
        close_modal = true;
    }

    if open_export {
        let default_path = app
            .clone_exec
            .as_ref()
            .map(|e| e.default_log_filename())
            .unwrap_or_else(|| "./spoiberia-clone.log".to_string());
        app.modal = Modal::TextInput {
            title: app
                .lang
                .tr(
                    "Exportar Log de Clonado (.log)",
                    "Export Clone Execution Log (.log)",
                )
                .to_string(),
            prompt: app
                .lang
                .tr(
                    "Ruta del fichero .log de salida:",
                    "Output .log file path:",
                )
                .to_string(),
            value: default_path,
            kind: TextInputKind::ExportCloneLogPath,
        };
    } else if close_modal {
        app.modal = Modal::None;
        if let Some(site_url) = app.current_site.as_ref().map(|s| s.url.clone()) {
            app.trigger_reload_workspace(&site_url);
        }
    }
}

fn queue_reset_folder_inheritance(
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

fn submit_text_input_modal(app: &mut App, trimmed: String, kind: TextInputKind) {
    match kind {
        TextInputKind::FilterSitesLocal => {
            app.site_filter = trimmed;
            app.selected_site_idx = 0;
        }
        TextInputKind::SearchSitesTenant => {
            app.trigger_discover_sites(if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            });
        }
        TextInputKind::ManualSiteUrl => {
            if !trimmed.is_empty() {
                app.trigger_check_manual_site(trimmed);
            }
        }
        TextInputKind::FilterCurrentPane => {
            app.pane_filter = trimmed;
        }
        TextInputKind::CreateSharePointGroup => {
            if !trimmed.is_empty() {
                if let Some(ref site) = app.current_site {
                    app.staging.push(StagingOp::CreateGroup {
                        site_url: site.url.clone(),
                        group_title: trimmed.clone(),
                        description: "Creado desde SPOIberia TUI".to_string(),
                    });
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "Encolada creación del grupo '{}'. Pulsa 'A' para Aplicar.",
                                trimmed
                            ),
                            Lang::En => format!(
                                "Queued creation of group '{}'. Press 'A' to Apply.",
                                trimmed
                            ),
                        },
                        false,
                    ));
                }
            }
        }
        TextInputKind::CreateDocumentLibrary => {
            if !trimmed.is_empty() {
                if let Some(ref site) = app.current_site {
                    app.staging.push(StagingOp::CreateLibrary {
                        site_url: site.url.clone(),
                        library_title: trimmed.clone(),
                        description: "Biblioteca creada desde SPOIberia".to_string(),
                    });
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "Encolada creación de biblioteca '{}'. Pulsa 'A' para Aplicar.",
                                trimmed
                            ),
                            Lang::En => format!(
                                "Queued creation of library '{}'. Press 'A' to Apply.",
                                trimmed
                            ),
                        },
                        false,
                    ));
                }
            }
        }
        TextInputKind::CreateFolderRelativePath => {
            let clean_input = trimmed.trim_matches('/').to_string();
            if !clean_input.is_empty() {
                if let Some(ref site) = app.current_site {
                    let lib_title = app
                        .selected_library()
                        .map(|l| l.title.clone())
                        .unwrap_or_else(|| "Documents".to_string());
                    let full_rel_path =
                        if trimmed.starts_with('/') || app.current_folder_path.is_empty() {
                            clean_input
                        } else {
                            format!(
                                "{}/{}",
                                app.current_folder_path.trim_matches('/'),
                                clean_input
                            )
                        };
                    app.staging.push(StagingOp::CreateFolder {
                        site_url: site.url.clone(),
                        library_title: lib_title.clone(),
                        relative_folder_path: full_rel_path.clone(),
                    });
                    app.status_toast = Some((
                        match app.lang {
                            Lang::Es => format!(
                                "Encolada creación de carpeta '{}/{}'. Pulsa 'A' para Aplicar.",
                                lib_title, full_rel_path
                            ),
                            Lang::En => format!(
                                "Queued creation of folder '{}/{}'. Press 'A' to Apply.",
                                lib_title, full_rel_path
                            ),
                        },
                        false,
                    ));
                }
            }
        }
        TextInputKind::ImportMatrixFilePath => {
            if !trimmed.is_empty() {
                app.trigger_import_matrix_file(trimmed);
            }
        }
        TextInputKind::ExportMatrixFilePath => {
            if !trimmed.is_empty() {
                app.trigger_export_matrix_file(trimmed);
            }
        }
        TextInputKind::SetCloneSourceUrl => {
            app.clone_source_url = trimmed;
        }
        TextInputKind::CheckPermFolderPath => {
            app.info_perm_scope_path = trimmed.trim_matches('/').to_string();
            if !app.info_perm_user_query.trim().is_empty() {
                let lib = app
                    .info_perm_scope_library_idx
                    .and_then(|idx| app.libraries.get(idx))
                    .map(|l| l.title.clone());
                let path = if app.info_perm_scope_path.is_empty() {
                    None
                } else {
                    Some(app.info_perm_scope_path.clone())
                };
                app.trigger_check_user_permissions(app.info_perm_user_query.clone(), lib, path);
            }
        }
        TextInputKind::FilterRecycleBin => {
            app.info_recycle_bin_filter = trimmed;
            app.info_recycle_bin_selected_idx = 0;
            app.scroll.info_recycle_bin.set(0);
        }
        TextInputKind::ExportCloneLogPath => {
            if !trimmed.is_empty() {
                if let Some(ref mut exec) = app.clone_exec {
                    match exec.export_to_file(std::path::Path::new(&trimmed), app.lang) {
                        Ok(saved_path) => {
                            exec.exported_path = Some(saved_path.clone());
                            exec.export_error = None;
                            app.status_toast = Some((
                                match app.lang {
                                    Lang::Es => format!(
                                        "✓ Log de clonado exportado en '{}'",
                                        saved_path
                                    ),
                                    Lang::En => format!(
                                        "✓ Clone log exported to '{}'",
                                        saved_path
                                    ),
                                },
                                false,
                            ));
                        }
                        Err(e) => {
                            let err_msg = e.to_string();
                            exec.export_error = Some(err_msg.clone());
                            app.status_toast = Some((
                                match app.lang {
                                    Lang::Es => format!("✗ Error exportando log: {}", err_msg),
                                    Lang::En => format!("✗ Error exporting log: {}", err_msg),
                                },
                                true,
                            ));
                        }
                    }
                }
            }
            if app.clone_exec.is_some() {
                app.modal = Modal::CloneExecutionLog;
            }
        }
        TextInputKind::ExportRoleDefinitions => {
            if !trimmed.is_empty() {
                let site_url = app
                    .current_site
                    .as_ref()
                    .map(|s| s.url.clone())
                    .unwrap_or_default();
                match crate::roles::export_role_definitions_to_file(
                    std::path::Path::new(&trimmed),
                    &site_url,
                    &app.site_role_definitions,
                    false,
                ) {
                    Ok(count) => {
                        app.status_toast = Some((
                            match app.lang {
                                Lang::Es => format!(
                                    "✓ Exportado(s) {} nivel(es) personalizado(s) a '{}'",
                                    count, trimmed
                                ),
                                Lang::En => format!(
                                    "✓ Exported {} custom permission level(s) to '{}'",
                                    count, trimmed
                                ),
                            },
                            false,
                        ));
                    }
                    Err(e) => {
                        app.status_toast = Some((format!("✗ {}", e), true));
                    }
                }
            }
        }
        TextInputKind::ImportRoleDefinitions => {
            if !trimmed.is_empty() {
                if let Some(ref site) = app.current_site {
                    match crate::roles::load_role_definitions_from_file(std::path::Path::new(
                        &trimmed,
                    ))
                    .and_then(|specs| {
                        crate::roles::plan_role_definitions_import(
                            &site.url,
                            &specs,
                            &app.site_role_definitions,
                            true,
                        )
                    }) {
                        Ok((ops, warnings)) => {
                            let count = ops.len();
                            for op in ops {
                                app.staging.push(op);
                            }
                            app.status_toast = Some((
                                match app.lang {
                                    Lang::Es => format!(
                                        "✓ Encolado(s) {} nivel(es) en Staging ({} aviso(s))",
                                        count,
                                        warnings.len()
                                    ),
                                    Lang::En => format!(
                                        "✓ Queued {} permission level(s) in Staging ({} warning(s))",
                                        count,
                                        warnings.len()
                                    ),
                                },
                                false,
                            ));
                        }
                        Err(e) => {
                            app.status_toast = Some((format!("✗ {}", e), true));
                        }
                    }
                }
            }
        }
        TextInputKind::ExportClonePlanPath => {
            if !trimmed.is_empty() {
                let use_staged = !app.staging.is_empty()
                    && (app.last_staging_source.starts_with("SITE_CLONE:")
                        || app.last_staging_source.starts_with("CLONE_PLAN:")
                        || app.clone_source_url.trim().is_empty());
                if use_staged {
                    let target_url = app
                        .current_site
                        .as_ref()
                        .map(|s| s.url.clone())
                        .unwrap_or_default();
                    let source_url = app
                        .last_staging_source
                        .strip_prefix("SITE_CLONE:")
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| app.clone_source_url.trim().to_string());
                    let mode = if app.staging.has_destructive_ops() || app.clone_destructive {
                        CloneMode::Destructive
                    } else {
                        CloneMode::Additive
                    };
                    let plan = crate::clone_plan::ClonePlanFile::from_queue(
                        source_url,
                        target_url,
                        mode,
                        None,
                        &app.staging,
                    );
                    match crate::clone_plan::export_clone_plan_to_file(
                        std::path::Path::new(&trimmed),
                        &plan,
                    ) {
                        Ok(path) => {
                            let total = plan.summary.total_ops;
                            let destructive = plan.summary.destructive_ops;
                            let msg = match app.lang {
                                Lang::Es => {
                                    if destructive > 0 {
                                        format!(
                                            "✓ Plan exportado en '{}' ({} ops, ⚠ {} destructiva(s))",
                                            path, total, destructive
                                        )
                                    } else {
                                        format!(
                                            "✓ Plan de clonado exportado en '{}' ({} operaciones)",
                                            path, total
                                        )
                                    }
                                }
                                Lang::En => {
                                    if destructive > 0 {
                                        format!(
                                            "✓ Plan exported to '{}' ({} ops, ⚠ {} destructive)",
                                            path, total, destructive
                                        )
                                    } else {
                                        format!(
                                            "✓ Clone plan exported to '{}' ({} operation(s))",
                                            path, total
                                        )
                                    }
                                }
                            };
                            app.status_toast = Some((msg, false));
                        }
                        Err(e) => {
                            app.status_toast = Some((format!("✗ {}", e), true));
                        }
                    }
                } else {
                    app.trigger_export_clone_plan(std::path::PathBuf::from(trimmed));
                }
            }
        }
        TextInputKind::ImportClonePlanPath => {
            if !trimmed.is_empty() {
                if let Some(ref site) = app.current_site {
                    match crate::clone_plan::load_and_validate_clone_plan(
                        std::path::Path::new(&trimmed),
                        Some(&site.url),
                    ) {
                        Ok(plan) => {
                            let destructive_count = plan.summary.destructive_ops;
                            if destructive_count > 0 || plan.mode == CloneMode::Destructive {
                                app.modal = Modal::ConfirmDestructiveCloneImport {
                                    plan_path: trimmed,
                                    source_url: plan.source_site,
                                    target_url: plan.target_site,
                                    ops: plan.ops,
                                    destructive_count,
                                    typed_confirm: String::new(),
                                };
                            } else {
                                let count = plan.ops.len();
                                app.staging.ops.extend(plan.ops);
                                app.last_staging_source = format!("CLONE_PLAN:{}", trimmed);
                                app.tab = WorkspaceTab::StagingAndHistory;
                                app.focus = PaneFocus::Left;
                                app.status_toast = Some((
                                    match app.lang {
                                        Lang::Es => format!(
                                            "✓ Plan importado en Staging ({} operaciones). Revisa y pulsa 'A' para Aplicar.",
                                            count
                                        ),
                                        Lang::En => format!(
                                            "✓ Clone plan imported to Staging ({} operation(s)). Review and press 'A' to Apply.",
                                            count
                                        ),
                                    },
                                    false,
                                ));
                            }
                        }
                        Err(e) => {
                            app.status_toast = Some((format!("✗ {}", e), true));
                        }
                    }
                }
            }
        }
    }
}

fn handle_edit_role_definition_modal_key(app: &mut App, key: KeyEvent) {
    let mut should_close = false;
    let mut queued_op: Option<(StagingOp, String)> = None;

    if let Modal::EditRoleDefinition {
        is_new,
        role_def_id,
        original_name,
        name,
        description,
        order,
        high,
        low,
        cursor,
        editing_field,
    } = &mut app.modal
    {
        if let Some(field) = *editing_field {
            let target = match field {
                RoleEditField::Name => name,
                RoleEditField::Description => description,
            };
            match key.code {
                KeyCode::Enter | KeyCode::Esc => {
                    *editing_field = None;
                }
                KeyCode::Backspace => {
                    target.pop();
                }
                KeyCode::Char(c) => {
                    target.push(c);
                }
                _ => {}
            }
        } else {
            let bits = crate::roles::PERMISSION_BITS;
            match key.code {
                KeyCode::Esc => {
                    should_close = true;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *cursor = (*cursor + 1).min(bits.len().saturating_sub(1));
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    *cursor = cursor.saturating_sub(1);
                }
                KeyCode::Char(' ') => {
                    if let Some(def) = bits.get(*cursor) {
                        crate::roles::toggle_permission_bit(high, low, def);
                    }
                }
                KeyCode::Char('n') => {
                    *editing_field = Some(RoleEditField::Name);
                }
                KeyCode::Char('d') => {
                    *editing_field = Some(RoleEditField::Description);
                }
                KeyCode::Enter => {
                    let clean_name = name.trim().to_string();
                    if clean_name.is_empty() {
                        app.status_toast = Some((
                            app.lang
                                .tr(
                                    "El nombre del nivel de permiso no puede estar vacío (pulsa 'n' para editarlo)",
                                    "Permission level name cannot be empty (press 'n' to edit it)",
                                )
                                .to_string(),
                            true,
                        ));
                    } else if let Some(ref site) = app.current_site {
                        let op = if *is_new {
                            StagingOp::CreateRoleDefinition {
                                site_url: site.url.clone(),
                                role_name: clean_name.clone(),
                                description: description.clone(),
                                order: *order,
                                base_permissions_high: *high,
                                base_permissions_low: *low,
                            }
                        } else {
                            let new_name = if clean_name == *original_name {
                                None
                            } else {
                                Some(clean_name.clone())
                            };
                            StagingOp::UpdateRoleDefinition {
                                site_url: site.url.clone(),
                                role_def_id: *role_def_id,
                                role_name: original_name.clone(),
                                new_name,
                                description: description.clone(),
                                order: *order,
                                base_permissions_high: *high,
                                base_permissions_low: *low,
                            }
                        };
                        queued_op = Some((op, clean_name));
                        should_close = true;
                    }
                }
                _ => {}
            }
        }
    }

    if let Some((op, clean_name)) = queued_op {
        app.staging.push(op);
        app.status_toast = Some((
            match app.lang {
                Lang::Es => format!(
                    "Nivel de permiso '{}' encolado en Staging (pulsa A para aplicar)",
                    clean_name
                ),
                Lang::En => format!(
                    "Permission level '{}' queued in Staging (press A to apply)",
                    clean_name
                ),
            },
            false,
        ));
    }
    if should_close {
        app.modal = Modal::None;
    }
}

fn apply_sync_menu_choice(app: &mut App, scope: SyncMenuScope, choice: usize) {
    match (scope, choice) {
        (SyncMenuScope::SelectedLibrary, 0) => app.toggle_selected_library_offline_sync(),
        (SyncMenuScope::SelectedLibrary, 1) => app.toggle_selected_library_onedrive_shortcuts(),
        (SyncMenuScope::SelectedLibrary, _) => app.toggle_selected_library_sync_and_shortcuts(),
        (SyncMenuScope::SiteAndLibraries, 0) => app.toggle_site_and_libraries_offline_sync(),
        (SyncMenuScope::SiteAndLibraries, 1) => app.toggle_site_and_libraries_onedrive_shortcuts(),
        (SyncMenuScope::SiteAndLibraries, 2) => app.toggle_site_members_can_share(),
        (SyncMenuScope::SiteAndLibraries, 3) => app.toggle_site_members_manage_lists(),
        (SyncMenuScope::SiteAndLibraries, _) => app.toggle_site_all_controls(),
    }
}
