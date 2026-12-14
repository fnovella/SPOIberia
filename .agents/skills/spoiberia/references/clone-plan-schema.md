# Esquema del Plan de Clonado JSON (`clone-plan.json`)

SPOIberia permite exportar un plan completo de clonado de sitios SharePoint Online a un fichero `.json` (`--export-plan` en CLI o tecla `e` en la Pestaña 3 de la TUI) y volver a importarlo para previsualizarlo o ejecutarlo (`--from-plan` en CLI o tecla `i` en la Pestaña 3 de la TUI).

Ejemplo completo validado por tests: [`examples/sample-clone-plan.json`](../../../examples/sample-clone-plan.json).

---

## Estructura de nivel superior (`ClonePlanFile`)

| Campo | Tipo | Obligatorio | Descripción |
| --- | --- | --- | --- |
| `version` | `u32` | Sí | Versión del esquema. Debe ser **`1`**. |
| `generated_at` | `string` | Sí | Marca temporal RFC3339 en UTC (ej. `"2026-12-14T12:00:00Z"`). |
| `source_site` | `string` | Sí | URL HTTPS del sitio SharePoint Origen (puede estar vacía si se exportó una cola manual sin origen; si no está vacía, se valida como URL SharePoint Online). |
| `target_site` | `string` | Sí | URL HTTPS del sitio SharePoint Destino. Todas las operaciones en `ops` deben apuntar a este mismo sitio canónico. |
| `mode` | `string` | Sí | `"Additive"` o `"Destructive"`. |
| `note` | `string \| null` | No | Nota descriptiva opcional para la transacción en SQLite (`#[serde(default)]`). |
| `summary` | `ClonePlanSummary` | Sí | Contadores de resumen (se **recalculan automáticamente** desde `ops` al importar). |
| `ops` | `StagingOp[]` | Sí | Lista ordenada de operaciones atómicas a ejecutar secuencialmente. |

---

## Objeto `summary` (`ClonePlanSummary`)

Al cargar un plan, SPOIberia **ignora** cualquier manipulación manual de `summary` y lo recalcula directamente a partir de `ops`:

| Campo | Tipo | Descripción |
| --- | --- | --- |
| `total_ops` | `usize` | Número total de operaciones en `ops`. |
| `destructive_ops` | `usize` | Número de operaciones destructivas (`DeleteLibrary`, `DeleteFolder`, `DeleteFile`, `DeleteGroup`, `DeleteRoleDefinition`). |
| `groups` | `usize` | Operaciones de grupos, miembros, roles de sitio y `[SCA]`. |
| `roles` | `usize` | Operaciones sobre niveles de permiso (`RoleDefinitions`). |
| `libraries` | `usize` | Creación/borrado y permisos únicos de bibliotecas raíz (`SP.List`). |
| `folders_and_files` | `usize` | Creación/borrado de carpetas y copias Server-Side (`SP.MoveCopyUtil`). |
| `folder_permissions` | `usize` | Ruptura/restauración de herencia y asignaciones a nivel de carpeta. |
| `settings` | `usize` | Ajustes de sincronización offline (`ExcludeFromOfflineClient`), accesos OneDrive y `MembersCanShare`. |

---

## Formato de cada operación en `ops` (`StagingOp`)

Cada elemento de `ops` utiliza serialización etiquetada de Serde (`#[serde(tag = "op_type", content = "params")]`):

```json
{
  "op_type": "NombreVariante",
  "params": {
    "site_url": "https://contoso.sharepoint.com/sites/NuevaObra"
  }
}
```

### Variantes soportadas (29)

#### Grupos, miembros, roles de sitio y `[SCA]`
- `AddUserToGroup`: `site_url`, `group_id` (`i64`, `0` si el grupo se crea en el mismo plan), `group_title`, `user_identifier`, `user_display_name`
- `RemoveUserFromGroup`: `site_url`, `group_id`, `group_title`, `user_id` (`i64 | null`), `user_identifier`, `user_display_name`
- `CreateGroup`: `site_url`, `group_title`, `description`
- `AssignSiteRole`: `site_url`, `group_title`, `role_name`
- `RemoveSiteRole`: `site_url`, `group_title`, `role_name`
- `SetSiteAdmin`: `site_url`, `user_identifier`, `user_display_name`, `is_site_admin` (`bool`)
- `DeleteGroup` (**DESTRUCTIVA**): `site_url`, `group_id`, `group_title`

#### Niveles de permiso (`RoleDefinitions`)
- `CreateRoleDefinition`: `site_url`, `role_name`, `description`, `order` (`i32`), `base_permissions_high` (`u64`), `base_permissions_low` (`u64`)
- `UpdateRoleDefinition`: `site_url`, `role_def_id` (`i64 | null`), `role_name`, `new_name` (`string | null`), `description`, `order`, `base_permissions_high`, `base_permissions_low`
- `DeleteRoleDefinition` (**DESTRUCTIVA**): `site_url`, `role_def_id` (`i64 | null`), `role_name`

