use crate::app::{App, Modal, PaneFocus, TextInputKind, WorkspaceTab};
use crate::i18n::Lang;
use crate::models::{CloneMode, StagingOp};

pub(super) fn submit_text_input_modal(app: &mut App, trimmed: String, kind: TextInputKind) {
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
        TextInputKind::ExportGroupMembersFilePath { all_groups } => {
            if !trimmed.is_empty() {
                app.trigger_export_group_members(trimmed, all_groups);
            }
        }
        TextInputKind::ExportUserPermissionsFilePath => {
            if !trimmed.is_empty() {
                if let Some(ref rep) = app.info_perm_report {
                    match crate::group_export::write_user_permissions_export(
                        rep,
                        std::path::Path::new(&trimmed),
                        None,
                    ) {
                        Ok(sum) => {
                            app.status_toast = Some((
                                match app.lang {
                                    Lang::Es => format!(
                                        "✓ Exportadas {} fila(s) en '{}' [{}]",
                                        sum.rows_written,
                                        sum.path,
                                        sum.format.as_str()
                                    ),
                                    Lang::En => format!(
                                        "✓ Exported {} row(s) to '{}' [{}]",
                                        sum.rows_written,
                                        sum.path,
                                        sum.format.as_str()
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
    }
}

