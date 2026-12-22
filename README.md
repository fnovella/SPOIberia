# SPOIberia (`spoiberia`)

🇪🇸 Español | [🇬🇧 English](README.en.md)

Aplicación multiplataforma escrita en **Rust** con **arquitectura triple** (**Interfaz TUI interactiva**, **CLI Headless para Agentes Autónomos** y **App Android nativa en Jetpack Compose + Rust JNI**) para la gestión de autorizaciones, aprovisionamiento de bibliotecas/carpetas desde matrices externas y clonado completo de sitios en **SharePoint Online (Microsoft 365)** con persistencia transaccional y **Rollback en SQLite**.

---

## Características Principales

### Autorizaciones de Grupos y Usuarios + Cola Staging + Rollback SQLite
- **Autenticación OAuth2 Nativa contra Microsoft Entra ID**:
  - Soporta **Interactive Browser (PKCE)** y **Device Code Flow** sin depender de binarios externos.
  - Intercambio automático de `refresh_token` multi-recurso para **Microsoft Graph** y **SharePoint Online REST API**.
- **Descubrimiento Híbrido de Sitios SharePoint (Admin / Owner)**:
  - Combina los sitios de grupos M365 propios (`/me/ownedObjects`) con búsqueda en SharePoint (`contentclass:STS_Site`) y verificación concurrente de permisos (`CurrentUser/IsSiteAdmin` y máscara `EffectiveBasePermissions` bit `ManagePermissions`).
- **Gestión de Grupos, Miembros, `[SCA]` y Niveles de Permiso del Sitio**:
  - Altas y bajas de usuarios en grupos y en el grupo virtual **`[SCA]` (*Site Collection Administrators*)** con búsqueda en directorio M365, edición directa de los **niveles de permiso a nivel de sitio** de cada grupo (`p` en la pestaña 1 y `spoiberia groups grant|revoke|set-role` en CLI: *Leer*, *Colaborar*, *Editar*, *Control total*, etc.) con rollback en SQLite, eliminación de grupos personalizados (`d` / `spoiberia groups delete`) y **exportación de miembros** de uno, varios o todos los grupos (incluido `[SCA]`) a CSV/JSON con deduplicación opcional (`Espacio` + `e`/`E` en TUI y `spoiberia groups export` en CLI).
- **Cola de Cambios (*Staging*) y Persistencia Transaccional SQLite (`rusqlite` bundled)**:
  - En la TUI, las altas (`[+]` en verde) y bajas (`[-]` en rojo) se acumulan en la **Cola de Staging** y solo se ejecutan al pulsar **`A` (Aplicar)**.
  - Cada lote aplicado registra una **Transacción** en SQLite (`spoiberia.db`) junto con el `reverse_payload` exacto de cada operación, permitiendo hacer **Rollback (Revertir)** de transacciones completas o de operaciones individuales en orden inverso (`LIFO`).

### Bibliotecas, Árbol de Carpetas, Permisos Únicos, Herencia y Matriz Externa (CSV / JSON)
- Exploración multinivel del árbol de **Bibliotecas de Documentos** y **Carpetas/Subcarpetas** (`Enter` para bajar, `Backspace`/`u` o `..` para subir), con breadcrumb de ruta, profundidad y visualización en vivo de la **cadena de herencia** de cada nivel.
- Ruptura de herencia de permisos (`BreakRoleInheritance`) con análisis previo de impacto en niveles superiores/inferiores (`CopyParentRoles`, reemplazo automático de roles heredados conflictivos para evitar suma de permisos, aviso de `Limited Access` y `ClearSubscopes`), **gestión unificada en carpeta (`p` o `d`)** con tabla de grupos actuales, cambio directo de nivel (`←`/`→`), alta de grupos (`a`) y baja (`d`), **creación automática de grupos de SharePoint si no existen** y restauración de herencia con **Rollback LIFO en SQLite**.
- **Importación y Exportación de Matriz Externa (`.csv` y `.json`)**:
  - Ordena automáticamente las carpetas *top-down* por profundidad de ruta para configurar carpetas padre antes que subcarpetas.

