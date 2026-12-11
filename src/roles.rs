use crate::models::{SpoRoleDefinition, StagingOp};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// SharePoint `SP.PermissionKind` bit definition (`BasePermissions.Low` / `BasePermissions.High`).
#[derive(Debug, Clone, Copy)]
pub struct PermissionBitDef {
    pub name: &'static str,
    pub label_es: &'static str,
    pub label_en: &'static str,
    pub is_high: bool,
    pub bit: u32,
}

pub const PERMISSION_BITS: &[PermissionBitDef] = &[
    PermissionBitDef {
        name: "ViewListItems",
        label_es: "Ver elementos de lista/biblioteca",
        label_en: "View list/library items",
        is_high: false,
        bit: 0,
    },
    PermissionBitDef {
        name: "AddListItems",
        label_es: "Agregar elementos/archivos",
        label_en: "Add list/library items",
        is_high: false,
        bit: 1,
    },
    PermissionBitDef {
        name: "EditListItems",
        label_es: "Editar elementos/archivos",
        label_en: "Edit list/library items",
        is_high: false,
        bit: 2,
    },
    PermissionBitDef {
        name: "DeleteListItems",
        label_es: "Eliminar elementos/archivos",
        label_en: "Delete list/library items",
        is_high: false,
        bit: 3,
    },
    PermissionBitDef {
        name: "ApproveItems",
        label_es: "Aprobar elementos",
        label_en: "Approve items",
        is_high: false,
        bit: 4,
    },
    PermissionBitDef {
        name: "OpenItems",
        label_es: "Abrir elementos (ver código/orígenes)",
        label_en: "Open items (view source)",
        is_high: false,
        bit: 5,
    },
    PermissionBitDef {
        name: "ViewVersions",
        label_es: "Ver versiones anteriores",
        label_en: "View previous versions",
        is_high: false,
        bit: 6,
    },
    PermissionBitDef {
        name: "DeleteVersions",
        label_es: "Eliminar versiones anteriores",
        label_en: "Delete previous versions",
        is_high: false,
        bit: 7,
    },
    PermissionBitDef {
        name: "CancelCheckout",
        label_es: "Descartar desprotección (Check out)",
        label_en: "Override check-out",
        is_high: false,
        bit: 8,
    },
    PermissionBitDef {
        name: "ManagePersonalViews",
        label_es: "Administrar vistas personales",
        label_en: "Manage personal views",
        is_high: false,
        bit: 9,
    },
    PermissionBitDef {
        name: "ManageLists",
        label_es: "Administrar listas y bibliotecas",
        label_en: "Manage lists and libraries",
        is_high: false,
        bit: 11,
    },
    PermissionBitDef {
        name: "ViewFormPages",
        label_es: "Ver páginas de formulario",
        label_en: "View application/form pages",
        is_high: false,
        bit: 12,
    },
    PermissionBitDef {
        name: "Open",
        label_es: "Abrir sitio/web",
        label_en: "Open site/web",
        is_high: false,
        bit: 16,
    },
    PermissionBitDef {
        name: "ViewPages",
        label_es: "Ver páginas",
        label_en: "View pages",
        is_high: false,
        bit: 17,
    },
    PermissionBitDef {
        name: "AddAndCustomizePages",
        label_es: "Agregar y personalizar páginas",
        label_en: "Add and customize pages",
        is_high: false,
        bit: 18,
    },
    PermissionBitDef {
        name: "ApplyThemeAndBorder",
        label_es: "Aplicar temas y bordes",
        label_en: "Apply themes and borders",
        is_high: false,
        bit: 19,
    },
    PermissionBitDef {
        name: "ApplyStyleSheets",
        label_es: "Aplicar hojas de estilo",
        label_en: "Apply style sheets",
        is_high: false,
        bit: 20,
    },
    PermissionBitDef {
        name: "ViewUsageData",
        label_es: "Ver datos de uso",
        label_en: "View usage data",
        is_high: false,
        bit: 21,
    },
    PermissionBitDef {
        name: "CreateSSCSite",
        label_es: "Crear subsitios",
        label_en: "Create subsites",
        is_high: false,
        bit: 22,
    },
    PermissionBitDef {
        name: "ManageSubwebs",
        label_es: "Administrar subsitios",
        label_en: "Manage subsites",
        is_high: false,
        bit: 23,
    },
    PermissionBitDef {
        name: "CreateGroups",
        label_es: "Crear grupos",
        label_en: "Create groups",
        is_high: false,
        bit: 24,
    },
    PermissionBitDef {
        name: "ManagePermissions",
        label_es: "Administrar permisos",
        label_en: "Manage permissions",
        is_high: false,
        bit: 25,
    },
    PermissionBitDef {
        name: "BrowseDirectories",
        label_es: "Examinar directorios",
        label_en: "Browse directories",
        is_high: false,
        bit: 26,
    },
    PermissionBitDef {
        name: "BrowseUserInfo",
        label_es: "Examinar información de usuario",
        label_en: "Browse user information",
        is_high: false,
        bit: 27,
    },
    PermissionBitDef {
        name: "AddDelPrivateWebParts",
        label_es: "Agregar/quitar elementos web personales",
        label_en: "Add/remove personal Web Parts",
        is_high: false,
        bit: 28,
    },
    PermissionBitDef {
        name: "UpdatePersonalWebParts",
        label_es: "Actualizar elementos web personales",
        label_en: "Update personal Web Parts",
        is_high: false,
        bit: 29,
    },
    PermissionBitDef {
        name: "ManageWeb",
        label_es: "Administrar sitio web",
        label_en: "Manage website",
        is_high: false,
        bit: 30,
    },
    PermissionBitDef {
        name: "UseClientIntegration",
        label_es: "Usar características de integración de cliente",
        label_en: "Use client integration features",
        is_high: true,
        bit: 4,
    },
    PermissionBitDef {
        name: "UseRemoteAPIs",
        label_es: "Usar interfaces remotas (REST/CSOM)",
        label_en: "Use remote interfaces (REST/CSOM)",
        is_high: true,
        bit: 5,
    },
    PermissionBitDef {
        name: "ManageAlerts",
        label_es: "Administrar alertas",
        label_en: "Manage alerts",
        is_high: true,
        bit: 7,
    },
    PermissionBitDef {
        name: "CreateAlerts",
        label_es: "Crear alertas",
        label_en: "Create alerts",
        is_high: true,
        bit: 8,
    },
    PermissionBitDef {
        name: "EditMyUserInfo",
        label_es: "Editar información de usuario propio",
        label_en: "Edit personal user information",
        is_high: true,
        bit: 9,
    },
    PermissionBitDef {
        name: "EnumeratePermissions",
        label_es: "Enumerar permisos",
        label_en: "Enumerate permissions",
        is_high: true,
        bit: 30,
    },
];

