use super::output::{print_output, truncate};
use super::{CliContext, FoldersCommand, MatrixCommand};
use crate::importer::MatrixImporter;
use crate::models::{analyze_permission_change_impact, FolderInheritanceSummary, StagingOp};
use crate::staging::StagingQueue;
use anyhow::Result;
use serde_json::json;

pub(super) async fn run_folders_command(ctx: &CliContext, action: &FoldersCommand) -> Result<()> {
    match action {
        FoldersCommand::List {
            site,
            library,
            path,
        } => {
            let (ancestors, folders) = ctx.spo
                .list_folders_with_context(site, library, path.as_deref())
                .await?;
            let inh = FolderInheritanceSummary::from_ancestors(&ancestors, crate::i18n::Lang::Es);
            print_output(&folders, ctx.format, || {
                println!(
                    "Herencia actual: {} | Nivel: {}",
                    inh.inherited_from_label,
                    path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("(Raíz)")
                );
                println!(
                    "{:<34} | {:<22} | PERMISOS EFECTIVOS",
                    "CARPETA (RUTA RELATIVA)", "HERENCIA"
                );
                println!("{}", "-".repeat(100));
                for f in &folders {
                    let perms_source = if f.has_unique_role_assignments {
                        &f.role_assignments
                    } else {
                        &inh.inherited_roles
                    };
                    let perms_str = if perms_source.is_empty() {
                        format!("(Hereda de {})", inh.inherited_from_label)
                    } else {
                        let joined = perms_source
                            .iter()
                            .map(|r| format!("{}: [{}]", r.principal_title, r.roles.join(",")))
                            .collect::<Vec<_>>()
                            .join("; ");
                        if f.has_unique_role_assignments {
                            joined
                        } else {
                            format!("(↳) {}", joined)
                        }
                    };
                    let inherit_col = if f.has_unique_role_assignments {
                        "Sí (Únicos)".to_string()
                    } else {
                        format!("↳ {}", truncate(&inh.inherited_from_label, 19))
                    };
                    println!(
                        "{:<34} | {:<22} | {}",
                        truncate(&f.relative_path, 34),
                        inherit_col,
                        perms_str
                    );
                }
            })?;
        }
        FoldersCommand::Create {
            site,
            library,
            path,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            q.push(StagingOp::CreateFolder {
                site_url: site.clone(),
                library_title: library.clone(),
                relative_folder_path: path.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
        FoldersCommand::Grant {
            site,
            library,
            path,
            group,
            role,
            principal_type,
            create_group,
            no_create_group,
            copy_parent_roles,
            replace_inherited,
            clear_subscopes,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            let should_create_group = *create_group && !*no_create_group;
            let chain = ctx.spo
                .get_folder_inheritance_chain(site, library, Some(path))
                .await
                .ok();
            let already_unique = chain
                .as_ref()
                .and_then(|c| c.last().map(|a| a.has_unique_role_assignments))
                .unwrap_or(false);

            q.push(StagingOp::CreateFolder {
                site_url: site.clone(),
                library_title: library.clone(),
                relative_folder_path: path.clone(),
            });
            if !already_unique || *clear_subscopes {
                q.push(StagingOp::BreakFolderInheritance {
                    site_url: site.clone(),
                    library_title: library.clone(),
                    relative_folder_path: path.clone(),
                    copy_parent_roles: *copy_parent_roles,
                    clear_subscopes: *clear_subscopes,
                });
            }

            for grp in group {
                if should_create_group && principal_type.eq_ignore_ascii_case("SharePointGroup") {
                    q.push(StagingOp::CreateGroup {
                        site_url: site.clone(),
                        group_title: grp.clone(),
                        description: format!("Grupo creado para carpeta {}", path),
                    });
                }

                if *replace_inherited {
                    if let Some(ref chain) = chain {
                        let (target_unique, target_roles, parent_inh) =
                            if let Some(last) = chain.last().filter(|a| !a.relative_path.is_empty())
                            {
                                if last.has_unique_role_assignments {
                                    let p_inh = FolderInheritanceSummary::from_ancestors(
                                        &chain[..chain.len().saturating_sub(1)],
                                        crate::i18n::Lang::Es,
                                    );
                                    (true, last.role_assignments.clone(), p_inh)
                                } else {
                                    (
                                        false,
                                        Vec::new(),
                                        FolderInheritanceSummary::from_ancestors(
                                            chain,
                                            crate::i18n::Lang::Es,
                                        ),
                                    )
                                }
                            } else {
                                (
                                    false,
                                    Vec::new(),
                                    FolderInheritanceSummary::from_ancestors(
                                        chain,
                                        crate::i18n::Lang::Es,
                                    ),
                                )
                            };
                        let impact = analyze_permission_change_impact(
                            target_unique,
                            &target_roles,
                            &parent_inh,
                            grp,
                            role,
                            *copy_parent_roles,
                            *clear_subscopes,
                        );
                        for old_role in impact.conflicting_roles {
                            q.push(StagingOp::RemoveFolderRole {
                                site_url: site.clone(),
                                library_title: library.clone(),
                                relative_folder_path: path.clone(),
                                principal_name: grp.clone(),
                                principal_type: principal_type.clone(),
                                role_name: old_role,
                            });
                        }
                    }
                }

                q.push(StagingOp::AssignFolderRole {
                    site_url: site.clone(),
                    library_title: library.clone(),
                    relative_folder_path: path.clone(),
                    principal_name: grp.clone(),
                    principal_type: principal_type.clone(),
                    role_name: role.clone(),
                    create_group_if_missing: should_create_group,
                });
            }

            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
        FoldersCommand::Permissions {
            site,
            library,
            path,
        } => {
            let sub = if path.trim().is_empty() {
                None
            } else {
                Some(path.as_str())
            };
            let chain = ctx.spo
                .get_folder_inheritance_chain(site, library, sub)
                .await?;
            let target = chain.last().cloned();
            let is_unique = target
                .as_ref()
                .map(|t| t.has_unique_role_assignments)
                .unwrap_or(false);
            let parent_slice = if is_unique && chain.len() > 1 {
                &chain[..chain.len() - 1]
            } else {
                &chain[..]
            };
            let inh =
                FolderInheritanceSummary::from_ancestors(parent_slice, crate::i18n::Lang::Es);
            let effective_roles = if is_unique {
                target
                    .as_ref()
                    .map(|t| t.role_assignments.clone())
                    .unwrap_or_default()
            } else {
                inh.inherited_roles.clone()
            };
            let payload = json!({
                "site_url": site,
                "library": library,
                "path": path,
                "has_unique_role_assignments": is_unique,
                "inherited_from": if is_unique { serde_json::Value::Null } else { json!(inh.inherited_from_label) },
                "effective_roles": effective_roles,
                "ancestors": chain,
            });
            print_output(&payload, ctx.format, || {
                println!(
                    "Carpeta: {}/{} | Herencia rota: {}",
                    library,
                    if path.trim().is_empty() { "(Raíz)" } else { path.trim() },
                    if is_unique { "Sí (Únicos)" } else { "No (Heredados)" }
                );
                if !is_unique {
                    println!("Hereda de: {}", inh.inherited_from_label);
                }
                println!("\nCadena de ancestros:");
                println!("{:<32} | {:<10} | ROLES", "NIVEL", "ÚNICOS");
                println!("{}", "-".repeat(90));
                for anc in &chain {
                    let lvl = if anc.relative_path.is_empty() {
                        format!("[Biblioteca] {}", anc.name)
                    } else {
                        anc.relative_path.clone()
                    };
                    let roles_s = anc
                        .role_assignments
                        .iter()
                        .map(|r| format!("{}: [{}]", r.principal_title, r.roles.join(",")))
                        .collect::<Vec<_>>()
                        .join("; ");
                    println!(
                        "{:<32} | {:<10} | {}",
                        truncate(&lvl, 32),
                        if anc.has_unique_role_assignments { "Sí" } else { "No" },
                        roles_s
                    );
                }
            })?;
        }
        FoldersCommand::Revoke {
            site,
            library,
            path,
            group,
            role,
            principal_type,
            break_inheritance,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            if *break_inheritance {
                let already_unique = ctx.spo
                    .get_folder_inheritance_chain(site, library, Some(path))
                    .await
                    .ok()
                    .and_then(|c| c.last().map(|a| a.has_unique_role_assignments))
                    .unwrap_or(false);
                if !already_unique {
                    q.push(StagingOp::BreakFolderInheritance {
                        site_url: site.clone(),
                        library_title: library.clone(),
                        relative_folder_path: path.clone(),
                        copy_parent_roles: true,
                        clear_subscopes: false,
                    });
                }
            }
            for grp in group {
                q.push(StagingOp::RemoveFolderRole {
                    site_url: site.clone(),
                    library_title: library.clone(),
                    relative_folder_path: path.clone(),
                    principal_name: grp.clone(),
                    principal_type: principal_type.clone(),
                    role_name: role.clone(),
                });
            }
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
        FoldersCommand::Roles { site } => {
            let defs: Vec<_> = ctx.spo
                .get_role_definitions(site)
                .await?
                .into_iter()
                .filter(|rd| rd.role_type_kind != 1 && rd.role_type_kind != 7)
                .collect();
            print_output(&defs, ctx.format, || {
                for rd in &defs {
                    println!("- [{}] {} — {}", rd.id, rd.name, rd.description);
                }
            })?;
        }
        FoldersCommand::ResetInheritance {
            site,
            library,
            path,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            q.push(StagingOp::ResetFolderInheritance {
                site_url: site.clone(),
                library_title: library.clone(),
                relative_folder_path: path.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
    }
    Ok(())
}

pub(super) async fn run_matrix_command(ctx: &CliContext, action: &MatrixCommand) -> Result<()> {
    match action {
        MatrixCommand::Apply {
            site,
            file,
            library,
            note,
            dry_run,
        } => {
            let specs = MatrixImporter::load_from_file(file, library.as_deref())?;
            let q = MatrixImporter::specs_to_staging_queue(site, &specs);
            let src_tag = format!(
                "MATRIX_IMPORT:{}",
                file.file_name().and_then(|n| n.to_str()).unwrap_or("file")
            );
            ctx.apply_and_print(&q, site, &src_tag, note.as_deref(), *dry_run)
            .await?;
        }
        MatrixCommand::Export { site, library, out } => {
            let count =
                MatrixImporter::export_library_permissions_to_file(&ctx.spo, site, library, out)
                    .await?;
            let payload = json!({
                "status": "EXPORTED",
                "site_url": site,
                "library": library,
                "folders_with_unique_permissions": count,
                "output_file": out.display().to_string(),
            });
            print_output(&payload, ctx.format, || {
                println!(
                    "✓ Exportadas {} carpetas con permisos únicos a '{}'",
                    count,
                    out.display()
                );
            })?;
        }
    }
    Ok(())
}