### Clonado Completo de un Sitio SharePoint en otro
- Copia integral desde un sitio **Origen** a un sitio **Destino** en el mismo tenant, con selector de modo:
  - **Modo Aditivo (`--mode additive`, por defecto)**: conserva el contenido y grupos previos del destino y añade/sobreescribe lo del origen (incluyendo *Site Collection Administrators* faltantes).
  - **Modo Destructivo (`--mode destructive`, con aviso notorio y doble confirmación)**: elimina previamente bibliotecas no predeterminadas, carpetas/archivos de la biblioteca predeterminada, todos los grupos personalizados existentes en destino (antes de recrear los del origen), miembros actuales de grupos y *Site Collection Administrators* existentes (protegiendo los principales del sistema, el grupo M365 del sitio destino y al operador actual), además de purgar y replicar los **permisos únicos a nivel de biblioteca (`SP.List`)**, antes de clonar.
  1. Mapeo automático bilingüe ES/EN de grupos estándar (`Owners`/`Propietarios`, `Members`/`Integrantes`/`Miembros`, `Visitors`/`Visitantes`), clonado de niveles de permiso personalizados faltantes (`RoleDefinitions`, reversible en SQLite), sincronización de miembros y *Site Collection Administrators*, y creación de grupos personalizados con sus miembros y roles de sitio.
  2. Creación de bibliotecas de documentos faltantes y **copia Server-Side (`SP.MoveCopyUtil`)** de todas las carpetas y archivos conservando su historial de versiones sin descargar datos por la máquina local.
  3. Replicación *top-down* de los **permisos únicos (herencia rota)** a nivel de carpeta (y a nivel de biblioteca `SP.List` en modo destructivo) hacia los grupos y usuarios equivalentes del destino, con resolución entre idiomas de niveles integrados (*Vista restringida*/*Restricted View*, *Solo ver*/*View Only*, etc.).
  4. **Copia opcional de la página de inicio moderna (`--include-homepage` / `sites copy-homepage`)**: copia el `WelcomePage` (`SitePages/*.aspx`) y sus imágenes en `SiteAssets/SitePages/<Página>`, reescribe URLs de sitio y GUIDs de bibliotecas en `CanvasContent1`/`LayoutWebpartsContent`/`BannerImageUrl`, publica la página y fija el `WelcomePage` en destino con rollback en SQLite (`RestoreWelcomePage`).
  5. **Planificación visual en vivo y Exportación/Importación de Plan JSON (`clone-plan.json`)**: tanto al planificar (`Enter`) como al exportar (`e`) en la pestaña 3 de la TUI se muestra un monitor en vivo por fases con barra de progreso, contador de operaciones y actividad reciente. Además puedes exportar el plan completo a JSON (`--export-plan` / `e`) e importarlo posteriormente (`--from-plan` / `i`) con validación estricta de `target_site`, rutas, GUIDs y doble confirmación si contiene operaciones destructivas.
  6. **Log de ejecución en vivo, verificación post-paso en destino, tiempo total y exportación `.log`**: comprueba automáticamente cada paso en destino e incluye la duración total (`Duración Total` / `total_duration_ms`) en el modal TUI (accesible con `L` y exportable con `e`), resumen final, salida CLI y `--log-file`.

