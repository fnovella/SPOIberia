use super::output::{print_execution_report, print_output};
use super::{CliContext, CloneModeArg, Commands, OutputFormat};
use crate::clone_log::{CloneExecutionState, ExecutionProgressEvent};
use crate::cloner::SiteClonerEngine;
use crate::models::{CloneConfig, CloneMode};
use anyhow::Result;

pub(super) async fn run_clone_command(ctx: &CliContext, cmd: &Commands) -> Result<()> {
    let Commands::Clone {
        source_site,
        target_site,
        libraries,
        target_base_folder,
        skip_groups,
        skip_files,
        skip_unique_permissions,
        overwrite,
        include_homepage,
        mode,
        confirm_destructive,
        note,
        dry_run,
        log_file,
        export_plan,
        from_plan,
    } = cmd
    else {
        unreachable!();
    };
    if export_plan.is_some() && from_plan.is_some() {
        anyhow::bail!("No puedes combinar `--export-plan` y `--from-plan` en el mismo comando.");
    }

    let (q, resolved_source, resolved_target, src_tag, resolved_note) = if let Some(plan_path) = from_plan {
        let plan = crate::clone_plan::load_and_validate_clone_plan(
            plan_path,
            target_site.as_deref(),
        )?;
        let destructive_count = plan.summary.destructive_ops;
        let is_destructive = destructive_count > 0 || plan.mode == CloneMode::Destructive;
        if is_destructive {
            if !*dry_run && !*confirm_destructive {
                anyhow::bail!(
                    "⚠ MODO DESTRUCTIVO EN PLAN IMPORTADO: el plan '{}' contiene {} operación(es) destructiva(s) sobre '{}' (no reversible por Rollback). Revisa primero con `--dry-run` y añade `--confirm-destructive` para ejecutarlo.",
                    plan_path.display(),
                    destructive_count,
                    plan.target_site
                );
            }
            eprintln!(
                "⚠ ADVERTENCIA [PLAN DESTRUCTIVO]: El plan '{}' incluye {} operación(es) destructiva(s) sobre '{}'.",
                plan_path.display(),
                destructive_count,
                plan.target_site
            );
        }
        let src = plan.source_site.clone();
        let tgt = plan.target_site.clone();
        let plan_note = note.clone().or_else(|| plan.note.clone());
        let tag = format!("CLONE_PLAN:{}", plan_path.display());
        (plan.into_queue(), src, tgt, tag, plan_note)
    } else {
        let source_site = source_site
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("Debes indicar `--source-site <URL>` (o usar `--from-plan <FICHERO>`)."))?
            .to_string();
        let target_site = target_site
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("Debes indicar `--target-site <URL>` (o usar `--from-plan <FICHERO>`)."))?
            .to_string();

        if *mode == CloneModeArg::Destructive {
            if !*dry_run && export_plan.is_none() && !*confirm_destructive {
                anyhow::bail!(
                    "⚠ MODO DESTRUCTIVO: esta operación ELIMINARÁ bibliotecas, carpetas, archivos, grupos y usuarios existentes en '{}' antes de clonar (no reversible por Rollback). Revisa primero el plan con `--dry-run` y añade `--confirm-destructive` para ejecutarlo.",
                    target_site
                );
            }
            eprintln!(
                "⚠ ADVERTENCIA [MODO DESTRUCTIVO]: Se eliminarán bibliotecas, carpetas, archivos, grupos y usuarios existentes en '{}' antes de clonar.",
                target_site
            );
        }

        let libs_filter = if libraries.trim().eq_ignore_ascii_case("all") {
            None
        } else {
            Some(
                libraries
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
            )
        };

        let cfg = CloneConfig {
            source_site_url: source_site.clone(),
            target_site_url: target_site.clone(),
            libraries_filter: libs_filter,
            target_base_folder: target_base_folder.clone(),
            include_groups: !skip_groups,
            include_files: !skip_files,
            include_unique_permissions: !skip_unique_permissions,
            include_homepage: *include_homepage,
            overwrite: *overwrite,
            note: note.clone(),
            mode: match mode {
                CloneModeArg::Additive => CloneMode::Additive,
                CloneModeArg::Destructive => CloneMode::Destructive,
            },
            current_actor_upn: Some(ctx.actor_upn.clone()),
        };

        let cloner = SiteClonerEngine::new(ctx.spo.clone());
        let q = cloner.plan_clone(&cfg).await?;

        if let Some(export_path) = export_plan {
            let plan = crate::clone_plan::ClonePlanFile::from_queue(
                source_site.clone(),
                target_site.clone(),
                cfg.mode,
                note.clone(),
                &q,
            );
            let saved_path = crate::clone_plan::export_clone_plan_to_file(export_path, &plan)?;
            print_output(&plan, ctx.format, || {
                println!(
                    "✓ Plan de clonado exportado en '{}' ({} operaciones: {} grupos, {} roles, {} bibliotecas, {} carpetas/archivos, {} permisos, {} ajustes)",
                    saved_path,
                    plan.summary.total_ops,
                    plan.summary.groups,
                    plan.summary.roles,
                    plan.summary.libraries,
                    plan.summary.folders_and_files,
                    plan.summary.folder_permissions,
                    plan.summary.settings
                );
                if plan.summary.destructive_ops > 0 {
                    println!(
                        "⚠ El plan contiene {} operación(es) destructiva(s) (requerirá `--confirm-destructive` al ejecutar con `--from-plan`).",
                        plan.summary.destructive_ops
                    );
                }
            })?;
            return Ok(());
        }

        let tag = format!("SITE_CLONE:{}", source_site);
        (q, source_site, target_site, tag, note.clone())
    };

    if *dry_run {
        let report = ctx.executor
            .apply_queue_with_progress(
                &q,
                &ctx.actor_upn,
                &resolved_target,
                &resolved_target,
                &src_tag,
                resolved_note.as_deref(),
                true,
                false,
                ctx.lang,
                None,
            )
            .await?;
        print_execution_report(&report, ctx.format)?;
    } else {
        let exec_state = std::sync::Mutex::new(CloneExecutionState::new(
            resolved_source.clone(),
            resolved_target.clone(),
            resolved_target.clone(),
            ctx.actor_upn.clone(),
            resolved_note.clone(),
            &q.ops,
            ctx.lang,
        ));
        let live_stderr = ctx.format == OutputFormat::Table;
        let progress_cb = |ev: ExecutionProgressEvent| {
            if live_stderr {
                match &ev {
                    ExecutionProgressEvent::StepStarted {
                        seq_order,
                        total_ops,
                        op_type,
                        label,
                    } => {
                        eprintln!(
                            "[{}/{}] ▶ [{}] {}",
                            seq_order, total_ops, op_type, label
                        );
                    }
                    ExecutionProgressEvent::StepExecuted {
                        seq_order,
                        total_ops,
                        succeeded: false,
                        error,
                        ..
                    } => {
                        eprintln!(
                            "[{}/{}] ✗ Error: {}",
                            seq_order,
                            total_ops,
                            error.as_deref().unwrap_or("-")
                        );
                    }
                    ExecutionProgressEvent::StepVerified {
                        seq_order,
                        total_ops,
                        verified,
                        detail,
                        ..
                    } => {
                        let icon = if *verified { "✓" } else { "!" };
                        eprintln!("[{}/{}] {} {}", seq_order, total_ops, icon, detail);
                    }
                    _ => {}
                }
            }
            if let Ok(mut guard) = exec_state.lock() {
                guard.apply_progress_event(ev, ctx.lang);
            }
        };

        let report = ctx.executor
            .apply_queue_with_progress(
                &q,
                &ctx.actor_upn,
                &resolved_target,
                &resolved_target,
                &src_tag,
                resolved_note.as_deref(),
                false,
                true,
                ctx.lang,
                Some(&progress_cb),
            )
            .await?;

        if let Ok(mut guard) = exec_state.lock() {
            guard.mark_finished(&report, ctx.lang);
            if let Some(ref path) = log_file {
                let saved = guard.export_to_file(path, ctx.lang)?;
                if ctx.format == OutputFormat::Table {
                    eprintln!("✓ Log de clonado exportado en '{}'", saved);
                }
            }
        }
        print_execution_report(&report, ctx.format)?;
    }
    Ok(())
}
