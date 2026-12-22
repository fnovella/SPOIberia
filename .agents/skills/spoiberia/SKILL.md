---
name: spoiberia
description: >-
  Use this skill whenever managing, auditing, or automating SharePoint Online
  (Microsoft 365) with the `spoiberia` CLI: site discovery, storage metrics,
  user effective permissions, recycle bin inspection/restore, groups and
  members, document libraries and root-library permissions, multi-level folder
  permissions and inheritance, CSV/JSON permission matrices, additive or
  destructive site cloning (including JSON clone plan export/import), custom
  permission levels (`roles`), SharePoint offline sync, OneDrive shortcut
  controls, `MembersCanShare` (`sharing`), or SQLite transaction rollbacks
  (`tx revert`).
---

# SPOIberia Agent Runbook (`spoiberia`)

`spoiberia` is a dual-mode (TUI + headless CLI) SharePoint Online administration tool backed by transactional SQLite logging (`spoiberia.db`) and LIFO rollback.

## Reglas obligatorias para agentes

1. **Nunca lances `spoiberia` sin subcomando ni `spoiberia tui`**: abre la interfaz interactiva y bloqueará la terminal.
2. **Usa siempre `--json --non-interactive`**:
   - `--json` emite JSON legible por máquina en todos los subcomandos.
   - `--non-interactive` evita cualquier prompt interactivo en `stdin`.
   - **No uses `-o csv`** esperando formato CSV: actualmente serializa JSON compacto.
3. **Resolución del binario y entorno**:
   - Usa `spoiberia` si está en `PATH`; dentro del repo puedes recurrir a `./target/release/spoiberia`, `./target/debug/spoiberia` o `./dist/spoiberia-*`.
   - Para la **app Android** (`android/`, `arm64-v8a`, sin clonación): compila con `./scripts/build-android.sh [debug|release]` (genera `dist/spoiberia-android-arm64.apk` en `release`) y ejecuta sus tests con `gradle -p android testDebugUnitTest`.
   - Requiere salida HTTPS hacia Microsoft Graph (`graph.microsoft.com`) y SharePoint Online (`*.sharepoint.com`), más lectura/escritura en el directorio de configuración del usuario (`session.json` con permisos `0600` y `spoiberia.db`).
4. **Validaciones de entrada**:
   - `--site`, `--source-site` y `--target-site` deben usar `https://` y no contener credenciales embebidas (`user:pass@`).
   - `--path` no admite segmentos `..` ni bytes NUL.
   - Los `--id` de `restore-recycle-bin` deben ser GUIDs hexadecimales válidos (32 o 36 caracteres).
5. **Protocolo obligatorio antes de mutar**:
   1. **Comprueba sesión**: `spoiberia auth status --json --non-interactive`. Si `"authenticated": false`, detente e indica al usuario que inicie sesión manualmente (`spoiberia auth login` o `spoiberia auth login --device-code --email <upn>`).
   2. **Inspecciona el estado actual** antes de planificar cambios (`sites check`, `libraries list`, `groups list`, `folders roles`, `folders permissions`, `sync status`).
   3. **Previsualiza siempre con `--dry-run --json`** y revisa las operaciones planificadas.
   4. **Pide confirmación explícita al usuario** antes de ejecutar operaciones de alto impacto o no reversibles:
      - `clone --mode destructive --confirm-destructive` (o `clone --from-plan <fichero> --confirm-destructive` si el plan incluye operaciones destructivas)
      - `libraries delete --confirm-delete` (protege la biblioteca predeterminada; no reversible desde SQLite, recuperable desde Papelera de SharePoint)
      - `folders grant` sin `--copy-parent-roles` o con `--clear-subscopes`
      - `folders reset-inheritance`
      - `matrix apply`
      - `sites restore-recycle-bin`
   5. **Etiqueta y audita**: incluye siempre `--note "<motivo>"` en los comandos que lo acepten y devuelve al usuario el `transaction_id` resultante (cuando exista) para poder auditar o revertir con `spoiberia tx revert <id>`.

## Trampas y valores por defecto críticos