### Control de Sincronización SharePoint, Accesos Directos a OneDrive y Compartir por Miembros
- Gestión separada en menús TUI (`o` / `O`) y CLI (`spoiberia sync` / `spoiberia sharing`):
  1. **Sincronización SharePoint (`sharepoint`)**: activación/desactivación mediante SharePoint Online REST API de `ExcludeFromOfflineClient` tanto a nivel de **Sitio (`SP.Web`)** como de **Bibliotecas de Documentos (`SP.List`)**, con soporte recursivo de subsitios (`--include-subsites`).
  2. **Accesos directos a OneDrive (`onedrive`)**: ocultación/restauración mediante **JSON View Formatting (`commandBarProps`)** sobre las vistas públicas de cada biblioteca (`CustomFormatter` en `SP.View`) únicamente de las claves de acceso directo (`addShortcut`, `addShortcutToOneDriveCommand`) en ese sitio, sin afectar al resto del tenant ni bloquear la descarga de ficheros.
  3. **Compartir por miembros (`MembersCanShare`)**: activación/desactivación a nivel de **Sitio (`SP.Web.MembersCanShare`)** con soporte recursivo de subsitios (`--include-subsites`) para impedir o permitir que los miembros compartan archivos y carpetas, reservándolo a propietarios y *Site Collection Administrators* (`spoiberia sharing` / alias `share` en CLI y menú `[O]` del TUI).
  4. **Bloqueo de creación y gestión de bibliotecas (`ManageLists`)**: rebaja `Edit`/`Design` → `Contribute` para `Integrantes` (`AssociatedMember`) y grupos personalizados no-Propietario (protegiendo siempre `Propietarios`, `[SCA]` y grupos con `Control total`), tanto a nivel de sitio como en bibliotecas con herencia rota y subsitios (`spoiberia libraries member-manage status|disable|enable` con `--members-only` opcional, y opción `[4]` del menú `[O]` en TUI).
- Registra en SQLite el estado previo de cada propiedad y el respaldo exacto del `CustomFormatter` de cada vista para permitir **Rollback LIFO** completo.

### Otros: Métrica de Almacenamiento, Permisos de Usuario y Papelera de Reciclaje
- **Métrica de almacenamiento** (`/_api/site/usage`, papelera de reciclaje y `StorageMetrics` por biblioteca/carpeta): muestra uso y cuota del sitio, espacio en papelera y desglose ordenado por tamaño (tamaño total con versiones, sobrecarga de versiones, número de archivos, `%` del ámbito y última modificación), con navegación *drill-down* por bibliotecas y subcarpetas.
- **Comprobar permisos de usuario** (`getusereffectivepermissions`): consulta los permisos efectivos de cualquier usuario M365/SharePoint a nivel de **sitio**, **biblioteca** o **carpeta**, decodifica la máscara `BasePermissionsMask` e identifica el origen de acceso (*Site Collection Admin*, asignación directa o grupos de SharePoint), mostrando también los grupos adicionales del usuario sin rol directo en ese ámbito. Opcionalmente escanea las **bibliotecas y carpetas accesibles** (**Modo 1**: bibliotecas raíz y carpetas con permisos propios; **Modo 2**: propagación a todas las subcarpetas heredadas) con profundidad adaptativa (2 niveles por defecto en bibliotecas >5.000 ítems, 3 en el resto, configurable con `--max-depth` / `0` sin límite) y exportación a **CSV/JSON** (`--include-folders`, `--include-inherited`, `--max-depth`, `--out` en CLI; `f`, `i`, `e` en TUI), así como **enviar por correo** al usuario un resumen HTML con enlaces directos a las bibliotecas y carpetas accesibles vía Microsoft Graph (`me/sendMail`) con respaldo automático a SharePoint `SendEmail` (`--send-email`, `--email-to`, `--email-cc`, `--email-subject`, `--email-method`, `--dry-run` en CLI; `m` en TUI).
- **Papelera de reciclaje** (`/_api/site/RecycleBin` y `/restore()`): explora los ficheros y carpetas eliminados (1ª y 2ª etapa) con filtros por etapa, tipo y texto, selección múltiple y restauración a su ubicación original.
- **Niveles de permiso (Roles personalizados)**: inspecciona los bits `SP.PermissionKind`, crea roles personalizados (desde cero o copiando uno existente), edítalos (`X-HTTP-Method: MERGE`), elimínalos con rollback LIFO en SQLite, expórtalos/impórtalos en JSON y sincroniza automáticamente tanto los faltantes como los divergentes al clonar sitios.

---

## Uso Interactivo (TUI)

Ejecuta `spoiberia` sin argumentos (o `spoiberia tui`):

```bash
spoiberia
```

