use super::output::{print_output, truncate};
use super::{CliContext, GroupsCommand, MembersCommand};
use crate::models::StagingOp;
use crate::staging::StagingQueue;
use anyhow::Result;

pub(super) async fn run_groups_command(ctx: &CliContext, action: &GroupsCommand) -> Result<()> {
    match action {
        GroupsCommand::List { site } => {
            let groups = ctx.spo.get_site_groups(site).await?;
            print_output(&groups, ctx.format, || {
                println!("{:<6} | {:<10} | {:<36} | PERMISOS EN SITIO", "ID", "TIPO", "NOMBRE DEL GRUPO");
                println!("{}", "-".repeat(95));
                for g in &groups {
                    println!(
                        "{:<6} | {:<10} | {:<36} | {}",
                        g.id,
                        g.kind.badge(),
                        truncate(&g.title, 36),
                        g.permission_levels.join(", ")
                    );
                }
            })?;
        }
        GroupsCommand::Members { site, group } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            let members = ctx.spo.get_group_members(site, grp.id).await?;
            print_output(&members, ctx.format, || {
                println!("Miembros de '{}' (Id: {}):", grp.title, grp.id);
                println!("{:<6} | {:<32} | {:<38} | ADMIN", "ID", "NOMBRE", "EMAIL / UPN");
                println!("{}", "-".repeat(90));
                for m in &members {
                    println!(
                        "{:<6} | {:<32} | {:<38} | {}",
                        m.id,
                        truncate(&m.title, 32),
                        truncate(&m.clean_identifier(), 38),
                        if m.is_site_admin { "Sí" } else { "No" }
                    );
                }
            })?;
        }
        GroupsCommand::Create {
            site,
            title,
            description,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            q.push(StagingOp::CreateGroup {
                site_url: site.clone(),
                group_title: title.clone(),
                description: description.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
        GroupsCommand::Grant {
            site,
            group,
            role,
            note,
            dry_run,
        } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            let mut q = StagingQueue::new();
            q.push(StagingOp::AssignSiteRole {
                site_url: site.clone(),
                group_title: grp.title,
                role_name: role.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI_GROUP_GRANT", note.as_deref(), *dry_run)
            .await?;
        }
        GroupsCommand::Revoke {
            site,
            group,
            role,
            note,
            dry_run,
        } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            let mut q = StagingQueue::new();
            q.push(StagingOp::RemoveSiteRole {
                site_url: site.clone(),
                group_title: grp.title,
                role_name: role.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI_GROUP_REVOKE", note.as_deref(), *dry_run)
            .await?;
        }
        GroupsCommand::SetRole {
            site,
            group,
            role,
            note,
            dry_run,
        } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            let mut q = StagingQueue::new();
            let already_has_target = grp
                .permission_levels
                .iter()
                .any(|r| crate::api::spo_folders::role_names_equivalent(r, role));
            if !already_has_target {
                q.push(StagingOp::AssignSiteRole {
                    site_url: site.clone(),
                    group_title: grp.title.clone(),
                    role_name: role.clone(),
                });
            }
            for existing in &grp.permission_levels {
                if !crate::api::spo_folders::role_names_equivalent(existing, role) {
                    q.push(StagingOp::RemoveSiteRole {
                        site_url: site.clone(),
                        group_title: grp.title.clone(),
                        role_name: existing.clone(),
                    });
                }
            }
            if q.is_empty() {
                let msg = format!(
                    "El grupo '{}' ya tiene únicamente el nivel '{}' en '{}'.",
                    grp.title, role, site
                );
                print_output(
                    &serde_json::json!({ "status": "NOOP", "message": msg }),
                    ctx.format,
                    || println!("{}", msg),
                )?;
            } else {
                ctx.apply_and_print(&q, site, "CLI_GROUP_SET_ROLE", note.as_deref(), *dry_run)
                .await?;
            }
        }
        GroupsCommand::Delete {
            site,
            group,
            note,
            dry_run,
        } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            if grp.kind != crate::models::GroupKind::Custom {
                return Err(anyhow::anyhow!(
                    "No se puede eliminar el grupo '{}' ({}): solo se permite borrar grupos custom.",
                    grp.title,
                    grp.kind.badge()
                ));
            }
            let mut q = StagingQueue::new();
            q.push(StagingOp::DeleteGroup {
                site_url: site.clone(),
                group_id: grp.id,
                group_title: grp.title.clone(),
            });
            ctx.apply_and_print(&q, site, "CLI_GROUP_DELETE", note.as_deref(), *dry_run)
                .await?;
        }
        GroupsCommand::Export {
            site,
            groups,
            all,
            include_sca,
            include_empty,
            unique,
            out,
            export_format,
        } => {
            if !*all && groups.is_empty() && !*include_sca {
                return Err(anyhow::anyhow!(
                    "Debes especificar al menos un grupo (--group <NOMBRE_O_ID>), --all o --include-sca."
                ));
            }

            let site_groups = ctx.spo.get_site_groups(site).await?;
            let mut selected_groups = Vec::new();
            let mut seen_ids = std::collections::HashSet::new();

            if *include_sca {
                let sca = crate::group_export::virtual_sca_group();
                seen_ids.insert(sca.id);
                selected_groups.push(sca);
            }

            if *all {
                for g in &site_groups {
                    if seen_ids.insert(g.id) {
                        selected_groups.push(g.clone());
                    }
                }
            }

            for spec in groups {
                if crate::group_export::is_sca_selector(spec) {
                    let sca = crate::group_export::virtual_sca_group();
                    if seen_ids.insert(sca.id) {
                        selected_groups.push(sca);
                    }
                    continue;
                }
                let matched = if let Ok(id) = spec.trim().parse::<i64>() {
                    site_groups.iter().find(|g| g.id == id)
                } else {
                    site_groups
                        .iter()
                        .find(|g| g.title.eq_ignore_ascii_case(spec.trim()))
                };
                let grp = matched.ok_or_else(|| {
                    anyhow::anyhow!(
                        "No se encontró el grupo '{}' en '{}'. Usa `spoiberia groups list --site {}` para ver los grupos disponibles.",
                        spec,
                        site,
                        site
                    )
                })?;
                if seen_ids.insert(grp.id) {
                    selected_groups.push(grp.clone());
                }
            }

            let report =
                crate::group_export::collect_groups_members(&ctx.spo, site, &selected_groups)
                    .await?;
            let opts = crate::group_export::GroupExportOptions {
                include_empty: *include_empty,
                unique: *unique,
            };
            let summary = crate::group_export::write_group_members_export(
                &report,
                out,
                export_format.map(Into::into),
                &opts,
            )?;

            print_output(&summary, ctx.format, || {
                println!(
                    "✓ Exportados {} usuario(s) único(s) ({} fila(s), {} grupo(s)) en '{}' [{}].",
                    summary.unique_users,
                    summary.total_rows,
                    summary.groups_count,
                    summary.path,
                    summary.format.as_str()
                );
            })?;
        }
    }
    Ok(())
}

pub(super) async fn run_members_command(ctx: &CliContext, action: &MembersCommand) -> Result<()> {
    match action {
        MembersCommand::Add {
            site,
            group,
            users,
            note,
            dry_run,
        } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            let mut q = StagingQueue::new();
            for u in users.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                q.push(StagingOp::AddUserToGroup {
                    site_url: site.clone(),
                    group_id: grp.id,
                    group_title: grp.title.clone(),
                    user_identifier: u.to_string(),
                    user_display_name: u.to_string(),
                });
            }
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
        MembersCommand::Remove {
            site,
            group,
            users,
            note,
            dry_run,
        } => {
            let grp = ctx.spo.resolve_group(site, group).await?;
            let mut q = StagingQueue::new();
            for u in users.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                q.push(StagingOp::RemoveUserFromGroup {
                    site_url: site.clone(),
                    group_id: grp.id,
                    group_title: grp.title.clone(),
                    user_id: None,
                    user_identifier: u.to_string(),
                    user_display_name: u.to_string(),
                });
            }
            ctx.apply_and_print(&q, site, "CLI", note.as_deref(), *dry_run)
            .await?;
        }
    }
    Ok(())
}
