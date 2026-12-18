use crate::app::{
    App, InfoSection, Modal, PaneFocus, RecycleBinSortBy, RecycleBinStageFilter,
    RecycleBinTypeFilter, RoleEditField, TextInputKind,
};
use crate::i18n::Lang;
use crate::models::StagingOp;
use crossterm::event::{KeyCode, KeyEvent};

pub(super) fn handle_tab_site_info_keys(app: &mut App, key: KeyEvent) {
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
                        super::move_list_index(app.info_storage_selected_idx, len, key.code);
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
            KeyCode::Char('f') => {
                app.info_perm_include_folders = !app.info_perm_include_folders;
                if !app.info_perm_include_folders {
                    app.info_perm_include_inherited = false;
                }
                if !app.info_perm_user_query.trim().is_empty() {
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
            }
            KeyCode::Char('i') => {
                app.info_perm_include_inherited = !app.info_perm_include_inherited;
                if app.info_perm_include_inherited {
                    app.info_perm_include_folders = true;
                }
                if !app.info_perm_user_query.trim().is_empty() {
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
            }
            KeyCode::Char('e') => {
                if let Some(ref rep) = app.info_perm_report {
                    let user_slug = if rep.user_email.trim().is_empty() {
                        rep.user_title.as_str()
                    } else {
                        rep.user_email.as_str()
                    };
                    let default_path = crate::group_export::default_user_perms_export_filename(
                        &rep.site_url,
                        user_slug,
                    );
                    app.modal = Modal::TextInput {
                        title: app
                            .lang
                            .tr(
                                "Exportar Permisos de Usuario",
                                "Export User Permissions",
                            )
                            .to_string(),
                        prompt: app
                            .lang
                            .tr(
                                "Ruta del fichero de salida (.csv o .json):",
                                "Output file path (.csv or .json):",
                            )
                            .to_string(),
                        value: default_path,
                        kind: TextInputKind::ExportUserPermissionsFilePath,
                    };
                } else {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "Comprueba primero los permisos de un usuario (pulsa 'u')",
                                "Check a user's permissions first (press 'u')",
                            )
                            .to_string(),
                        true,
                    ));
                }
            }
            KeyCode::Char('m') => {
                if let Some(ref rep) = app.info_perm_report {
                    let default_subject = crate::access_email::default_access_email_subject(
                        &rep.site_url,
                        app.lang,
                    );
                    app.modal = Modal::ConfirmSendAccessEmail {
                        to: rep.user_email.clone(),
                        cc: String::new(),
                        subject: default_subject,
                        method: crate::access_email::EmailSendMethod::Auto,
                        active_field: 0,
                    };
                } else {
                    app.status_toast = Some((
                        app.lang
                            .tr(
                                "Comprueba primero los permisos de un usuario (pulsa 'u')",
                                "Check a user's permissions first (press 'u')",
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
                        super::move_list_index(app.info_recycle_bin_selected_idx, len, key.code);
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