pub fn has_permission_bit(high: u64, low: u64, def: &PermissionBitDef) -> bool {
    let word = if def.is_high { high } else { low };
    (word & (1u64 << def.bit)) != 0
}

pub fn set_permission_bit(high: &mut u64, low: &mut u64, def: &PermissionBitDef, enabled: bool) {
    let target = if def.is_high { high } else { low };
    let mask = 1u64 << def.bit;
    if enabled {
        *target |= mask;
    } else {
        *target &= !mask;
    }
}

pub fn toggle_permission_bit(high: &mut u64, low: &mut u64, def: &PermissionBitDef) {
    let enabled = has_permission_bit(*high, *low, def);
    set_permission_bit(high, low, def, !enabled);
}

pub fn find_permission_bit(name: &str) -> Option<&'static PermissionBitDef> {
    let clean = name.trim();
    PERMISSION_BITS
        .iter()
        .find(|def| def.name.eq_ignore_ascii_case(clean))
}

pub fn decode_permission_bits(high: u64, low: u64) -> Vec<String> {
    PERMISSION_BITS
        .iter()
        .filter(|def| has_permission_bit(high, low, def))
        .map(|def| def.name.to_string())
        .collect()
}

pub fn apply_permission_deltas(
    base_high: u64,
    base_low: u64,
    add: &[String],
    remove: &[String],
) -> Result<(u64, u64)> {
    let mut high = base_high;
    let mut low = base_low;
    for raw in add {
        let def = find_permission_bit(raw).ok_or_else(|| {
            anyhow!(
                "Permiso SharePoint desconocido '{}'. Usa nombres SP.PermissionKind como ViewListItems, AddListItems, EditListItems, DeleteListItems, ManageLists, Open, ViewPages...",
                raw
            )
        })?;
        set_permission_bit(&mut high, &mut low, def, true);
    }
    for raw in remove {
        let def = find_permission_bit(raw).ok_or_else(|| {
            anyhow!(
                "Permiso SharePoint desconocido '{}'. Usa nombres SP.PermissionKind como ViewListItems, AddListItems, EditListItems, DeleteListItems, ManageLists, Open, ViewPages...",
                raw
            )
        })?;
        set_permission_bit(&mut high, &mut low, def, false);
    }
    Ok((high, low))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoleDefinitionSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_order")]
    pub order: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_permissions_high: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_permissions_low: Option<u64>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn default_order() -> i32 {
    128
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleDefinitionExportFile {
    pub version: u32,
    pub source_site: String,
    pub roles: Vec<RoleDefinitionSpec>,
}

pub fn export_role_definitions_to_file(
    path: &Path,
    site_url: &str,
    roles: &[SpoRoleDefinition],
    include_builtin: bool,
) -> Result<usize> {
    let specs: Vec<RoleDefinitionSpec> = roles
        .iter()
        .filter(|r| !r.hidden && (include_builtin || r.role_type_kind == 0))
        .map(|r| RoleDefinitionSpec {
            name: r.name.clone(),
            description: r.description.clone(),
            order: r.order,
            base_permissions_high: Some(r.base_permissions_high),
            base_permissions_low: Some(r.base_permissions_low),
            permissions: decode_permission_bits(r.base_permissions_high, r.base_permissions_low),
        })
        .collect();

    let count = specs.len();
    let payload = RoleDefinitionExportFile {
        version: 1,
        source_site: site_url.trim_end_matches('/').to_string(),
        roles: specs,
    };
    let json = serde_json::to_string_pretty(&payload)?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, json).with_context(|| format!("Error escribiendo '{}'", path.display()))?;
    Ok(count)
}

pub fn load_role_definitions_from_file(path: &Path) -> Result<Vec<RoleDefinitionSpec>> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("Error leyendo fichero de roles '{}'", path.display()))?;
    if let Ok(bundle) = serde_json::from_str::<RoleDefinitionExportFile>(&raw) {
        return Ok(bundle.roles);
    }
    let list: Vec<RoleDefinitionSpec> = serde_json::from_str(&raw)
        .with_context(|| format!("Formato JSON inválido en '{}'", path.display()))?;
    Ok(list)
}

