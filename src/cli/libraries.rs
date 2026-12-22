use super::output::{print_output, truncate};
use super::sync::print_members_library_restriction_table;
use super::{CliContext, LibrariesCommand, MemberManageCommand};
use crate::models::StagingOp;
use crate::staging::StagingQueue;
use anyhow::Result;
use serde_json::json;

pub(super) async fn run_libraries_command(ctx: &CliContext, action: &LibrariesCommand) -> Result<()> {
    match action {
        LibrariesCommand::List { site } => {
            let libs = ctx.spo.get_document_libraries(site).await?;
            print_output(&libs, ctx.format, || {
                println!(
                    "{:<28} | {:<8} | {:<10} | {:<10} | RUTA RELATIVA",
                    "TÍTULO", "ITEMS", "DEFAULT", "SYNC"
                );
                println!("{}", "-".repeat(103));
                for l in &libs {
                    println!(
                        "{:<28} | {:<8} | {:<10} | {:<10} | {}",
                        truncate(&l.title, 28),
                        l.item_count,
                        if l.is_default_documents { "Sí" } else { "No" },
                        if l.exclude_from_offline_client {
                            "Bloqueada"
                        } else {
                            "Activa"
                        },
                        l.server_relative_url
                    );
                }
            })?;
        }
        LibrariesCommand::Create {
            site,
            title,
            description,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            q.push(StagingOp::CreateLibrary {
                site_url: site.clone(),
                library_title: title.clone(),
                description: description.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
        LibrariesCommand::Delete {
            site,
            library,
            confirm_delete,
            note,
            dry_run,
        } => {
            let lib = ctx.spo.resolve_library(site, library).await?;
            if lib.is_default_documents {
                anyhow::bail!(
                    "Por seguridad no se puede eliminar la biblioteca predeterminada '{}' del sitio '{}'.",
                    lib.title,
                    site
                );
            }
            if !*dry_run && !*confirm_delete {
                anyhow::bail!(
                    "Eliminar la biblioteca '{}' ({} ítems) requiere --confirm-delete (o usa --dry-run para previsualizar).",
                    lib.title,
                    lib.item_count
                );
            }
            let mut q = StagingQueue::new();
            q.push(StagingOp::DeleteLibrary {
                site_url: site.clone(),
                library_id: lib.id,
                library_title: lib.title,
            });
            ctx.apply_and_print(&q, site, "CLI_DELETE_LIBRARY", note.as_deref(), *dry_run)
                .await?;
        }
        LibrariesCommand::Permissions { site, library } => {
            let libs = ctx.spo.get_document_libraries(site).await?;
            let lib = libs
                .into_iter()
                .find(|l| {
                    l.title.eq_ignore_ascii_case(library)
                        || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                })
                .ok_or_else(|| {
                    anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                })?;
            let info = ctx.spo
                .get_library_inheritance_info(site, &lib.id, &lib.title, &lib.server_relative_url)
                .await?;
            let payload = json!({
                "site_url": site,
                "library_id": lib.id,
                "library_title": lib.title,
                "server_relative_url": lib.server_relative_url,
                "has_unique_role_assignments": info.has_unique_role_assignments,
                "role_assignments": info.role_assignments,
            });
            print_output(&payload, ctx.format, || {
                println!(
                    "Biblioteca: {} ({})",
                    lib.title, lib.server_relative_url
                );
                println!(
                    "Herencia:   {}",
                    if info.has_unique_role_assignments {
                        "Permisos únicos (herencia rota)"
                    } else {
                        "Heredando del sitio raíz (SP.Web)"
                    }
                );
                println!("{:<32} | {:<16} | ROLES", "PRINCIPAL", "TIPO");
                println!("{}", "-".repeat(76));
                for entry in &info.role_assignments {
                    println!(
                        "{:<32} | {:<16} | {}",
                        truncate(&entry.principal_title, 32),
                        entry.principal_type,
                        entry.roles.join(", ")
                    );
                }
            })?;
        }
        LibrariesCommand::Grant {
            site,
            library,
            group,
            user,
            role,
            copy_parent_roles,
            clear_subscopes,
            replace_inherited,
            no_create_group,
            note,
            dry_run,
        } => {
            if group.is_empty() && user.is_empty() {
                anyhow::bail!(
                    "Debes especificar al menos un `--group` o `--user` para asignar permisos."
                );
            }
            let libs = ctx.spo.get_document_libraries(site).await?;
            let lib = libs
                .into_iter()
                .find(|l| {
                    l.title.eq_ignore_ascii_case(library)
                        || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                })
                .ok_or_else(|| {
                    anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                })?;
            let info = ctx.spo
                .get_library_inheritance_info(site, &lib.id, &lib.title, &lib.server_relative_url)
                .await?;
            let mut q = StagingQueue::new();
            if !info.has_unique_role_assignments {
                q.push(StagingOp::BreakLibraryInheritance {
                    site_url: site.clone(),
                    library_title: lib.title.clone(),
                    copy_parent_roles: *copy_parent_roles,
                    clear_subscopes: *clear_subscopes,
                });
            }
            if *replace_inherited && (info.has_unique_role_assignments || *copy_parent_roles) {
                let targets: Vec<(&String, &str)> = group
                    .iter()
                    .map(|g| (g, "SharePointGroup"))
                    .chain(user.iter().map(|u| (u, "User")))
                    .collect();
                for (principal, ptype) in targets {
                    for existing in &info.role_assignments {
                        if existing.principal_title.eq_ignore_ascii_case(principal)
                            || existing.principal_login_name.eq_ignore_ascii_case(principal)
                        {
                            for old_role in &existing.roles {
                                if !old_role.eq_ignore_ascii_case(role) {
                                    q.push(StagingOp::RemoveLibraryRole {
                                        site_url: site.clone(),
                                        library_title: lib.title.clone(),
                                        principal_name: existing.principal_title.clone(),
                                        principal_type: ptype.to_string(),
                                        role_name: old_role.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            for g in group {
                q.push(StagingOp::AssignLibraryRole {
                    site_url: site.clone(),
                    library_title: lib.title.clone(),
                    principal_name: g.clone(),
                    principal_type: "SharePointGroup".to_string(),
                    role_name: role.clone(),
                    create_group_if_missing: !*no_create_group,
                });
            }
            for u in user {
                q.push(StagingOp::AssignLibraryRole {
                    site_url: site.clone(),
                    library_title: lib.title.clone(),
                    principal_name: u.clone(),
                    principal_type: "User".to_string(),
                    role_name: role.clone(),
                    create_group_if_missing: false,
                });
            }
            ctx.apply_and_print(&q, site, "CLI_LIBRARY_GRANT", note.as_deref(), *dry_run)
            .await?;
        }
        LibrariesCommand::Revoke {
            site,
            library,
            group,
            user,
            role,
            note,
            dry_run,
        } => {
            if group.is_empty() && user.is_empty() {
                anyhow::bail!(
                    "Debes especificar al menos un `--group` o `--user` para revocar permisos."
                );
            }
            let libs = ctx.spo.get_document_libraries(site).await?;
            let lib = libs
                .into_iter()
                .find(|l| {
                    l.title.eq_ignore_ascii_case(library)
                        || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                })
                .ok_or_else(|| {
                    anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                })?;
            let info = ctx.spo
                .get_library_inheritance_info(site, &lib.id, &lib.title, &lib.server_relative_url)
                .await?;
            let mut q = StagingQueue::new();
            if !info.has_unique_role_assignments {
                q.push(StagingOp::BreakLibraryInheritance {
                    site_url: site.clone(),
                    library_title: lib.title.clone(),
                    copy_parent_roles: true,
                    clear_subscopes: false,
                });
            }
            let targets: Vec<(&String, &str)> = group
                .iter()
                .map(|g| (g, "SharePointGroup"))
                .chain(user.iter().map(|u| (u, "User")))
                .collect();
            for (principal, ptype) in targets {
                if let Some(ref specific_role) = role {
                    q.push(StagingOp::RemoveLibraryRole {
                        site_url: site.clone(),
                        library_title: lib.title.clone(),
                        principal_name: principal.clone(),
                        principal_type: ptype.to_string(),
                        role_name: specific_role.clone(),
                    });
                } else {
                    for existing in &info.role_assignments {
                        if existing.principal_title.eq_ignore_ascii_case(principal)
                            || existing.principal_login_name.eq_ignore_ascii_case(principal)
                        {
                            for r in &existing.roles {
                                q.push(StagingOp::RemoveLibraryRole {
                                    site_url: site.clone(),
                                    library_title: lib.title.clone(),
                                    principal_name: existing.principal_title.clone(),
                                    principal_type: ptype.to_string(),
                                    role_name: r.clone(),
                                });
                            }
                        }
                    }
                }
            }
            ctx.apply_and_print(&q, site, "CLI_LIBRARY_REVOKE", note.as_deref(), *dry_run)
            .await?;
        }
        LibrariesCommand::ResetInheritance {
            site,
            library,
            note,
            dry_run,
        } => {
            let libs = ctx.spo.get_document_libraries(site).await?;
            let lib = libs
                .into_iter()
                .find(|l| {
                    l.title.eq_ignore_ascii_case(library)
                        || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                })
                .ok_or_else(|| {
                    anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                })?;
            let mut q = StagingQueue::new();
            q.push(StagingOp::ResetLibraryInheritance {
                site_url: site.clone(),
                library_title: lib.title,
            });
            ctx.apply_and_print(&q, site, "CLI_LIBRARY_RESET_INHERITANCE", note.as_deref(), *dry_run)
            .await?;
        }
        LibrariesCommand::MemberManage { action } => match action {
            MemberManageCommand::Status {
                site,
                include_subsites,
                skip_libraries,
                members_only,
            } => {
                let status = ctx.spo
                    .get_site_members_library_restriction_status(
                        site,
                        *include_subsites,
                        !*skip_libraries,
                        !*members_only,
                    )
                    .await?;
                print_output(&status, ctx.format, || {
                    print_members_library_restriction_table(&status, 0);
                })?;
            }
            MemberManageCommand::Disable {
                site,
                include_subsites,
                skip_libraries,
                members_only,
                note,
                dry_run,
            } => {
                let status = ctx.spo
                    .get_site_members_library_restriction_status(
                        site,
                        *include_subsites,
                        !*skip_libraries,
                        !*members_only,
                    )
                    .await?;
                let mut q = StagingQueue::new();
                crate::api::spo::stage_members_library_restriction_ops(
                    &status,
                    true,
                    !*skip_libraries,
                    !*members_only,
                    &mut q,
                );
                if q.is_empty() {
                    let msg = format!(
                        "Los grupos no-Propietario ya tienen bloqueada la creación/gestión de bibliotecas en '{}'.",
                        site
                    );
                    print_output(
                        &serde_json::json!({ "status": "NOOP", "message": msg }),
                        ctx.format,
                        || println!("{}", msg),
                    )?;
                } else {
                    ctx.apply_and_print(&q, site, "CLI_MEMBERS_RESTRICT_LIBRARIES", note.as_deref(), *dry_run)
                    .await?;
                }
            }
            MemberManageCommand::Enable {
                site,
                include_subsites,
                note,
                dry_run,
            } => {
                let status = ctx.spo
                    .get_site_members_library_restriction_status(
                        site,
                        *include_subsites,
                        false,
                        false,
                    )
                    .await?;
                let mut q = StagingQueue::new();
                crate::api::spo::stage_members_library_restriction_ops(
                    &status, false, false, false, &mut q,
                );
                if q.is_empty() {
                    let msg = format!(
                        "Integrantes ya dispone de permisos de gestión de bibliotecas en '{}'.",
                        site
                    );
                    print_output(
                        &serde_json::json!({ "status": "NOOP", "message": msg }),
                        ctx.format,
                        || println!("{}", msg),
                    )?;
                } else {
                    ctx.apply_and_print(&q, site, "CLI_MEMBERS_ALLOW_LIBRARIES", note.as_deref(), *dry_run)
                    .await?;
                }
            }
        },
    }
    Ok(())
}
