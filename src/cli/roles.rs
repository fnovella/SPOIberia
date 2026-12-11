use super::output::print_output;
use super::{apply_and_print_queue, OutputFormat};
use crate::api::spo::SpoClient;
use crate::models::{SpoRoleDefinition, StagingOp};
use crate::roles::{
    apply_permission_deltas, decode_permission_bits, export_role_definitions_to_file,
    load_role_definitions_from_file, plan_role_definitions_import, RoleDefinitionSpec,
};
use crate::staging::{StagingQueue, TransactionExecutor};
use anyhow::{anyhow, Result};
use clap::Subcommand;
use serde_json::json;
use std::path::PathBuf;

#[derive(Debug, Subcommand)]
pub enum RolesCommand {
    /// Lista los niveles de permiso (RoleDefinitions) del sitio
    List {
        #[arg(long = "site")]
        site: String,
        /// Mostrar solo niveles de permiso personalizados (`RoleTypeKind == 0`)
        #[arg(long = "custom-only")]
        custom_only: bool,
    },
    /// Muestra el detalle y los permisos decodificados de un nivel de permiso
    Show {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "name")]
        name: String,
    },
    /// Crea un nuevo nivel de permiso personalizado (opcionalmente copiando otro existente como plantilla)
    Create {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "name")]
        name: String,
        #[arg(long = "description", default_value = "")]
        description: String,
        /// Nivel de permiso base del sitio a copiar (ej. "Contribute", "Read")
        #[arg(long = "copy-from")]
        copy_from: Option<String>,
        /// Permiso SP.PermissionKind a añadir (repetible o separado por comas)
        #[arg(long = "add-perm", value_delimiter = ',')]
        add_perm: Vec<String>,
        /// Permiso SP.PermissionKind a quitar (repetible o separado por comas)
        #[arg(long = "remove-perm", value_delimiter = ',')]
        remove_perm: Vec<String>,
        #[arg(long = "high")]
        high: Option<u64>,
        #[arg(long = "low")]
        low: Option<u64>,
        #[arg(long = "order", default_value_t = 128)]
        order: i32,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Actualiza un nivel de permiso personalizado existente (nombre, descripción, orden o bits)
    Update {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "name")]
        name: String,
        #[arg(long = "new-name")]
        new_name: Option<String>,
        #[arg(long = "description")]
        description: Option<String>,
        #[arg(long = "add-perm", value_delimiter = ',')]
        add_perm: Vec<String>,
        #[arg(long = "remove-perm", value_delimiter = ',')]
        remove_perm: Vec<String>,
        #[arg(long = "high")]
        high: Option<u64>,
        #[arg(long = "low")]
        low: Option<u64>,
        #[arg(long = "order")]
        order: Option<i32>,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Elimina un nivel de permiso personalizado del sitio (reversible en SQLite)
    Delete {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "name")]
        name: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Exporta los niveles de permiso del sitio a un fichero JSON reutilizable
    Export {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "out")]
        out: PathBuf,
        /// Incluir también los niveles integrados (Built-in) además de los personalizados
        #[arg(long = "include-builtin")]
        include_builtin: bool,
    },
    /// Importa niveles de permiso personalizados desde un fichero JSON
    Import {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "file")]
        file: PathBuf,
        /// Actualizar niveles personalizados si ya existen con el mismo nombre
        #[arg(long = "update-existing")]
        update_existing: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_roles_command(
    spo: &SpoClient,
    executor: &TransactionExecutor,
    actor_upn: &str,
    action: &RolesCommand,
    format: OutputFormat,
) -> Result<()> {
    match action {
        RolesCommand::List { site, custom_only } => {
            let mut defs = spo.get_role_definitions(site).await?;
            if *custom_only {
                defs.retain(|d| d.role_type_kind == 0 && !d.hidden);
            }
            print_output(&defs, format, || {
                println!(
                    "{:<6} {:<10} {:<30} {:<12} {:<12} DESCRIPCIÓN",
                    "ID", "TIPO", "NOMBRE", "HIGH", "LOW"
                );
                for r in &defs {
                    let kind = if r.role_type_kind == 0 {
                        "Custom"
                    } else {
                        "Built-in"
                    };
                    println!(
                        "{:<6} {:<10} {:<30} {:<12} {:<12} {}",
                        r.id, kind, r.name, r.base_permissions_high, r.base_permissions_low, r.description
                    );
                }
            })
        }
        RolesCommand::Show { site, name } => {
            let defs = spo.get_role_definitions(site).await?;
            let found = defs
                .into_iter()
                .find(|d| d.name.trim().eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| anyhow!("No se encontró el nivel de permiso '{}' en '{}'", name, site))?;
            let perms = decode_permission_bits(found.base_permissions_high, found.base_permissions_low);
            let detail = json!({
                "id": found.id,
                "name": found.name,
                "description": found.description,
                "role_type_kind": found.role_type_kind,
                "custom": found.role_type_kind == 0,
                "order": found.order,
                "hidden": found.hidden,
                "base_permissions_high": found.base_permissions_high,
                "base_permissions_low": found.base_permissions_low,
                "permissions": perms,
            });
            print_output(&detail, format, || {
                println!("Nombre:      {} (Id {})", detail["name"].as_str().unwrap_or(""), detail["id"]);
                println!(
                    "Tipo:        {}",
                    if detail["custom"].as_bool().unwrap_or(false) {
                        "Custom"
                    } else {
                        "Built-in"
                    }
                );
                println!("Descripción: {}", detail["description"].as_str().unwrap_or(""));
                println!(
                    "Máscara:     High={}, Low={}, Order={}",
                    detail["base_permissions_high"], detail["base_permissions_low"], detail["order"]
                );
                println!("Permisos:");
                if let Some(arr) = detail["permissions"].as_array() {
                    for p in arr {
                        println!("  - {}", p.as_str().unwrap_or(""));
                    }
                }
            })
        }
        RolesCommand::Create {
            site,
            name,
            description,
            copy_from,
            add_perm,
            remove_perm,
            high,
            low,
            order,
            note,
            dry_run,
        } => {
            let (mut base_h, mut base_l) = if let Some(src_name) = copy_from {
                let defs = spo.get_role_definitions(site).await?;
                let src = defs
                    .iter()
                    .find(|d| d.name.trim().eq_ignore_ascii_case(src_name.trim()))
                    .ok_or_else(|| {
                        anyhow!(
                            "No se encontró el nivel base '{}' en '{}'",
                            src_name,
                            site
                        )
                    })?;
                (src.base_permissions_high, src.base_permissions_low)
            } else {
                (0, 0)
            };
            if let Some(h) = high {
                base_h = *h;
            }
            if let Some(l) = low {
                base_l = *l;
            }
            let (final_h, final_l) =
                apply_permission_deltas(base_h, base_l, add_perm, remove_perm)?;

            let mut q = StagingQueue::new();
            q.push(StagingOp::CreateRoleDefinition {
                site_url: site.clone(),
                role_name: name.trim().to_string(),
                description: description.clone(),
                order: *order,
                base_permissions_high: final_h,
                base_permissions_low: final_l,
            });
            apply_and_print_queue(
                executor,
                &q,
                actor_upn,
                site,
                "CLI_ROLES",
                note.as_deref(),
                *dry_run,
                format,
            )
            .await
        }
        RolesCommand::Update {
            site,
            name,
            new_name,
            description,
            add_perm,
            remove_perm,
            high,
            low,
            order,
            note,
            dry_run,
        } => {
            let defs = spo.get_role_definitions(site).await?;
            let existing: &SpoRoleDefinition = defs
                .iter()
                .find(|d| d.name.trim().eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| anyhow!("No se encontró el nivel de permiso '{}' en '{}'", name, site))?;
            if existing.role_type_kind != 0 {
                return Err(anyhow!(
                    "No se puede modificar el nivel de permiso integrado '{}'",
                    existing.name
                ));
            }
            let base_h = high.unwrap_or(existing.base_permissions_high);
            let base_l = low.unwrap_or(existing.base_permissions_low);
            let (final_h, final_l) =
                apply_permission_deltas(base_h, base_l, add_perm, remove_perm)?;

            let mut q = StagingQueue::new();
            q.push(StagingOp::UpdateRoleDefinition {
                site_url: site.clone(),
                role_def_id: Some(existing.id),
                role_name: existing.name.clone(),
                new_name: new_name.clone(),
                description: description
                    .clone()
                    .unwrap_or_else(|| existing.description.clone()),
                order: order.unwrap_or(existing.order),
                base_permissions_high: final_h,
                base_permissions_low: final_l,
            });
            apply_and_print_queue(
                executor,
                &q,
                actor_upn,
                site,
                "CLI_ROLES",
                note.as_deref(),
                *dry_run,
                format,
            )
            .await
        }
        RolesCommand::Delete {
            site,
            name,
            note,
            dry_run,
        } => {
            let defs = spo.get_role_definitions(site).await?;
            let existing = defs
                .iter()
                .find(|d| d.name.trim().eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| anyhow!("No se encontró el nivel de permiso '{}' en '{}'", name, site))?;
            if existing.role_type_kind != 0 {
                return Err(anyhow!(
                    "No se puede eliminar el nivel de permiso integrado '{}'",
                    existing.name
                ));
            }
            let mut q = StagingQueue::new();
            q.push(StagingOp::DeleteRoleDefinition {
                site_url: site.clone(),
                role_def_id: Some(existing.id),
                role_name: existing.name.clone(),
            });
            apply_and_print_queue(
                executor,
                &q,
                actor_upn,
                site,
                "CLI_ROLES",
                note.as_deref(),
                *dry_run,
                format,
            )
            .await
        }
        RolesCommand::Export {
            site,
            out,
            include_builtin,
        } => {
            let defs = spo.get_role_definitions(site).await?;
            let count = export_role_definitions_to_file(out, site, &defs, *include_builtin)?;
            let summary = json!({
                "status": "OK",
                "site_url": site,
                "exported_count": count,
                "output_file": out.display().to_string(),
                "include_builtin": include_builtin,
            });
            print_output(&summary, format, || {
                println!(
                    "✓ Exportado(s) {} nivel(es) de permiso a '{}'",
                    count,
                    out.display()
                );
            })
        }
        RolesCommand::Import {
            site,
            file,
            update_existing,
            note,
            dry_run,
        } => {
            let specs: Vec<RoleDefinitionSpec> = load_role_definitions_from_file(file)?;
            let existing = spo.get_role_definitions(site).await?;
            let (ops, warnings) =
                plan_role_definitions_import(site, &specs, &existing, *update_existing)?;
            for w in &warnings {
                if format != OutputFormat::Json {
                    eprintln!("! {}", w);
                }
            }
            if ops.is_empty() {
                let empty_res = json!({
                    "status": "NO_OP",
                    "site_url": site,
                    "warnings": warnings,
                });
                return print_output(&empty_res, format, || {
                    println!("No hay niveles de permiso nuevos o modificados para importar.");
                });
            }
            let mut q = StagingQueue::new();
            for op in ops {
                q.push(op);
            }
            apply_and_print_queue(
                executor,
                &q,
                actor_upn,
                site,
                "CLI_ROLES_IMPORT",
                note.as_deref(),
                *dry_run,
                format,
            )
            .await
        }
    }
}
