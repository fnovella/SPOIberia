use crate::app::{
    App, FolderAccessStatus, FolderAddGroupPicker, Modal, PaneFocus, RoleEditField, SyncMenuScope,
    TextInputKind, WorkspaceTab, STANDARD_ROLES,
};
use crate::i18n::Lang;
use crate::models::{analyze_permission_change_impact, StagingOp};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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
                            super::move_list_index(picker.selected_group_idx, filtered.len(), key.code);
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
                selected_idx = super::move_list_index(selected_idx, rows.len(), key.code);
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

pub(super) fn handle_modal_key(app: &mut App, key: KeyEvent) {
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
                super::text_submit::submit_text_input_modal(app, trimmed, kind);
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
                    *selected_idx = super::move_list_index(*selected_idx, results.len(), key.code);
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
                    *selected_idx = super::move_list_index(*selected_idx, results.len(), key.code);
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
                    *selected_idx = super::move_list_index(*selected_idx, roles.len(), key.code);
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
                super::workspace::queue_reset_folder_inheritance(app, library_title, relative_folder_path);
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
        Modal::ConfirmDeleteGroup {
            site_url,
            group_id,
            group_title,
        } => {
            if is_cancel_key(key.code) {
                app.modal = Modal::None;
            } else if is_confirm_key(key.code, app.lang) {
                let site_url = site_url.clone();
                let group_id = *group_id;
                let group_title = group_title.clone();
                app.modal = Modal::None;
                app.staging.push(StagingOp::DeleteGroup {
                    site_url,
                    group_id,
                    group_title: group_title.clone(),
                });
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "Encolado borrado del grupo '{}'. Pulsa 'A' para Aplicar.",
                            group_title
                        ),
                        Lang::En => format!(
                            "Queued deletion of group '{}'. Press 'A' to Apply.",
                            group_title
                        ),
                    },
                    false,
                ));
            }
        }
        Modal::ConfirmDeleteLibrary {
            site_url,
            library_id,
            library_title,
            ..
        } => {
            if is_cancel_key(key.code) {
                app.modal = Modal::None;
            } else if is_confirm_key(key.code, app.lang) {
                let site_url = site_url.clone();
                let library_id = library_id.clone();
                let library_title = library_title.clone();
                app.modal = Modal::None;
                app.staging.push(StagingOp::DeleteLibrary {
                    site_url,
                    library_id,
                    library_title: library_title.clone(),
                });
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "Encolado borrado de la biblioteca '{}'. Pulsa 'A' para Aplicar.",
                            library_title
                        ),
                        Lang::En => format!(
                            "Queued deletion of library '{}'. Press 'A' to Apply.",
                            library_title
                        ),
                    },
                    false,
                ));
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
        Modal::ConfirmSendAccessEmail {
            to,
            cc,
            subject,
            method,
            active_field,
        } => match key.code {
            KeyCode::Esc => {
                app.modal = Modal::None;
            }
            KeyCode::Tab | KeyCode::Down => {
                *active_field = (*active_field + 1) % 4;
            }
            KeyCode::BackTab | KeyCode::Up => {
                *active_field = (*active_field + 3) % 4;
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if *active_field == 3 => {
                *method = method.cycle();
            }
            KeyCode::Backspace => match *active_field {
                0 => {
                    to.pop();
                }
                1 => {
                    cc.pop();
                }
                2 => {
                    subject.pop();
                }
                _ => {}
            },
            KeyCode::Enter => {
                let to_val = to.clone();
                let cc_val = cc.clone();
                let subject_val = subject.clone();
                let method_val = *method;
                app.modal = Modal::None;
                app.trigger_send_access_email(to_val, cc_val, subject_val, method_val);
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                match *active_field {
                    0 => to.push(c),
                    1 => cc.push(c),
                    2 => subject.push(c),
                    _ => {}
                }
            }
            _ => {}
        },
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
                    exec.selected_idx = super::move_list_index(exec.selected_idx, total, key.code);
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