- **`--library` vale `"Documents"` por defecto**: en tenants en español suele llamarse `"Documentos"`. Ejecuta siempre `spoiberia libraries list --site <url> --json --non-interactive` antes de operar sobre bibliotecas o carpetas.
- **`folders grant` — defaults peligrosos**:
  - `--copy-parent-roles` es **`false` por defecto**: al romper herencia por primera vez elimina todos los permisos heredados del padre si no se pasa este flag.
  - `--replace-inherited` es **`false` por defecto**: en SharePoint los permisos se suman. Pásalo cuando quieras rebajar o sustituir un rol heredado (ej. de `Edit` a `Read`).
  - `--create-group` es **`true` por defecto**: un error tipográfico en `--group` crea un grupo nuevo en SharePoint. Pasa **`--no-create-group`** siempre que apuntes a grupos ya existentes.
  - `--group` es repetible (`--group "A" --group "B"`). `--principal-type` admite `SharePointGroup` (defecto), `User` o `SecurityGroup`.
  - Si la carpeta ya tiene permisos únicos, `folders grant` omite `BreakFolderInheritance` salvo que pases `--clear-subscopes`.
- **Nombres de `--role` dependientes del idioma**: los niveles integrados estándar en español e inglés (`Read`/`Leer`, `Contribute`/`Colaborar`, `Edit`/`Editar`, `Full Control`/`Control total`, `Restricted View`/`Vista restringida`, `Restricted Read`/`Lectura restringida`, `View Only`/`Solo ver`, `Design`/`Diseño`, `Approve`/`Aprobar`, `Manage Hierarchy`/`Administrar jerarquía`) se resuelven automáticamente entre idiomas, pero consulta siempre `spoiberia folders roles --site <url> --json --non-interactive` para verificar niveles personalizados o nombres exactos del sitio.
- **Permisos de grupo a nivel de sitio y `[SCA]`**: tanto la TUI (pestaña 1 `p`) como la CLI (`spoiberia groups grant|revoke|set-role`) permiten editar los roles de un grupo sobre el sitio completo (`AssignSiteRole`/`RemoveSiteRole`), y `spoiberia libraries member-manage status|disable|enable` automatiza bajar `AssociatedMember` y grupos personalizados no-Propietario con `ManageLists` (`Edit`/`Design` → `Contribute`, protegiendo `Full Control`; usa `--members-only` para tocar solo `AssociatedMember`) en sitio, bibliotecas con herencia rota y subsitios. `spoiberia sites admins` audita *Site Collection Administrators*, propietarios de sitio (`AssociatedOwner`) y propietarios del grupo M365 asociado.
- **`sites storage` y `sites check-permissions`**: si pasas `--path`, es obligatorio especificar `--library`. En `sites check-permissions`, `--include-folders` añade bibliotecas raíz y carpetas con permisos propios a las que accede el usuario (Modo 1), `--include-inherited` propaga además las subcarpetas heredadas (Modo 2), `--max-depth <N>` controla la profundidad (por defecto 2 en bibliotecas >5000 ítems, 3 en el resto; `0` sin límite, con tope de seguridad) y `--out <ruta.csv|.json>` (`--export-format csv|json`) exporta el informe. Con `--send-email` (o `--email-to`, `--email-cc`, `--email-subject`, `--email-method auto|graph|sharepoint`) envía un correo HTML con enlaces directos (intenta Graph `me/sendMail` y hace respaldo a SharePoint `SendEmail`); usa siempre `--dry-run` antes para previsualizar.
- **`sites restore-recycle-bin` no genera transacción SQLite**: restaura directamente en SharePoint; `tx revert` no puede deshacerlo. Lista primero con `sites recycle-bin` y valida con `--dry-run`.
- **`clone`**:
  - Modo por defecto: `additive` (añade *Site Collection Administrators* del origen que falten en destino).
  - Mapea automáticamente grupos estándar bilingües ES/EN (`Owners`/`Propietarios`, `Members`/`Integrantes`/`Miembros`, `Visitors`/`Visitantes`), resuelve niveles integrados entre idiomas y clona los niveles de permiso personalizados faltantes en destino (`CreateRoleDefinition`, reversible con `tx revert`).
  - `--mode destructive` borra bibliotecas no predeterminadas, contenido de la biblioteca predeterminada, **todos** los grupos personalizados existentes en destino (antes de recrear los del origen), miembros de grupos y *Site Collection Administrators* existentes (protegiendo principales del sistema, el grupo M365 del sitio destino y al operador actual) antes de clonar; además (si no se usa `--target-base-folder`), purga y replica los **permisos únicos a nivel de biblioteca (`SP.List`)**. **Nunca** añadas `--confirm-destructive` sin aprobación explícita tras mostrar el `--dry-run`.
  - Las eliminaciones destructivas y las copias server-side (`SP.MoveCopyUtil`) guardan `NoOp` como payload inverso en SQLite: **no** asumas que `tx revert` revierte un clonado completo.
  - Al ejecutar sin `--dry-run`, verifica cada paso en destino (`verified` y `verification_detail` en el reporte JSON), incluye la duración total (`total_duration_ms`) y admite `--log-file <ruta.log>` para exportar la bitácora completa con el tiempo total.