### Idioma de la TUI (`--lang`)
- **Detección automática (`--lang auto`, por defecto)**: detecta el idioma del sistema operativo en **Linux** (`LC_ALL`/`LC_MESSAGES`/`LANG`), **Windows** (`GetUserDefaultLocaleName`) y **macOS** (`LC_ALL`/`LANG` o `defaults read -g AppleLanguages`). Si el idioma del sistema es español usa **Español**; en cualquier otro caso usa **Inglés**.
- **Parámetro manual o variable de entorno**:
  ```bash
  spoiberia --lang en
  spoiberia --lang es
  SPOIBERIA_LANG=en spoiberia
  ```

### Atajos de Teclado Principales en la TUI
- **Global**: `q` (Salir), `?` (Ayuda), `A` (**Aplicar cambios en Staging**), `1`/`2`/`3`/`4`/`5` (Cambiar entre pestañas del sitio), `O` (Menú Sync SharePoint / Accesos OneDrive / `MembersCanShare` / Bloqueo de gestión de bibliotecas por Integrantes `Edit→Contribute` en el sitio y sus bibliotecas).
- **Selector de Sitios**: `↑`/`↓` (Navegar), `Enter` (Abrir sitio), `/` (Filtrar local), `s` (Buscar en el tenant), `u` (Abrir URL manual), `c` (Fijar como sitio Origen para Clonado).
- **Pestaña 1 (Grupos y Usuarios)**: `Tab`/`←`/`→` (Cambiar panel), `Espacio` (Marcar/desmarcar múltiples grupos en panel izq.), `e`/`E` (Exportar miembros de grupo(s) marcado(s)/actual `e` o de todos los grupos incl. `[SCA]` `E` a CSV/JSON), `a` (Buscar usuario en directorio M365 y asignar al grupo o a `[SCA]`), `d` (Panel izq.: eliminar grupo custom con confirmación, protegiendo `Owners`/`Members`/`Visitors`/`[SCA]`; panel der.: remover usuario del grupo o de `[SCA]`), `g` (Crear grupo), `p` (Editar niveles de permiso del grupo en el sitio).
- **Pestaña 2 (Bibliotecas y Carpetas)**: `Enter` (Entrar en carpeta / subir si `..`), `Backspace`/`u` (Subir nivel), `o` (Menú Sync SharePoint / Accesos OneDrive en biblioteca seleccionada), `O` (Menú en sitio y todas sus bibliotecas, incluyendo `MembersCanShare`), `n` (Nueva carpeta en nivel actual), `b` (Nueva biblioteca), `D` (Eliminar biblioteca personalizada con confirmación; protege la predeterminada), `p`/`d` (Gestionar permisos de carpeta o de biblioteca raíz si el foco está en Bibliotecas: tabla de grupos, `←`/`→` cambiar nivel, `a` añadir grupo, `d` quitar grupo), `P` (Permisos avanzados de herencia en carpeta o biblioteca raíz), `x` (Restaurar herencia del padre / sitio en biblioteca raíz), `i` (Importar matriz CSV/JSON), `e` (Exportar matriz CSV/JSON).
- **Pestaña 3 (Clonar Sitio)**: `Espacio` (Marcar/desmarcar opciones), `s` (URL Sitio Origen), `Enter` (Planificar con progreso en vivo en Staging), `e` (Exportar plan completo a `.json` con progreso en vivo), `i` (Importar plan `.json` validado a Staging), `L` (Abrir log de ejecución y verificación; `f` auto-scroll, `e` exportar `.log`).
- **Pestaña 4 (Otros)**: `↑`/`↓` (Cambiar entre *Métrica de almacenamiento*, *Comprobar permisos de usuario*, *Papelera de reciclaje* y *Niveles de permiso (Roles)*), `Enter` (Entrar en biblioteca/carpeta, elegir usuario, restaurar en papelera o editar rol), `Backspace` (Subir nivel), `u` (Buscar usuario), `s` (Cambiar ámbito o etapa), `f`/`i`/`e`/`m` (En *Comprobar permisos*: activar carpetas con permisos propios `f`, incluir heredadas `i`, exportar CSV/JSON `e` y enviar correo con enlaces `m`), `t` (Filtrar carpetas/ficheros), `/` (Filtrar texto), `o`/`d` (Ordenar papelera por fecha/nombre/tamaño/ubicación y sentido), `Espacio` (Marcar en papelera / alternar permiso en editor de rol), `n`/`e`/`d`/`x`/`i` (Nuevo/Editar/Eliminar/Exportar JSON/Importar JSON en Roles), `R` (Restaurar), `r` (Actualizar/recomprobar).
- **Pestaña 5 (Staging e Historial SQLite)**: `A` (Aplicar cola Staging), `R` (**Revertir transacción completa**), `r` (**Revertir operación individual**), `d` (Descartar ítem de Staging), `X` (Vaciar Staging), `L` (Reabrir último log de ejecución de clonado).