#### Bibliotecas y permisos de biblioteca raíz (`SP.List`)
- `CreateLibrary`: `site_url`, `library_title`, `description`
- `BreakLibraryInheritance`: `site_url`, `library_title`, `copy_parent_roles` (`bool`), `clear_subscopes` (`bool`)
- `ResetLibraryInheritance`: `site_url`, `library_title`
- `AssignLibraryRole`: `site_url`, `library_title`, `principal_name`, `principal_type` (`"SharePointGroup" | "User" | "SecurityGroup"`), `role_name`, `create_group_if_missing` (`bool`)
- `RemoveLibraryRole`: `site_url`, `library_title`, `principal_name`, `principal_type`, `role_name`
- `DeleteLibrary` (**DESTRUCTIVA**): `site_url`, `library_id` (GUID), `library_title`

#### Carpetas, copia Server-Side y archivos
- `CreateFolder`: `site_url`, `library_title`, `relative_folder_path`
- `ServerSideCopy`: `source_site_url`, `target_site_url`, `source_server_relative_url`, `target_folder_server_relative_url`, `is_folder` (`bool`), `overwrite` (`bool`)
- `CopyHomePage`: `source_site_url`, `target_site_url`, `overwrite` (`bool`)
- `DeleteFolder` (**DESTRUCTIVA**): `site_url`, `folder_server_relative_url`
- `DeleteFile` (**DESTRUCTIVA**): `site_url`, `file_server_relative_url`

#### Permisos únicos a nivel de carpeta
- `BreakFolderInheritance`: `site_url`, `library_title`, `relative_folder_path`, `copy_parent_roles` (`bool`), `clear_subscopes` (`bool`)
- `AssignFolderRole`: `site_url`, `library_title`, `relative_folder_path`, `principal_name`, `principal_type`, `role_name`, `create_group_if_missing` (`bool`)
- `RemoveFolderRole`: `site_url`, `library_title`, `relative_folder_path`, `principal_name`, `principal_type`, `role_name`
- `ResetFolderInheritance`: `site_url`, `library_title`, `relative_folder_path`

#### Sincronización offline, accesos OneDrive y compartición
- `SetSiteOfflineSync`: `site_url`, `site_title`, `exclude_from_offline_client` (`bool`)
- `SetLibraryOfflineSync`: `site_url`, `library_id` (GUID), `library_title`, `exclude_from_offline_client` (`bool`), `apply_view_formatting` (`bool`, por defecto `true`)
- `SetLibraryOneDriveShortcuts`: `site_url`, `library_id` (GUID), `library_title`, `hide_shortcut_button` (`bool`)
- `SetSiteMembersCanShare`: `site_url`, `site_title`, `members_can_share` (`bool`)

---

## Validaciones de seguridad al importar

1. **Versión soportada**: rechaza cualquier fichero con `version != 1`.
2. **Validación estricta de sitio destino (`target_site`)**:
   - Debe ser una URL HTTPS válida de SharePoint Online (`*.sharepoint.com`, etc.), sin puerto personalizado, credenciales, query string ni fragmento.
   - Si en CLI se indica `--target-site` o en TUI hay un sitio abierto, su forma canónica debe coincidir exactamente con `plan.target_site`.
   - **Cada operación** en `ops` debe tener `op.site_url()` coincidente con el mismo sitio destino canónico (impide colar operaciones hacia un tercer sitio).
3. **Validación de rutas y GUIDs**:
   - `relative_folder_path` rechaza bytes NUL y traversal `..`.
   - `source_server_relative_url`, `target_folder_server_relative_url`, `folder_server_relative_url` y `file_server_relative_url` deben empezar por `/` y no contener `..` ni NUL.
   - `library_id` (cuando no está vacío) debe ser un GUID hexadecimal válido.
4. **Protección frente a operaciones destructivas ocultas**:
   - `summary` se recalcula siempre a partir de `ops`.
   - Si `summary.destructive_ops > 0` o `mode == "Destructive"`, el CLI exige `--confirm-destructive` (salvo con `--dry-run`) y la TUI exige confirmar escribiendo `BORRAR` / `DELETE`.
5. **Preservación exacta del orden**:
   - Al cargar `ops`, se respeta el orden exacto del plan sin neutralizar pares `Remove*` + `Add*` que forman parte de un clonado destructivo con recreación.

---

## Flujo recomendado en CLI

```bash
# 1. Generar y exportar plan (no realiza cambios en SharePoint)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/PlantillaObra" \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --export-plan ./clone-plan.json --json --non-interactive

# 2. Previsualizar el plan importado antes de aplicar
spoiberia clone \
  --from-plan ./clone-plan.json \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --dry-run --json --non-interactive

# 3. Ejecutar con bitácora y verificación en destino
spoiberia clone \
  --from-plan ./clone-plan.json \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --log-file ./clone-audit.log --json --non-interactive
```