pub fn resolve_spec_mask(spec: &RoleDefinitionSpec) -> Result<(u64, u64)> {
    if spec.base_permissions_high.is_some() || spec.base_permissions_low.is_some() {
        Ok((
            spec.base_permissions_high.unwrap_or(0),
            spec.base_permissions_low.unwrap_or(0),
        ))
    } else {
        apply_permission_deltas(0, 0, &spec.permissions, &[])
    }
}

pub fn plan_role_definitions_import(
    site_url: &str,
    specs: &[RoleDefinitionSpec],
    existing_roles: &[SpoRoleDefinition],
    update_existing: bool,
) -> Result<(Vec<StagingOp>, Vec<String>)> {
    let mut ops = Vec::new();
    let mut warnings = Vec::new();

    for spec in specs {
        let name = spec.name.trim();
        if name.is_empty() {
            warnings.push("Se omitió una definición de rol sin nombre".to_string());
            continue;
        }
        let (high, low) = resolve_spec_mask(spec)?;
        if let Some(existing) = existing_roles
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(name))
        {
            if existing.role_type_kind != 0 {
                warnings.push(format!(
                    "Omitido '{}': es un nivel de permiso integrado (Built-in)",
                    existing.name
                ));
            } else if update_existing {
                if existing.base_permissions_high != high
                    || existing.base_permissions_low != low
                    || existing.description != spec.description
                    || existing.order != spec.order
                {
                    ops.push(StagingOp::UpdateRoleDefinition {
                        site_url: site_url.to_string(),
                        role_def_id: Some(existing.id),
                        role_name: existing.name.clone(),
                        new_name: None,
                        description: spec.description.clone(),
                        order: spec.order,
                        base_permissions_high: high,
                        base_permissions_low: low,
                    });
                } else {
                    warnings.push(format!("Omitido '{}': ya coincide en el sitio", existing.name));
                }
            } else {
                warnings.push(format!(
                    "Omitido '{}': ya existe en el sitio (usa --update-existing para actualizar)",
                    existing.name
                ));
            }
        } else {
            ops.push(StagingOp::CreateRoleDefinition {
                site_url: site_url.to_string(),
                role_name: name.to_string(),
                description: spec.description.clone(),
                order: spec.order,
                base_permissions_high: high,
                base_permissions_low: low,
            });
        }
    }

    Ok((ops, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_bits_and_deltas() {
        let contribute_like = apply_permission_deltas(
            0,
            0,
            &[
                "ViewListItems".into(),
                "AddListItems".into(),
                "EditListItems".into(),
                "DeleteListItems".into(),
                "Open".into(),
                "ViewPages".into(),
                "UseRemoteAPIs".into(),
            ],
            &[],
        )
        .unwrap();
        let decoded = decode_permission_bits(contribute_like.0, contribute_like.1);
        assert!(decoded.contains(&"ViewListItems".to_string()));
        assert!(decoded.contains(&"DeleteListItems".to_string()));
        assert!(decoded.contains(&"UseRemoteAPIs".to_string()));

        let no_delete = apply_permission_deltas(
            contribute_like.0,
            contribute_like.1,
            &[],
            &["DeleteListItems".into()],
        )
        .unwrap();
        let decoded_no_del = decode_permission_bits(no_delete.0, no_delete.1);
        assert!(!decoded_no_del.contains(&"DeleteListItems".to_string()));
        assert!(decoded_no_del.contains(&"AddListItems".to_string()));
    }

    #[test]
    fn test_export_import_and_plan_roundtrip() {
        let dir = std::env::temp_dir().join(format!("spo_roles_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("roles.json");

        let roles = vec![
            SpoRoleDefinition {
                id: 1073741826,
                name: "Contribute".into(),
                description: "Built-in".into(),
                role_type_kind: 3,
                hidden: false,
                order: 64,
                base_permissions_high: 48,
                base_permissions_low: 1011028719,
            },
            SpoRoleDefinition {
                id: 2001,
                name: "Colaborar sin borrar".into(),
                description: "Custom role".into(),
                role_type_kind: 0,
                hidden: false,
                order: 128,
                base_permissions_high: 32,
                base_permissions_low: 7,
            },
        ];

        let count = export_role_definitions_to_file(
            &file,
            "https://contoso.sharepoint.com/sites/Src",
            &roles,
            false,
        )
        .unwrap();
        assert_eq!(count, 1);

        let specs = load_role_definitions_from_file(&file).unwrap();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "Colaborar sin borrar");

        // Importing onto a clean target creates the custom role
        let (ops_create, _) = plan_role_definitions_import(
            "https://contoso.sharepoint.com/sites/Tgt",
            &specs,
            &[],
            false,
        )
        .unwrap();
        assert_eq!(ops_create.len(), 1);
        assert!(matches!(ops_create[0], StagingOp::CreateRoleDefinition { .. }));

        // Importing with update_existing=true over divergent custom role updates it
        let mut modified_existing = roles.clone();
        modified_existing[1].base_permissions_low = 1;
        let (ops_update, _) = plan_role_definitions_import(
            "https://contoso.sharepoint.com/sites/Tgt",
            &specs,
            &modified_existing,
            true,
        )
        .unwrap();
        assert_eq!(ops_update.len(), 1);
        assert!(matches!(ops_update[0], StagingOp::UpdateRoleDefinition { .. }));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