---

## Uso en Modo Comando (CLI para Agentes Autónomos y Scripts)

Todos los subcomandos soportan `--json` (o `-o json|table|csv`) y `--dry-run`:

```bash
# 1. Autenticación
spoiberia auth status --json
spoiberia auth login [--device-code]

# 2. Listar o verificar sitios donde eres Admin o Propietario
spoiberia sites list --json
spoiberia sites check --site "https://contoso.sharepoint.com/sites/MiSitio" --json
spoiberia sites admins --site "https://contoso.sharepoint.com/sites/MiSitio" --json
spoiberia sites storage --site "https://contoso.sharepoint.com/sites/MiSitio" [--library "Documentos" --path "01_Direccion"] --json
spoiberia sites check-permissions --site "https://contoso.sharepoint.com/sites/MiSitio" --user "usuario@contoso.com" [--library "Documentos" --path "01_Direccion"] [--include-folders] [--include-inherited] [--max-depth 2] [--out permisos.csv] [--send-email --dry-run] --json
spoiberia sites recycle-bin --site "https://contoso.sharepoint.com/sites/MiSitio" [--stage all|1|2 --type all|folder|file --search "texto"] --json
spoiberia sites restore-recycle-bin --site "https://contoso.sharepoint.com/sites/MiSitio" --id "<guid>" --dry-run --json
spoiberia sites copy-homepage --source-site "https://contoso.sharepoint.com/sites/PlantillaObra" --target-site "https://contoso.sharepoint.com/sites/NuevaObra" --dry-run --json

# 3. Grupos, miembros y roles de grupo a nivel de sitio
spoiberia groups list --site "https://contoso.sharepoint.com/sites/MiSitio" --json
spoiberia groups members --site "https://contoso.sharepoint.com/sites/MiSitio" --group "MiSitio Members" --json
spoiberia groups set-role --site "https://contoso.sharepoint.com/sites/MiSitio" --group "MiSitio Members" --role "Contribute" --dry-run --json
spoiberia groups grant --site "https://contoso.sharepoint.com/sites/MiSitio" --group "SPO_Custom" --role "Read" --dry-run --json
spoiberia groups revoke --site "https://contoso.sharepoint.com/sites/MiSitio" --group "SPO_Custom" --role "Edit" --dry-run --json
spoiberia groups delete --site "https://contoso.sharepoint.com/sites/MiSitio" --group "SPO_Custom" --dry-run --json   # Solo grupos custom; protege Owners/Members/Visitors/SCA
spoiberia groups export --site "https://contoso.sharepoint.com/sites/MiSitio" --group "MiSitio Members" --group "[SCA]" --out usuarios.csv --json
spoiberia groups export --site "https://contoso.sharepoint.com/sites/MiSitio" --all --include-sca --unique --out usuarios.json --json
spoiberia users search --query "novella" --json

# 4. Asignar o remover usuarios (generando transacción reversible en SQLite)
spoiberia members add \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --group "MiSitio Members" \
  --users "usuario1@contoso.com,usuario2@contoso.com" \
  --note "Alta solicitada por agente" \
  --dry-run --json

# 5. Historial de transacciones y Rollback en SQLite
spoiberia tx list --json
spoiberia tx show 1 --json
spoiberia tx revert 1 --json

# 6. Bibliotecas (incluyendo permisos únicos a nivel de biblioteca raíz), Carpetas (multinivel), Herencia y Matriz Externa (CSV / JSON)
spoiberia libraries permissions \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --json

spoiberia libraries grant \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --group "SPO_Comite_Ejecutivo" \
  --role "Read" \
  --copy-parent-roles \
  --replace-inherited \
  --dry-run --json

spoiberia libraries revoke \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --group "MiSitio Members" \
  --dry-run --json

spoiberia libraries reset-inheritance \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --dry-run --json

# Impedir que Integrantes y grupos custom no-Propietario (con Edit/Design) creen o gestionen bibliotecas (baja a Contribute en sitio, bibliotecas con herencia rota y subsitios; protege Full Control; usa --members-only para limitar solo a Integrantes)
spoiberia libraries member-manage status --site "https://contoso.sharepoint.com/sites/MiSitio" --include-subsites --json
spoiberia libraries member-manage disable --site "https://contoso.sharepoint.com/sites/MiSitio" --include-subsites --dry-run --json
spoiberia libraries member-manage enable --site "https://contoso.sharepoint.com/sites/MiSitio" --dry-run --json

spoiberia folders roles \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --json

spoiberia folders permissions \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --path "01_Direccion/Confidencial/Subnivel" \
  --json

spoiberia folders grant \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --path "01_Direccion/Confidencial" \
  --group "SPO_Comite_Ejecutivo" \
  --group "MiSitio Visitors" \
  --role "Read" \
  --copy-parent-roles \
  --replace-inherited \
  --no-create-group \
  --dry-run --json

spoiberia folders revoke \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --path "01_Direccion/Confidencial" \
  --group "MiSitio Members" \
  --group "SPO_Comite_Ejecutivo" \
  --role "Edit" \
  --dry-run --json

spoiberia folders reset-inheritance \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --path "01_Direccion/Confidencial" \
  --dry-run --json

spoiberia matrix apply \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --file ./examples/sample-permissions.csv \
  --dry-run --json

spoiberia matrix export \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --out ./permisos-exportados.json

# 7. Clonado Completo de un SharePoint en otro (Aditivo por defecto o Destructivo; añade --include-homepage para copiar también la página de inicio)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/PlantillaObra" \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --include-homepage \
  --dry-run --json

# Ejecutar clonado con verificación en destino y exportación de bitácora `.log`
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/PlantillaObra" \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --note "Clonado de plantilla" \
  --log-file ./clone-audit.log --json

# Modo destructivo (borra contenido, grupos, usuarios, SCAs y permisos únicos de biblioteca previos del destino; requiere --confirm-destructive para ejecutar)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/PlantillaObra" \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --mode destructive \
  --dry-run --json

# Exportar e importar un plan completo de clonado en JSON (con validación estricta de destino y protección destructiva)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/PlantillaObra" \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --export-plan ./clone-plan.json --json

spoiberia clone \
  --from-plan ./clone-plan.json \
  --target-site "https://contoso.sharepoint.com/sites/NuevaObra" \
  --dry-run --json

# 8. Control de Sincronización SharePoint y Accesos Directos a OneDrive
spoiberia sync status \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --include-subsites --json

# 8a. Subopción: Solo sincronización offline de SharePoint (`ExcludeFromOfflineClient`)
spoiberia sync sharepoint disable \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --include-subsites \
  --note "Bloquear sincronización SharePoint" \
  --dry-run --json

# 8b. Subopción: Solo botón "Agregar acceso directo a OneDrive" (`CustomFormatter`)
spoiberia sync onedrive disable \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --note "Ocultar acceso directo a OneDrive" \
  --dry-run --json

# 8c. Ambos o mediante `--target sharepoint|onedrive|all`
spoiberia sync disable \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --target all \
  --include-subsites \
  --dry-run --json

spoiberia sync enable \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --library "Documentos" \
  --target sharepoint \
  --dry-run --json

# 9. Control de compartición por miembros (`SP.Web.MembersCanShare`; alias: `share`)
spoiberia sharing status \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --include-subsites --json

spoiberia sharing disable \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --include-subsites \
  --note "Bloquear compartición por miembros" \
  --dry-run --json

spoiberia sharing enable \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --include-subsites \
  --dry-run --json

# 10. Gestión de Niveles de Permiso (Roles personalizados; alias: `role`)
spoiberia roles list --site "https://contoso.sharepoint.com/sites/MiSitio" --custom-only --json
spoiberia roles show --site "https://contoso.sharepoint.com/sites/MiSitio" --name "Colaborar sin borrar" --json

spoiberia roles create \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --name "Colaborar sin borrar" \
  --copy-from "Contribute" \
  --remove-perm "DeleteListItems,DeleteVersions" \
  --dry-run --json

spoiberia roles update \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --name "Colaborar sin borrar" \
  --add-perm "ApproveItems" \
  --dry-run --json

spoiberia roles delete \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --name "Colaborar sin borrar" \
  --dry-run --json

spoiberia roles export \
  --site "https://contoso.sharepoint.com/sites/MiSitio" \
  --out ./roles-export.json --json

spoiberia roles import \
  --site "https://contoso.sharepoint.com/sites/OtroSitio" \
  --file ./roles-export.json \
  --update-existing \
  --dry-run --json
```

