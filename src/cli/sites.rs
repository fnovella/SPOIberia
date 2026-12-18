use super::output::{print_output, truncate};
use super::{CliContext, SitesCommand, UsersCommand};
use crate::models::{format_bytes, StagingOp};
use crate::staging::StagingQueue;
use anyhow::Result;

pub(super) async fn run_sites_command(ctx: &CliContext, action: &SitesCommand) -> Result<()> {
    match action {
        SitesCommand::List {
            search,
            role,
            cached,
        } => {
            let mut sites = if *cached {
                ctx.db.load_cached_sites()?
            } else {
                let discovered = ctx.spo
                    .discover_admin_and_owner_sites(&ctx.graph, search.as_deref())
                    .await?;
                let _ = ctx.db.save_cached_sites(&discovered);
                discovered
            };
            sites.retain(|s| s.role.matches_filter(role));
            print_output(&sites, ctx.format, || {
                println!("{:<14} | {:<38} | URL", "ROL", "TÍTULO");
                println!("{}", "-".repeat(95));
                for s in &sites {
                    println!("{:<14} | {:<38} | {}", s.role.badge(), truncate(&s.title, 38), s.url);
                }
            })?;
        }
        SitesCommand::Check { site } => {
            let checked = ctx.spo.check_user_site_role(site).await?;
            print_output(&checked, ctx.format, || match &checked {
                Some(s) => println!("✓ Tienes acceso de {} en '{}' ({})", s.role.badge(), s.title, s.url),
                None => println!("✗ No eres Administrador ni Propietario en '{}'", site),
            })?;
        }
        SitesCommand::Admins { site } => {
            let (admins_res, groups_res, m365_res) = tokio::join!(
                ctx.spo.get_site_collection_admins(site),
                ctx.spo.get_site_groups(site),
                ctx.spo.get_site_m365_group_id(site)
            );
            let site_collection_admins = admins_res?;
            let groups = groups_res.unwrap_or_default();
            let owner_grp = groups
                .into_iter()
                .find(|g| g.kind == crate::models::GroupKind::AssociatedOwner);
            let (associated_owner_group_title, associated_owner_members) = match owner_grp {
                Some(g) => {
                    let members = ctx.spo.get_group_members(site, g.id).await.unwrap_or_default();
                    (Some(g.title), members)
                }
                None => (None, Vec::new()),
            };
            let m365_group_id = m365_res.ok().flatten();
            let m365_group_owners = match m365_group_id.as_deref() {
                Some(gid) => ctx.graph.get_m365_group_owners(gid).await.unwrap_or_default(),
                None => Vec::new(),
            };
            let report = crate::models::SiteAdminsReport {
                site_url: site.trim_end_matches('/').to_string(),
                site_collection_admins,
                associated_owner_group_title,
                associated_owner_members,
                m365_group_id,
                m365_group_owners,
            };
            print_output(&report, ctx.format, || {
                println!("Sitio: {}", report.site_url);
                println!("\n[Administradores de colección de sitios (SCA)] ({})", report.site_collection_admins.len());
                for u in &report.site_collection_admins {
                    println!("  - {} <{}> (id={})", u.title, u.clean_identifier(), u.id);
                }
                if let Some(ref grp_title) = report.associated_owner_group_title {
                    println!("\n[Grupo Propietarios SharePoint: '{}'] ({})", grp_title, report.associated_owner_members.len());
                    for u in &report.associated_owner_members {
                        println!("  - {} <{}> (id={})", u.title, u.clean_identifier(), u.id);
                    }
                }
                if let Some(ref gid) = report.m365_group_id {
                    println!("\n[Propietarios del Grupo M365 ({})] ({})", gid, report.m365_group_owners.len());
                    for u in &report.m365_group_owners {
                        println!("  - {} <{}>", u.display_name, u.identifier());
                    }
                }
            })?;
        }
        SitesCommand::Storage {
            site,
            library,
            path,
        } => {
            if path.is_some() && library.is_none() {
                return Err(anyhow::anyhow!(
                    "Debes especificar --library cuando uses --path"
                ));
            }
            let metrics = ctx.spo
                .get_site_storage_metrics(site, library.as_deref(), path.as_deref())
                .await?;
            print_output(&metrics, ctx.format, || {
                println!("Sitio:   {}", metrics.site_url);
                println!("Ámbito:  {}", metrics.scope_label);
                let used_str = metrics
                    .storage_used_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| "N/D".to_string());
                let quota_str = metrics
                    .storage_quota_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| "N/D".to_string());
                let pct_str = metrics
                    .storage_percentage_used
                    .map(|p| format!("{:.2}%", p))
                    .unwrap_or_else(|| "N/D".to_string());
                println!(
                    "Uso del sitio: {} / {} ({})",
                    used_str, quota_str, pct_str
                );
                if let (Some(rb_bytes), Some(rb_cnt)) =
                    (metrics.recycle_bin_bytes, metrics.recycle_bin_item_count)
                {
                    println!(
                        "Papelera: {} ({} elementos)",
                        format_bytes(rb_bytes),
                        rb_cnt
                    );
                }
                println!(
                    "Total ámbito actual: {}",
                    format_bytes(metrics.current_scope_total_bytes)
                );
                for w in &metrics.warnings {
                    println!("⚠ {}", w);
                }
                println!("{}", "-".repeat(105));
                println!(
                    "{:<36} | {:>12} | {:>12} | {:>8} | {:>7} | ÚLTIMA MODIF.",
                    "NOMBRE", "TAMAÑO TOTAL", "VERSIONES", "ARCHIVOS", "% ÁMB."
                );
                println!("{}", "-".repeat(105));
                for e in &metrics.entries {
                    println!(
                        "{:<36} | {:>12} | {:>12} | {:>8} | {:>6.1}% | {}",
                        truncate(&e.name, 36),
                        format_bytes(e.total_size_bytes),
                        format_bytes(e.version_overhead_bytes),
                        e.total_file_count,
                        e.percent_of_parent,
                        e.last_modified.as_deref().unwrap_or("-")
                    );
                }
            })?;
        }
        SitesCommand::CheckPermissions {
            site,
            user,
            library,
            path,
            include_folders,
            include_inherited,
            max_depth,
            out,
            export_format,
            send_email,
            email_to,
            email_cc,
            email_subject,
            email_method,
            dry_run,
        } => {
            if path.is_some() && library.is_none() {
                return Err(anyhow::anyhow!(
                    "Debes especificar --library cuando uses --path"
                ));
            }
            let effective_include_folders = *include_folders || *include_inherited || *send_email;
            let report = ctx.spo
                .check_user_permissions_with_folders(
                    site,
                    user,
                    library.as_deref(),
                    path.as_deref(),
                    effective_include_folders,
                    *include_inherited,
                    *max_depth,
                )
                .await?;
            let export_summary = if let Some(out_path) = out {
                Some(crate::group_export::write_user_permissions_export(
                    &report,
                    out_path,
                    export_format.map(Into::into),
                )?)
            } else {
                None
            };
            let email_draft = if *send_email {
                Some(crate::access_email::build_access_email_draft(
                    &report,
                    crate::i18n::Lang::Es,
                    email_to.as_deref(),
                    email_cc.as_deref(),
                    email_subject.as_deref(),
                )?)
            } else {
                None
            };
            let email_result = if let Some(ref draft) = email_draft {
                if *dry_run {
                    None
                } else {
                    Some(
                        crate::access_email::send_access_email(
                            &ctx.graph,
                            &ctx.spo,
                            site,
                            draft,
                            (*email_method).into(),
                        )
                        .await?,
                    )
                }
            } else {
                None
            };
            print_output(&report, ctx.format, || {
                println!("Sitio:           {}", report.site_url);
                println!(
                    "Ámbito:          [{}] {}",
                    report.scope_kind, report.scope_target
                );
                if let Some(uniq) = report.has_unique_role_assignments {
                    println!(
                        "Permisos únicos: {}",
                        if uniq { "Sí (rotos)" } else { "No (heredados)" }
                    );
                }
                println!(
                    "Usuario:         {} ({})",
                    report.user_title, report.user_email
                );
                println!("LoginName:       {}", report.user_login_name);
                println!(
                    "Site Admin:      {}",
                    if report.is_site_admin { "Sí" } else { "No" }
                );
                println!("Nivel efectivo:  {}", report.effective_level_summary);
                println!("{}", "-".repeat(90));
                println!("Otorgado a través de:");
                if report.sources.is_empty() {
                    println!("  (Ninguna asignación directa ni grupo de SharePoint visible)");
                } else {
                    for src in &report.sources {
                        println!(
                            "  - [{}] {} => [{}]",
                            src.source_type,
                            src.source_name,
                            src.roles.join(", ")
                        );
                    }
                }
                if !report.other_user_groups.is_empty() {
                    println!("Otros grupos del usuario (sin rol directo en este ámbito):");
                    for grp in &report.other_user_groups {
                        println!("  - {}", grp);
                    }
                }
                if let Some(ref mode) = report.folder_scan_mode {
                    let mode_label = if mode == "all" {
                        "todas las carpetas (incl. heredadas)"
                    } else {
                        "bibliotecas y carpetas con permisos propios"
                    };
                    println!(
                        "Bibliotecas y carpetas con acceso ({} — {}):",
                        report.accessible_folders.len(),
                        mode_label
                    );
                    if report.accessible_folders.is_empty() {
                        println!("  (Ninguna biblioteca o carpeta con acceso)");
                    } else {
                        for entry in &report.accessible_folders {
                            let tag = if !entry.has_access {
                                "[Revocada]"
                            } else if entry.scope_kind == "Library" {
                                "[Biblioteca]"
                            } else if entry.has_unique_permissions {
                                "[Única]"
                            } else {
                                "[Heredada]"
                            };
                            let target = if entry.relative_path.is_empty() {
                                entry.library.clone()
                            } else {
                                format!("{}/{}", entry.library, entry.relative_path)
                            };
                            let via = if entry.granted_via.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", entry.granted_via.join(", "))
                            };
                            println!(
                                "  - {:<12} {:<45} => {}{}",
                                tag, target, entry.effective_level, via
                            );
                        }
                    }
                }
                println!("Permisos decodificados:");
                if report.effective_permissions.is_empty() {
                    println!("  (Ninguno)");
                } else {
                    println!("  {}", report.effective_permissions.join(", "));
                }
                for n in &report.notes {
                    println!("ℹ {}", n);
                }
                if let Some(ref sum) = export_summary {
                    println!(
                        "✓ Exportadas {} fila(s) en '{}' [{}].",
                        sum.rows_written,
                        sum.path,
                        sum.format.as_str()
                    );
                }
                if let Some(ref draft) = email_draft {
                    println!("{}", "-".repeat(90));
                    if let Some(ref res) = email_result {
                        println!(
                            "✓ Correo enviado a [{}] vía {} (Asunto: '{}').",
                            res.to.join(", "),
                            res.method_used,
                            res.subject
                        );
                        if let Some(ref note) = res.fallback_note {
                            println!("ℹ {}", note);
                        }
                    } else {
                        println!(
                            "[DRY-RUN] Vista previa del correo (método: {}):",
                            crate::access_email::EmailSendMethod::from(*email_method).as_str()
                        );
                        println!("  Para:   {}", draft.to.join(", "));
                        if !draft.cc.is_empty() {
                            println!("  CC:     {}", draft.cc.join(", "));
                        }
                        println!("  Asunto: {}", draft.subject);
                        println!("{}", draft.plain_preview);
                    }
                }
            })?;
        }
        SitesCommand::RecycleBin {
            site,
            stage,
            item_type,
            search,
        } => {
            let mut report = ctx.spo.get_recycle_bin_items(site).await?;
            let stage_norm = stage.trim().to_lowercase();
            let type_norm = item_type.trim().to_lowercase();
            let q = search
                .as_deref()
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_default();

            report.items.retain(|item| {
                let stage_ok = match stage_norm.as_str() {
                    "1" | "first" | "firststage" => item.item_state == 1,
                    "2" | "second" | "secondstage" => item.item_state == 2,
                    _ => true,
                };
                if !stage_ok {
                    return false;
                }
                let type_ok = match type_norm.as_str() {
                    "folder" | "folders" | "carpeta" | "carpetas" => item.is_folder,
                    "file" | "files" | "fichero" | "ficheros" | "archivo" | "archivos" => {
                        !item.is_folder
                    }
                    _ => true,
                };
                if !type_ok {
                    return false;
                }
                q.is_empty()
                    || item.leaf_name.to_lowercase().contains(&q)
                    || item.title.to_lowercase().contains(&q)
                    || item.dir_name.to_lowercase().contains(&q)
                    || item.deleted_by_name.to_lowercase().contains(&q)
                    || item.deleted_by_email.to_lowercase().contains(&q)
            });
            report.total_items = report.items.len();
            report.total_size_bytes = report.items.iter().map(|i| i.size_bytes).sum();
            report.first_stage_count =
                report.items.iter().filter(|i| i.item_state == 1).count();
            report.second_stage_count =
                report.items.iter().filter(|i| i.item_state == 2).count();

            print_output(&report, ctx.format, || {
                println!(
                    "Papelera de reciclaje [{}] — {} ({} elemento(s), {})",
                    report.scope,
                    report.site_url,
                    report.total_items,
                    crate::models::format_bytes(report.total_size_bytes)
                );
                println!("{}", "-".repeat(110));
                println!(
                    "{:<36} | {:<7} | {:<4} | {:<10} | {:<28} | RUTA ORIGINAL",
                    "ID", "TIPO", "ETAPA", "TAMAÑO", "NOMBRE"
                );
                println!("{}", "-".repeat(110));
                for item in &report.items {
                    println!(
                        "{:<36} | {:<7} | {:<4} | {:<10} | {:<28} | {}",
                        item.id,
                        item.item_type_label,
                        if item.item_state == 2 { "2ª" } else { "1ª" },
                        crate::models::format_bytes(item.size_bytes),
                        truncate(&item.leaf_name, 28),
                        item.dir_name
                    );
                }
            })?;
        }
        SitesCommand::RestoreRecycleBin { site, ids, dry_run } => {
            if *dry_run {
                let preview = serde_json::json!({
                    "status": "DRY_RUN",
                    "site": site,
                    "ids": ids,
                });
                print_output(&preview, ctx.format, || {
                    println!(
                        "[DRY-RUN] Se restaurarían {} elemento(s) de la papelera en '{}': {:?}",
                        ids.len(),
                        site,
                        ids
                    );
                })?;
                return Ok(());
            }

            let mut restored = Vec::new();
            let mut failed = Vec::new();
            for id in ids {
                match ctx.spo.restore_recycle_bin_item(site, id).await {
                    Ok(()) => restored.push(id.clone()),
                    Err(e) => failed.push(serde_json::json!({
                        "id": id,
                        "error": e.to_string(),
                    })),
                }
            }
            let result = serde_json::json!({
                "site": site,
                "restored_count": restored.len(),
                "restored_ids": restored,
                "failed": failed,
            });
            print_output(&result, ctx.format, || {
                println!(
                    "Restaurados: {}, con error: {}",
                    restored.len(),
                    failed.len()
                );
                for f in &failed {
                    println!("  ✗ {}", f);
                }
            })?;
            if !failed.is_empty() {
                return Err(anyhow::anyhow!(
                    "Algunos elementos no pudieron restaurarse ({} errores)",
                    failed.len()
                ));
            }
        }
        SitesCommand::CopyHomepage {
            source_site,
            target_site,
            no_overwrite,
            note,
            dry_run,
        } => {
            let mut q = StagingQueue::new();
            q.push(StagingOp::CopyHomePage {
                source_site_url: source_site.clone(),
                target_site_url: target_site.clone(),
                overwrite: !*no_overwrite,
            });
            ctx.apply_and_print(&q, target_site, "CLI_COPY_HOMEPAGE", note.as_deref(), *dry_run)
            .await?;
        }
    }
    Ok(())
}

pub(super) async fn run_users_command(ctx: &CliContext, action: &UsersCommand) -> Result<()> {
    match action {
        UsersCommand::Search { query, site } => {
            let mut users = ctx.graph.search_directory_users(query).await.unwrap_or_default();
            if users.is_empty() {
                if let Some(s_url) = site {
                    users = ctx.spo.search_people_picker(s_url, query).await.unwrap_or_default();
                }
            }
            print_output(&users, ctx.format, || {
                println!("{:<32} | {:<38} | DEPARTAMENTO / PUESTO", "NOMBRE", "UPN / EMAIL");
                println!("{}", "-".repeat(95));
                for u in &users {
                    let meta = format!(
                        "{} / {}",
                        u.department.as_deref().unwrap_or("-"),
                        u.job_title.as_deref().unwrap_or("-")
                    );
                    println!("{:<32} | {:<38} | {}", truncate(&u.display_name, 32), truncate(u.identifier(), 38), meta);
                }
            })?;
        }
    }
    Ok(())
}
