use super::output::{print_output, truncate};
use super::sync::{handle_sharing_toggle, print_site_sharing_status_table};
use super::{CliContext, SharingCommand, TxCommand};
use anyhow::Result;
use serde_json::json;

pub(super) async fn run_tx_command(ctx: &CliContext, action: &TxCommand) -> Result<()> {
    match action {
        TxCommand::List { site, limit } => {
            let txs = ctx.db.list_transactions(site.as_deref(), *limit)?;
            print_output(&txs, ctx.format, || {
                println!("{:<6} | {:<20} | {:<10} | {:<12} | RESUMEN", "ID", "FECHA (UTC)", "ESTADO", "ORIGEN");
                println!("{}", "-".repeat(95));
                for t in &txs {
                    let short_date = t.created_at.chars().take(19).collect::<String>();
                    println!(
                        "#{:<5} | {:<20} | {:<10} | {:<12} | {} ({})",
                        t.id, short_date, t.status, truncate(&t.source, 12), t.summary, t.site_url
                    );
                }
            })?;
        }
        TxCommand::Show { tx_id } => {
            let tx = ctx.db.get_transaction(*tx_id)?;
            let ops = ctx.db.get_transaction_operations(*tx_id)?;
            let payload = json!({
                "transaction": tx,
                "operations": ops,
            });
            print_output(&payload, ctx.format, || {
                if let Some(ref t) = tx {
                    println!("Transacción #{} [{}] — {}", t.id, t.status, t.summary);
                    println!("Sitio: {} | Autor: {} | Fecha: {}", t.site_url, t.actor_upn, t.created_at);
                    if let Some(ref n) = t.note {
                        println!("Nota:  {}", n);
                    }
                    println!("{}", "-".repeat(90));
                    for op in &ops {
                        println!(
                            "  Op #{:<4} (seq {:>2}) [{:<8}] {} — {}",
                            op.id, op.seq_order, op.status, op.op_type, op.target_label
                        );
                    }
                } else {
                    println!("No existe la transacción #{}", tx_id);
                }
            })?;
        }
        TxCommand::Revert {
            tx_id,
            op_id,
            dry_run,
        } => {
            let (updated_tx, ops_summary) =
                ctx.executor.revert_transaction(*tx_id, *op_id, *dry_run).await?;
            let payload = json!({
                "transaction": updated_tx,
                "reverted_operations": ops_summary,
                "dry_run": dry_run,
            });
            print_output(&payload, ctx.format, || {
                println!(
                    "Resultado Rollback Transacción #{} -> Estado: {}",
                    updated_tx.id, updated_tx.status
                );
                for s in &ops_summary {
                    println!("  [{:<14}] {}", s.status, s.target);
                }
            })?;
        }
    }
    Ok(())
}

pub(super) async fn run_sharing_command(ctx: &CliContext, action: &SharingCommand) -> Result<()> {
    match action {
        SharingCommand::Status {
            site,
            include_subsites,
        } => {
            let status = ctx.spo.get_site_sharing_status(site, *include_subsites).await?;
            print_output(&status, ctx.format, || {
                print_site_sharing_status_table(&status, 0);
            })?;
        }
        SharingCommand::Disable {
            site,
            include_subsites,
            note,
            dry_run,
        } => {
            handle_sharing_toggle(
                &ctx.spo,
                &ctx.executor,
                &ctx.actor_upn,
                site,
                *include_subsites,
                note,
                *dry_run,
                false,
                ctx.format,
            )
            .await?;
        }
        SharingCommand::Enable {
            site,
            include_subsites,
            note,
            dry_run,
        } => {
            handle_sharing_toggle(
                &ctx.spo,
                &ctx.executor,
                &ctx.actor_upn,
                site,
                *include_subsites,
                note,
                *dry_run,
                true,
                ctx.format,
            )
            .await?;
        }
    }
    Ok(())
}