---

### Formato del Plan de Clonado JSON (`clone-plan.json`)

El plan exportado (`--export-plan` en CLI o `e` en TUI) guarda la lista ordenada y auditable de operaciones (`StagingOp`) que se ejecutarán en el sitio destino. Ejemplo completo en [`examples/sample-clone-plan.json`](examples/sample-clone-plan.json) y referencia exhaustiva de las 28 variantes `op_type` en [`.agents/skills/spoiberia/references/clone-plan-schema.md`](.agents/skills/spoiberia/references/clone-plan-schema.md).

```json
{
  "version": 1,
  "generated_at": "2026-12-14T12:00:00Z",
  "source_site": "https://contoso.sharepoint.com/sites/PlantillaObra",
  "target_site": "https://contoso.sharepoint.com/sites/NuevaObra",
  "mode": "Additive",
  "note": "Clonado de plantilla estándar de obra",
  "summary": {
    "total_ops": 2,
    "destructive_ops": 0,
    "groups": 1,
    "roles": 0,
    "libraries": 0,
    "folders_and_files": 1,
    "folder_permissions": 0,
    "settings": 0
  },
  "ops": [
    {
      "op_type": "CreateGroup",
      "params": {
        "site_url": "https://contoso.sharepoint.com/sites/NuevaObra",
        "group_title": "SPO_Jefes_Obra",
        "description": "Responsables técnicos de obra"
      }
    },
    {
      "op_type": "ServerSideCopy",
      "params": {
        "source_site_url": "https://contoso.sharepoint.com/sites/PlantillaObra",
        "target_site_url": "https://contoso.sharepoint.com/sites/NuevaObra",
        "source_server_relative_url": "/sites/PlantillaObra/Planos/01_Vigentes",
        "target_folder_server_relative_url": "/sites/NuevaObra/Planos",
        "is_folder": true,
        "overwrite": false
      }
    }
  ]
}
```