- **`sync`**:
  - `sync sharepoint` (alias `offline`) gestiona `ExcludeFromOfflineClient` en sitio (`SP.Web`) y bibliotecas (`SP.List`).
  - `sync onedrive` (alias `shortcuts`) oculta/restaura el botón *"Agregar acceso directo a OneDrive"* mediante `CustomFormatter` en vistas públicas.
  - `sync disable|enable --target all|sharepoint|onedrive` unifica ambos. Conflictos de flags: `--library` es incompatible con `--site-only`, `--libraries-only` y `--include-subsites`; `--site-only` es incompatible con `--libraries-only`.

## Flujos operativos por tarea

### 1. Sesión y descubrimiento
```bash
spoiberia auth status --json --non-interactive
spoiberia sites list --json --non-interactive
spoiberia sites check --site "<URL>" --json --non-interactive
spoiberia sites admins --site "<URL>" --json --non-interactive
```

### 2. Diagnóstico de almacenamiento y permisos efectivos
```bash
spoiberia sites storage --site "<URL>" [--library "<LIB>" --path "<RUTA>"] --json --non-interactive
spoiberia sites check-permissions --site "<URL>" --user "<UPN>" [--library "<LIB>" --path "<RUTA>"] [--include-folders] [--include-inherited] [--max-depth <N>] [--out "<ruta.csv|.json>"] [--send-email --dry-run] --json --non-interactive
spoiberia folders roles --site "<URL>" --json --non-interactive
```

### 3. Grupos y miembros
```bash
spoiberia users search -q "<texto>" --site "<URL>" --json --non-interactive
spoiberia groups list --site "<URL>" --json --non-interactive
spoiberia groups members --site "<URL>" --group "<NOMBRE_O_ID>" --json --non-interactive
spoiberia groups export --site "<URL>" [--group "<GRUPO>" ... | --all] [--include-sca] [--include-empty] [--unique] --out "<ruta.csv|.json>" --json --non-interactive
spoiberia groups set-role --site "<URL>" --group "<GRUPO>" --role "Contribute" --note "<motivo>" --dry-run --json --non-interactive
spoiberia groups grant --site "<URL>" --group "<GRUPO>" --role "<ROL>" --note "<motivo>" --dry-run --json --non-interactive
spoiberia groups revoke --site "<URL>" --group "<GRUPO>" --role "<ROL>" --note "<motivo>" --dry-run --json --non-interactive
spoiberia groups delete --site "<URL>" --group "<GRUPO_CUSTOM>" --note "<motivo>" --dry-run --json --non-interactive   # Solo grupos custom; protege Owners/Members/Visitors/SCA
spoiberia members add --site "<URL>" --group "<GRUPO>" --users "a@dom.com,b@dom.com" --note "<motivo>" --dry-run --json --non-interactive
```

### 4. Bibliotecas, carpetas, herencia y permisos únicos
```bash
spoiberia libraries list --site "<URL>" --json --non-interactive
spoiberia libraries delete --site "<URL>" --library "<LIB>" --confirm-delete --note "<motivo>" --dry-run --json --non-interactive   # Solo bibliotecas custom; protege la predeterminada
spoiberia libraries permissions --site "<URL>" --library "<LIB>" --json --non-interactive
spoiberia libraries grant --site "<URL>" --library "<LIB>" --group "<GRUPO>" --role "<ROL>" --copy-parent-roles --dry-run --json --non-interactive
spoiberia libraries revoke --site "<URL>" --library "<LIB>" --group "<GRUPO>" --dry-run --json --non-interactive
spoiberia libraries reset-inheritance --site "<URL>" --library "<LIB>" --dry-run --json --non-interactive
spoiberia libraries member-manage status --site "<URL>" --include-subsites --json --non-interactive
spoiberia libraries member-manage disable --site "<URL>" --include-subsites --note "<motivo>" --dry-run --json --non-interactive
spoiberia libraries member-manage enable --site "<URL>" --include-subsites --note "<motivo>" --dry-run --json --non-interactive
spoiberia folders list --site "<URL>" --library "<LIB>" [--path "<RUTA>"] --json --non-interactive
spoiberia folders permissions --site "<URL>" --library "<LIB>" --path "<RUTA>" --json --non-interactive

# Conservar permisos del padre y evitar crear grupos por error:
spoiberia folders grant --site "<URL>" --library "<LIB>" --path "<RUTA>" \
  --group "<GRUPO_1>" --group "<GRUPO_2>" --role "<ROL>" \
  --copy-parent-roles --replace-inherited --no-create-group \
  --note "<motivo>" --dry-run --json --non-interactive

spoiberia folders revoke --site "<URL>" --library "<LIB>" --path "<RUTA>" \
  --group "<GRUPO>" --role "<ROL>" --note "<motivo>" --dry-run --json --non-interactive

spoiberia folders reset-inheritance --site "<URL>" --library "<LIB>" --path "<RUTA>" \
  --note "<motivo>" --dry-run --json --non-interactive
```