- **Campos principales**: `version` (`1`), `generated_at` (RFC3339 UTC), `source_site`, `target_site`, `mode` (`"Additive"` o `"Destructive"`), `note` (opcional), `summary` (contadores por categoría) y `ops` (array de objetos `{ "op_type": "<Variante>", "params": { ... } }`).
- **Validaciones de seguridad al importar (`--from-plan` / `i`)**:
  - Comprueba `version == 1` y valida todas las URLs (`https://*.sharepoint.com...` sin credenciales ni puertos), rutas relativas (sin `..` ni bytes NUL) y GUIDs (`library_id`).
  - Exige coincidencia canónica estricta entre `plan.target_site`, `--target-site` (o el sitio activo en TUI) y el `site_url` de **cada operación** en `ops`.
  - Recalcula `summary` a partir de `ops` al cargar el fichero: si existen operaciones destructivas (`DeleteLibrary`, `DeleteFolder`, `DeleteFile`, `DeleteGroup`, `DeleteRoleDefinition`) o `mode == "Destructive"`, exige `--confirm-destructive` en CLI (salvo `--dry-run`) o escribir `BORRAR`/`DELETE` en TUI.

---

## Skill para Agentes Autónomos

El repositorio incluye una skill operativa lista para agentes en `.agents/skills/spoiberia/SKILL.md` (con el esquema detallado de matrices CSV/JSON en `.agents/skills/spoiberia/references/matrix-schemas.md` y el del plan de clonado JSON en `.agents/skills/spoiberia/references/clone-plan-schema.md`).

Si deseas que esté disponible globalmente fuera de este repositorio, puedes enlazar o copiar `.agents/skills/spoiberia` a `~/.gemini/config/skills/spoiberia`.

---

## Aplicación Android (`arm64-v8a`)

Aplicación nativa en **Kotlin / Jetpack Compose** respaldada por el mismo núcleo Rust (`libspoiberia.so` vía JNI), con soporte multilenguaje reactivo (**Auto**, **Español**, **English**), **Ayuda interna** en cada pantalla, navegación nativa con el botón **«Atrás»** e icono adaptativo de SharePoint sobre fondo rojo.

- **Funcionalidades incluidas** (paridad completa salvo clonación de sitios, exclusiva de escritorio/CLI):
  - **Login OAuth2 + PKCE** mediante Chrome Custom Tabs (sin Device Code).
  - **Sitios, Resumen y Almacenamiento**: búsqueda, apertura por URL HTTPS, uso/cuota, papelera y bibliotecas principales.
  - **Permisos efectivos de usuario**: filtros por biblioteca/carpeta, inclusión de carpetas únicas o heredadas, exportación **CSV/JSON** (SAF) y **correo de acceso** (ES/EN).
  - **Grupos y `[SCA]`**: gestión de Administradores de colección, crear/borrar grupos personalizados, editar roles de sitio y exportar miembros **CSV/JSON**.
  - **Bibliotecas y Carpetas**: crear bibliotecas/subcarpetas, borrar bibliotecas personalizadas (protege la predeterminada), asignar/revocar permisos, romper y restaurar herencia.
  - **Hub «Más»**: **Políticas del sitio** (Sync offline, accesos directos OneDrive, `MembersCanShare`, `member-manage`), **Papelera de reciclaje** (filtros + restauración múltiple), **Roles personalizados** (CRUD + import/export JSON), **Matriz de permisos** (export/import CSV/JSON con previsualización y encolado), **Cola de Staging** e **Historial y Rollback LIFO en SQLite**.
- **Compilación, tests e instalación local**:
  ```bash
  ./scripts/build-android.sh debug      # APK debug (android/app/build/outputs/apk/debug/app-debug.apk)
  ./scripts/build-android.sh release    # APK release R8 (dist/spoiberia-android-arm64.apk)
  gradle -p android testDebugUnitTest   # Tests unitarios y de UI Compose (Robolectric)
  adb install -r android/app/build/outputs/apk/debug/app-debug.apk
  ```
- **Firma de release (opcional)**: si defines `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` y `ANDROID_KEY_PASSWORD` (o en GitHub Secrets con `ANDROID_KEYSTORE_BASE64`), `assembleRelease` firma con tu keystore; si no, usa la clave `debug` como fallback.

---

## Compilación de Binarios Multiplataforma (Linux, Windows, macOS y Android)

Ejecuta el script de construcción para generar los ejecutables autónomos en `./dist/` (añade `SKIP_ANDROID=1` para omitir el APK):

```bash
./scripts/build-release.sh
```

Artefactos generados en `dist/`:
- `dist/spoiberia-linux-x86_64` (Linux ELF 64-bit)
- `dist/spoiberia-windows-x86_64.exe` (Windows PE32+ 64-bit)
- `dist/spoiberia-macos-aarch64` (macOS Apple Silicon Mach-O 64-bit)
- `dist/spoiberia-android-arm64.apk` (Android ARM64 release APK optimizado con R8)