### 5. Matrices externas (CSV / JSON)
Consulta el esquema exacto, alias de columnas y reglas de parseo en [references/matrix-schemas.md](./references/matrix-schemas.md).
```bash
spoiberia matrix export --site "<URL>" --library "<LIB>" --out ./matriz-actual.json --non-interactive
spoiberia matrix apply --site "<URL>" --file ./matriz.csv [--library "<LIB>"] --note "<motivo>" --dry-run --json --non-interactive
```

### 6. Papelera de reciclaje
```bash
spoiberia sites recycle-bin --site "<URL>" --stage all --type all --search "<texto>" --json --non-interactive
spoiberia sites restore-recycle-bin --site "<URL>" --id "<GUID_1>" --id "<GUID_2>" --dry-run --json --non-interactive
```

### 7. Clonado de sitios
Consulta el esquema completo de `clone-plan.json` y sus validaciones de seguridad en [references/clone-plan-schema.md](./references/clone-plan-schema.md).
```bash
spoiberia clone --source-site "<ORIGEN>" --target-site "<DESTINO>" [--include-homepage] --dry-run --json --non-interactive
spoiberia sites copy-homepage --source-site "<ORIGEN>" --target-site "<DESTINO>" --note "<motivo>" --dry-run --json --non-interactive
spoiberia clone --source-site "<ORIGEN>" --target-site "<DESTINO>" \
  --note "<motivo>" --log-file ./clone-audit.log --json --non-interactive
spoiberia clone --source-site "<ORIGEN>" --target-site "<DESTINO>" \
  --export-plan ./clone-plan.json --json --non-interactive
spoiberia clone --from-plan ./clone-plan.json --target-site "<DESTINO>" \
  --dry-run --json --non-interactive
```
Revisa en el JSON devuelto `total_duration_ms` y los campos `verified` y `verification_detail` de cada operación en `operations`.

### 8. Control de sincronización SharePoint, accesos OneDrive y compartir por miembros
```bash
spoiberia sync status --site "<URL>" --include-subsites --json --non-interactive
spoiberia sync sharepoint disable --site "<URL>" --include-subsites --note "<motivo>" --dry-run --json --non-interactive
spoiberia sync onedrive disable --site "<URL>" --library "<LIB>" --note "<motivo>" --dry-run --json --non-interactive
spoiberia sharing status --site "<URL>" --include-subsites --json --non-interactive
spoiberia sharing disable --site "<URL>" --include-subsites --note "<motivo>" --dry-run --json --non-interactive
spoiberia sharing enable --site "<URL>" --include-subsites --note "<motivo>" --dry-run --json --non-interactive
```

### 9. Niveles de permiso personalizados (`RoleDefinitions`; alias: `role`)
```bash
spoiberia roles list --site "<URL>" --custom-only --json --non-interactive
spoiberia roles show --site "<URL>" --name "Colaborar sin borrar" --json --non-interactive
spoiberia roles create --site "<URL>" --name "Colaborar sin borrar" --copy-from "Contribute" --remove-perm "DeleteListItems,DeleteVersions" --dry-run --json --non-interactive
spoiberia roles update --site "<URL>" --name "Colaborar sin borrar" --add-perm "ApproveItems" --dry-run --json --non-interactive
spoiberia roles delete --site "<URL>" --name "Colaborar sin borrar" --dry-run --json --non-interactive
spoiberia roles export --site "<URL>" --out ./roles-export.json --json --non-interactive
spoiberia roles import --site "<URL>" --file ./roles-export.json --update-existing --dry-run --json --non-interactive
```

### 10. Auditoría y Rollback en SQLite
```bash
spoiberia tx list --site "<URL>" --limit 20 --json --non-interactive
spoiberia tx show <TX_ID> --json --non-interactive
spoiberia tx revert <TX_ID> [--op-id <OP_ID>] --dry-run --json --non-interactive
```

## Referencia de flags

Para descubrir opciones adicionales o exactas de cualquier subcomando, ejecuta `spoiberia <subcomando> --help` (o `spoiberia <subcomando> <acción> --help`) antes de construir el comando.
