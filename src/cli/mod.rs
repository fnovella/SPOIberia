use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::auth::AuthManager;
use crate::clone_log::{CloneExecutionState, ExecutionProgressEvent};
use crate::cloner::SiteClonerEngine;
use crate::db::Database;
use crate::importer::MatrixImporter;
use crate::models::{
    analyze_permission_change_impact, format_bytes, CloneConfig, CloneMode,
    FolderInheritanceSummary, StagingOp,
};
use crate::staging::{StagingQueue, TransactionExecutor};
use anyhow::Result;
use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use std::path::PathBuf;


mod output;
mod roles;
mod sync;

use output::*;
use roles::*;
use sync::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
    Csv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CloneModeArg {
    /// Mantiene el contenido existente en destino y añade/sobreescribe lo del origen (por defecto)
    #[value(alias = "aditivo")]
    Additive,
    /// DESTRUCTIVO: elimina bibliotecas, carpetas, archivos, grupos y usuarios existentes en destino antes de clonar
    #[value(alias = "destructivo")]
    Destructive,
}

/// Color palette for CLI help and error output across all commands and subcommands.
pub fn cli_styles() -> Styles {
    Styles::styled()
        .header(AnsiColor::Yellow.on_default() | Effects::BOLD | Effects::UNDERLINE)
        .usage(AnsiColor::Yellow.on_default() | Effects::BOLD | Effects::UNDERLINE)
        .literal(AnsiColor::Cyan.on_default() | Effects::BOLD)
        .placeholder(AnsiColor::Green.on_default())
        .valid(AnsiColor::Green.on_default() | Effects::BOLD)
        .invalid(AnsiColor::Yellow.on_default() | Effects::BOLD)
        .error(AnsiColor::Red.on_default() | Effects::BOLD)
}

#[derive(Debug, Parser)]
#[command(
    name = "spoiberia",
    version,
    styles = cli_styles(),
    about = "SPOIberia — Gestión de Autorizaciones, Aprovisionamiento de Carpetas y Clonado en SharePoint Online (TUI + Agent CLI)"
)]
pub struct Cli {
    /// Formato de salida en modo comando (table, json, csv)
    #[arg(short = 'o', long = "output", global = true, default_value = "table")]
    pub output: OutputFormat,

    /// Atajo para `--output json` (ideal para agentes autónomos)
    #[arg(long = "json", global = true)]
    pub json: bool,

    /// Modo no interactivo (nunca bloquea esperando prompts)
    #[arg(long = "non-interactive", global = true)]
    pub non_interactive: bool,

    /// Idioma de la interfaz TUI (`auto`, `es`, `en`) / TUI language (`auto`, `es`, `en`)
    #[arg(
        long = "lang",
        global = true,
        env = "SPOIBERIA_LANG",
        value_enum,
        default_value_t = crate::i18n::LangArg::Auto
    )]
    pub lang: crate::i18n::LangArg,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

impl Cli {
    pub fn effective_format(&self) -> OutputFormat {
        if self.json {
            OutputFormat::Json
        } else {
            self.output
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Inicia la interfaz interactiva en terminal (TUI) [Por defecto si no se indica subcomando]
    Tui,

    /// Gestión de autenticación OAuth2 contra Microsoft Entra ID (M365)
    Auth {
        #[command(subcommand)]
        action: AuthCommand,
    },

    /// Descubrimiento y verificación de sitios SharePoint donde eres Administrador o Propietario
    Sites {
        #[command(subcommand)]
        action: SitesCommand,
    },

    /// Consulta y creación de grupos de SharePoint de un sitio
    Groups {
        #[command(subcommand)]
        action: GroupsCommand,
    },

    /// Búsqueda de usuarios en el directorio M365 / SharePoint People Picker
    Users {
        #[command(subcommand)]
        action: UsersCommand,
    },

    /// Asignar o remover usuarios en grupos de SharePoint (registra transacción reversible en SQLite)
    Members {
        #[command(subcommand)]
        action: MembersCommand,
    },

    /// Historial de transacciones en SQLite y reversión (Rollback)
    Tx {
        #[command(subcommand)]
        action: TxCommand,
    },

    /// Gestión de bibliotecas de documentos del sitio y permisos únicos a nivel de biblioteca raíz
    Libraries {
        #[command(subcommand)]
        action: LibrariesCommand,
    },

    /// Creación de carpetas y asignación de permisos únicos por carpeta
    Folders {
        #[command(subcommand)]
        action: FoldersCommand,
    },

    /// Importación y exportación de matriz de carpetas y permisos desde fichero externo (CSV / JSON)
    Matrix {
        #[command(subcommand)]
        action: MatrixCommand,
    },

    /// Clonar completamente un sitio SharePoint Origen en un sitio Destino (grupos, niveles de permiso, datos server-side, permisos, planes JSON y verificación)
    Clone {
        /// URL del sitio SharePoint Origen (obligatorio salvo que se use `--from-plan`)
        #[arg(long = "source-site")]
        source_site: Option<String>,

        /// URL del sitio SharePoint Destino (obligatorio al planificar; con `--from-plan` valida que coincida)
        #[arg(long = "target-site")]
        target_site: Option<String>,

        /// Bibliotecas a clonar separadas por coma (o "all" para todas)
        #[arg(long = "libraries", default_value = "all")]
        libraries: String,

        /// Carpeta base opcional dentro de la biblioteca destino
        #[arg(long = "target-base-folder", default_value = "")]
        target_base_folder: String,

        /// Omitir clonado de grupos y miembros del sitio
        #[arg(long = "skip-groups")]
        skip_groups: bool,

        /// Omitir copia Server-Side de carpetas y archivos
        #[arg(long = "skip-files")]
        skip_files: bool,

        /// Omitir replicación de permisos únicos en carpetas
        #[arg(long = "skip-unique-permissions")]
        skip_unique_permissions: bool,

        /// Sobreescribir archivos existentes en el destino
        #[arg(long = "overwrite")]
        overwrite: bool,

        /// Copiar también la página de inicio moderna (`WelcomePage`, `SitePages/*.aspx`, `SiteAssets` y reescritura de URLs/GUIDs)
        #[arg(long = "include-homepage")]
        include_homepage: bool,

        /// Modo de clonado: `additive` (por defecto) o `destructive` (BORRA contenido y grupos previos del destino)
        #[arg(long = "mode", value_enum, default_value_t = CloneModeArg::Additive)]
        mode: CloneModeArg,

        /// Confirmación explícita requerida para ejecutar `--mode destructive` o un `--from-plan` con operaciones destructivas sin `--dry-run`
        #[arg(long = "confirm-destructive")]
        confirm_destructive: bool,

        /// Nota descriptiva para la transacción en SQLite
        #[arg(long = "note")]
        note: Option<String>,

        /// Previsualizar el plan de clonado sin aplicarlo
        #[arg(long = "dry-run")]
        dry_run: bool,

        /// Exportar el log detallado de ejecución y verificación en destino a un fichero `.log`
        #[arg(long = "log-file")]
        log_file: Option<PathBuf>,

        /// Exportar el plan completo de clonado a un fichero `.json` sin ejecutar cambios en SharePoint
        #[arg(long = "export-plan")]
        export_plan: Option<PathBuf>,

        /// Importar y ejecutar un plan de clonado `.json` validando `target_site`, URLs, rutas y GUIDs
        #[arg(long = "from-plan")]
        from_plan: Option<PathBuf>,
    },

    /// Consultar, activar o desactivar la sincronización offline (OneDrive Sync / Accesos directos)
    Sync {
        #[command(subcommand)]
        action: SyncCommand,
    },

    /// Consultar, permitir o impedir que los miembros generen enlaces de compartición (`SP.Web.MembersCanShare`)
    #[command(visible_alias = "share")]
    Sharing {
        #[command(subcommand)]
        action: SharingCommand,
    },

    /// Gestión completa de niveles de permiso (roles personalizados: listar, crear, editar, eliminar, exportar e importar JSON)
    #[command(visible_alias = "role")]
    Roles {
        #[command(subcommand)]
        action: RolesCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    /// Muestra el estado de la sesión actual
    Status,
    /// Inicia sesión en Microsoft 365 (Browser PKCE por defecto o --device-code)
    Login {
        #[arg(long = "device-code")]
        device_code: bool,
        #[arg(short = 'u', long = "email", visible_alias = "user")]
        email: Option<String>,
        #[arg(long = "tenant")]
        tenant: Option<String>,
        #[arg(long = "client-id")]
        client_id: Option<String>,
    },
    /// Cierra la sesión actual y elimina los tokens cacheados
    Logout,
}

#[derive(Debug, Subcommand)]
pub enum SitesCommand {
    /// Lista los sitios SharePoint donde eres Administrador o Propietario
    List {
        /// Filtro o palabra clave de búsqueda en el tenant
        #[arg(short = 's', long = "search")]
        search: Option<String>,
        /// Filtrar por rol: all, admin, owner
        #[arg(long = "role", default_value = "all")]
        role: String,
        /// Mostrar primero la caché local de SQLite sin consultar la red
        #[arg(long = "cached")]
        cached: bool,
    },
    /// Verifica el rol del usuario actual en un sitio SharePoint específico por URL
    Check {
        #[arg(long = "site")]
        site: String,
    },
    /// Lista los Administradores de colección de sitios (SCA), Propietarios del sitio y Owners del grupo M365
    Admins {
        #[arg(long = "site")]
        site: String,
    },
    /// Muestra métricas de almacenamiento del sitio (y opcionalmente de una biblioteca o carpeta)
    Storage {
        #[arg(long = "site")]
        site: String,
        /// Nombre de la biblioteca de documentos (opcional; si se omite muestra todas las bibliotecas)
        #[arg(long = "library")]
        library: Option<String>,
        /// Ruta relativa de carpeta dentro de la biblioteca (requiere --library)
        #[arg(long = "path")]
        path: Option<String>,
    },
    /// Comprueba los permisos efectivos y el origen de acceso de un usuario en el sitio, biblioteca o carpeta
    #[command(name = "check-permissions")]
    CheckPermissions {
        #[arg(long = "site")]
        site: String,
        /// Email, UPN o LoginName del usuario a comprobar
        #[arg(long = "user")]
        user: String,
        /// Nombre de la biblioteca de documentos (opcional; si se omite comprueba a nivel de sitio)
        #[arg(long = "library")]
        library: Option<String>,
        /// Ruta relativa de carpeta dentro de la biblioteca (requiere --library)
        #[arg(long = "path")]
        path: Option<String>,
    },
    /// Lista los elementos (ficheros y carpetas) de la papelera de reciclaje del sitio
    #[command(name = "recycle-bin")]
    RecycleBin {
        #[arg(long = "site")]
        site: String,
        /// Filtrar por etapa: all, 1, 2
        #[arg(long = "stage", default_value = "all")]
        stage: String,
        /// Filtrar por tipo: all, folder, file
        #[arg(long = "type", default_value = "all")]
        item_type: String,
        /// Filtro de texto por nombre, ruta original o usuario que eliminó
        #[arg(long = "search")]
        search: Option<String>,
    },
    /// Restaura uno o varios ficheros/carpetas de la papelera de reciclaje por su GUID
    #[command(name = "restore-recycle-bin")]
    RestoreRecycleBin {
        #[arg(long = "site")]
        site: String,
        /// GUID(s) del elemento en la papelera de reciclaje (puede repetirse --id)
        #[arg(long = "id", required = true)]
        ids: Vec<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Copia la página de inicio moderna (`WelcomePage`, `SiteAssets` y webparts con URLs/GUIDs reescritos) de un sitio a otro
    #[command(name = "copy-homepage")]
    CopyHomepage {
        /// URL del sitio SharePoint Origen
        #[arg(long = "source-site")]
        source_site: String,
        /// URL del sitio SharePoint Destino
        #[arg(long = "target-site")]
        target_site: String,
        /// No sobreescribir la página si ya existe en `SitePages` del destino
        #[arg(long = "no-overwrite")]
        no_overwrite: bool,
        /// Nota descriptiva para la transacción en SQLite
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum GroupsCommand {
    /// Lista los grupos de SharePoint de un sitio y sus niveles de permiso
    List {
        #[arg(long = "site")]
        site: String,
    },
    /// Lista los usuarios miembros de un grupo de SharePoint
    Members {
        #[arg(long = "site")]
        site: String,
        /// ID numérico o nombre exacto del grupo
        #[arg(long = "group")]
        group: String,
    },
    /// Crea un nuevo grupo de SharePoint en el sitio
    Create {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "title")]
        title: String,
        #[arg(long = "description", default_value = "")]
        description: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Asigna un nivel de permiso a un grupo de SharePoint a nivel de sitio (`SP.Web`)
    Grant {
        #[arg(long = "site")]
        site: String,
        /// ID numérico o nombre exacto del grupo
        #[arg(long = "group")]
        group: String,
        /// Nivel de permiso a asignar (ej. Contribute, Edit, Read, Full Control)
        #[arg(long = "role")]
        role: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Revoca un nivel de permiso de un grupo de SharePoint a nivel de sitio (`SP.Web`)
    Revoke {
        #[arg(long = "site")]
        site: String,
        /// ID numérico o nombre exacto del grupo
        #[arg(long = "group")]
        group: String,
        /// Nivel de permiso a revocar (ej. Edit, Contribute)
        #[arg(long = "role")]
        role: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Sustituye los niveles de permiso actuales de un grupo a nivel de sitio por un rol único (ej. Edit -> Contribute)
    #[command(name = "set-role")]
    SetRole {
        #[arg(long = "site")]
        site: String,
        /// ID numérico o nombre exacto del grupo
        #[arg(long = "group")]
        group: String,
        /// Nuevo nivel de permiso único del grupo en el sitio (ej. Contribute)
        #[arg(long = "role")]
        role: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum UsersCommand {
    /// Busca usuarios en el directorio M365 y SharePoint People Picker
    Search {
        #[arg(short = 'q', long = "query")]
        query: String,
        #[arg(long = "site")]
        site: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum MembersCommand {
    /// Asigna uno o varios usuarios (separados por coma) a un grupo de SharePoint
    Add {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "group")]
        group: String,
        /// Emails o UPNs separados por coma
        #[arg(long = "users")]
        users: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Remueve uno o varios usuarios (separados por coma) de un grupo de SharePoint
    Remove {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "group")]
        group: String,
        /// Emails o UPNs separados por coma
        #[arg(long = "users")]
        users: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum TxCommand {
    /// Lista las transacciones registradas en SQLite
    List {
        #[arg(long = "site")]
        site: Option<String>,
        #[arg(long = "limit", default_value_t = 30)]
        limit: usize,
    },
    /// Muestra el detalle y las operaciones individuales de una transacción
    Show {
        /// ID de la transacción en SQLite
        tx_id: i64,
    },
    /// Revierte (Rollback) una transacción completa o una operación individual en orden inverso LIFO
    Revert {
        /// ID de la transacción en SQLite
        tx_id: i64,
        /// Revertir únicamente esta operación dentro de la transacción
        #[arg(long = "op-id")]
        op_id: Option<i64>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum LibrariesCommand {
    /// Lista las bibliotecas de documentos del sitio
    List {
        #[arg(long = "site")]
        site: String,
    },
    /// Crea una nueva biblioteca de documentos en el sitio
    Create {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "title")]
        title: String,
        #[arg(long = "description", default_value = "")]
        description: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Consulta los permisos actuales (y si hereda del sitio o tiene herencia rota) de una biblioteca raíz
    Permissions {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
    },
    /// Asigna permisos únicos a nivel de biblioteca raíz (rompe herencia si heredaba del sitio)
    Grant {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        /// Nombre(s) de grupo de SharePoint
        #[arg(long = "group")]
        group: Vec<String>,
        /// Email/UPN o LoginName de usuario(s) directo(s)
        #[arg(long = "user")]
        user: Vec<String>,
        /// Nivel de permiso (Read, Contribute, Edit, Full Control o nivel personalizado)
        #[arg(long = "role")]
        role: String,
        /// Al romper herencia por primera vez, copiar los permisos actuales del sitio (por defecto: false)
        #[arg(long = "copy-parent-roles")]
        copy_parent_roles: bool,
        /// Limpiar permisos únicos en subcarpetas/archivos hijos al romper herencia
        #[arg(long = "clear-subscopes")]
        clear_subscopes: bool,
        /// Si ya tiene roles copiados del sitio, reemplazar roles anteriores de los grupos/usuarios indicados
        #[arg(long = "replace-inherited")]
        replace_inherited: bool,
        /// No crear automáticamente el grupo de SharePoint si aún no existe
        #[arg(long = "no-create-group")]
        no_create_group: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Revoca permisos a nivel de biblioteca raíz (rompe herencia si es necesario para aislarla del sitio)
    Revoke {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        /// Nombre(s) de grupo de SharePoint
        #[arg(long = "group")]
        group: Vec<String>,
        /// Email/UPN o LoginName de usuario(s) directo(s)
        #[arg(long = "user")]
        user: Vec<String>,
        /// Nivel de permiso específico a revocar (si se omite, revoca todos sus roles en la biblioteca)
        #[arg(long = "role")]
        role: Option<String>,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Restaura la herencia de permisos de la biblioteca raíz desde el sitio (`ResetRoleInheritance`)
    ResetInheritance {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Consulta o restringe que los Integrantes (`AssociatedMember`) creen o gestionen bibliotecas (`ManageLists` / `Edit -> Contribute`)
    #[command(name = "member-manage", visible_alias = "restrict-members")]
    MemberManage {
        #[command(subcommand)]
        action: MemberManageCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum MemberManageCommand {
    /// Consulta si Integrantes o grupos personalizados no-Propietario tienen `ManageLists` en el sitio o bibliotecas únicas
    Status {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        /// Omitir comprobación de bibliotecas con herencia rota (solo nivel de sitio)
        #[arg(long = "skip-libraries")]
        skip_libraries: bool,
        /// Comprobar solo `AssociatedMember` (omitir grupos personalizados no-Propietario)
        #[arg(long = "members-only")]
        members_only: bool,
    },
    /// Impide que Integrantes y grupos custom no-Propietario creen o gestionen bibliotecas (`Edit`/`Design` -> `Contribute`)
    Disable {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        /// Omitir corrección de bibliotecas con herencia rota (solo nivel de sitio)
        #[arg(long = "skip-libraries")]
        skip_libraries: bool,
        /// Restringir solo `AssociatedMember` (no tocar grupos personalizados no-Propietario)
        #[arg(long = "members-only")]
        members_only: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Permite de nuevo que Integrantes cree y gestione bibliotecas (restaura `Contribute` -> `Edit` a nivel de sitio)
    Enable {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum FoldersCommand {
    /// Lista las carpetas dentro de una biblioteca (y sus permisos únicos si tienen herencia rota)
    List {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "path")]
        path: Option<String>,
    },
    /// Crea una carpeta (o ruta de subcarpetas) dentro de una biblioteca
    Create {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "path")]
        path: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Rompe herencia (si hereda) y asigna un nivel de permiso a uno o más grupos/usuarios sobre una carpeta
    Grant {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "path")]
        path: String,
        #[arg(long = "group", required = true)]
        group: Vec<String>,
        #[arg(long = "role", default_value = "Read")]
        role: String,
        #[arg(long = "principal-type", default_value = "SharePointGroup")]
        principal_type: String,
        #[arg(long = "create-group", default_value_t = true)]
        create_group: bool,
        #[arg(long = "no-create-group", default_value_t = false)]
        no_create_group: bool,
        #[arg(long = "copy-parent-roles", default_value_t = false)]
        copy_parent_roles: bool,
        #[arg(long = "replace-inherited", default_value_t = false)]
        replace_inherited: bool,
        #[arg(long = "clear-subscopes", default_value_t = false)]
        clear_subscopes: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Consulta la cadena de herencia de permisos y roles efectivos de una carpeta (cualquier nivel)
    Permissions {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "path", default_value = "")]
        path: String,
    },
    /// Revoca un nivel de permiso de uno o más grupos/usuarios sobre una carpeta (rompe herencia copiando roles padre si hereda)
    Revoke {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "path")]
        path: String,
        #[arg(long = "group", required = true)]
        group: Vec<String>,
        #[arg(long = "role")]
        role: String,
        #[arg(long = "principal-type", default_value = "SharePointGroup")]
        principal_type: String,
        #[arg(long = "break-inheritance", default_value_t = true)]
        break_inheritance: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Lista los niveles de permiso (Role Definitions) disponibles en el sitio
    Roles {
        #[arg(long = "site")]
        site: String,
    },
    /// Restaura la herencia de permisos del nivel padre eliminando los permisos únicos de una carpeta
    ResetInheritance {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "path")]
        path: String,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum MatrixCommand {
    /// Carga y aplica una matriz de carpetas y permisos desde un archivo externo (.csv o .json)
    Apply {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "file")]
        file: PathBuf,
        #[arg(long = "library")]
        library: Option<String>,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Exporta la matriz actual de carpetas con permisos únicos de una biblioteca a .csv o .json
    Export {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", default_value = "Documents")]
        library: String,
        #[arg(long = "out")]
        out: PathBuf,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SyncTarget {
    /// Ambos: sincronización offline de SharePoint y accesos directos a OneDrive
    All,
    /// Solo sincronización offline de SharePoint (`ExcludeFromOfflineClient`)
    #[value(alias = "offline", alias = "spo")]
    Sharepoint,
    /// Solo botón "Agregar acceso directo a OneDrive" (`CustomFormatter`)
    #[value(alias = "shortcuts", alias = "accesos")]
    Onedrive,
}

#[derive(Debug, Subcommand)]
pub enum SyncCommand {
    /// Consulta el estado de sincronización offline (`ExcludeFromOfflineClient`) y botón OneDrive del sitio y sus bibliotecas
    Status {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
    },
    /// Gestiona únicamente el bloqueo de sincronización offline de SharePoint (`ExcludeFromOfflineClient`)
    #[command(visible_alias = "offline")]
    Sharepoint {
        #[command(subcommand)]
        action: SharepointSyncCommand,
    },
    /// Gestiona únicamente el botón "Agregar acceso directo a OneDrive" (`CustomFormatter`)
    #[command(visible_alias = "shortcuts")]
    Onedrive {
        #[command(subcommand)]
        action: OneDriveShortcutsCommand,
    },
    /// Desactiva la sincronización offline de SharePoint y/o los accesos directos a OneDrive
    Disable {
        #[arg(long = "site")]
        site: String,
        /// Nombre(s) de biblioteca separados por coma (si se omite, aplica al sitio y todas sus bibliotecas)
        #[arg(long = "library", conflicts_with_all = ["site_only", "libraries_only", "include_subsites"])]
        library: Option<String>,
        /// Aplicar únicamente a nivel de sitio (`SP.Web`), sin modificar bibliotecas individuales
        #[arg(long = "site-only", conflicts_with = "libraries_only")]
        site_only: bool,
        /// Aplicar únicamente a las bibliotecas de documentos, sin modificar el sitio (`SP.Web`)
        #[arg(long = "libraries-only")]
        libraries_only: bool,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        /// Subopción a gestionar: `all` (por defecto), `sharepoint` (solo sync SharePoint) o `onedrive` (solo accesos directos OneDrive)
        #[arg(long = "target", value_enum, default_value_t = SyncTarget::All)]
        target: SyncTarget,
        /// [Compatibilidad] No modificar el JSON View Formatting (`commandBarProps`) de las vistas de biblioteca (equivale a `--target sharepoint`)
        #[arg(long = "skip-view-formatting", conflicts_with = "target")]
        skip_view_formatting: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Reactiva la sincronización offline de SharePoint y/o los accesos directos a OneDrive
    Enable {
        #[arg(long = "site")]
        site: String,
        /// Nombre(s) de biblioteca separados por coma (si se omite, aplica al sitio y todas sus bibliotecas)
        #[arg(long = "library", conflicts_with_all = ["site_only", "libraries_only", "include_subsites"])]
        library: Option<String>,
        /// Aplicar únicamente a nivel de sitio (`SP.Web`), sin modificar bibliotecas individuales
        #[arg(long = "site-only", conflicts_with = "libraries_only")]
        site_only: bool,
        /// Aplicar únicamente a las bibliotecas de documentos, sin modificar el sitio (`SP.Web`)
        #[arg(long = "libraries-only")]
        libraries_only: bool,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        /// Subopción a gestionar: `all` (por defecto), `sharepoint` (solo sync SharePoint) o `onedrive` (solo accesos directos OneDrive)
        #[arg(long = "target", value_enum, default_value_t = SyncTarget::All)]
        target: SyncTarget,
        /// [Compatibilidad] No restaurar/quitar el JSON View Formatting (`commandBarProps`) de las vistas de biblioteca (equivale a `--target sharepoint`)
        #[arg(long = "skip-view-formatting", conflicts_with = "target")]
        skip_view_formatting: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SharepointSyncCommand {
    /// Bloquea la sincronización offline de SharePoint (`ExcludeFromOfflineClient = true`)
    Disable {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", conflicts_with_all = ["site_only", "libraries_only", "include_subsites"])]
        library: Option<String>,
        #[arg(long = "site-only", conflicts_with = "libraries_only")]
        site_only: bool,
        #[arg(long = "libraries-only")]
        libraries_only: bool,
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Permite la sincronización offline de SharePoint (`ExcludeFromOfflineClient = false`)
    Enable {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", conflicts_with_all = ["site_only", "libraries_only", "include_subsites"])]
        library: Option<String>,
        #[arg(long = "site-only", conflicts_with = "libraries_only")]
        site_only: bool,
        #[arg(long = "libraries-only")]
        libraries_only: bool,
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum OneDriveShortcutsCommand {
    /// Oculta el botón "Agregar acceso directo a OneDrive" en las vistas de biblioteca
    Disable {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", conflicts_with = "include_subsites")]
        library: Option<String>,
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Restaura el botón "Agregar acceso directo a OneDrive" en las vistas de biblioteca
    Enable {
        #[arg(long = "site")]
        site: String,
        #[arg(long = "library", conflicts_with = "include_subsites")]
        library: Option<String>,
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SharingCommand {
    /// Consulta si los miembros pueden compartir (`SP.Web.MembersCanShare`) en el sitio y sus subsitios
    Status {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
    },
    /// Impide que los miembros compartan archivos/carpetas (`MembersCanShare = false`; solo propietarios y SCA)
    Disable {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Permite que los miembros compartan archivos/carpetas (`MembersCanShare = true`)
    Enable {
        #[arg(long = "site")]
        site: String,
        /// Incluir subsitios de forma recursiva
        #[arg(long = "include-subsites")]
        include_subsites: bool,
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
}

#[allow(clippy::too_many_arguments)]
async fn apply_and_print_queue(
    executor: &TransactionExecutor,
    q: &StagingQueue,
    actor_upn: &str,
    site: &str,
    source_tag: &str,
    note: Option<&str>,
    dry_run: bool,
    format: OutputFormat,
) -> Result<()> {
    let report = executor
        .apply_queue(q, actor_upn, site, site, source_tag, note, dry_run)
        .await?;
    print_execution_report(&report, format)
}

pub async fn run_cli_command(cli: &Cli, cmd: &Commands) -> Result<()> {
    let format = cli.effective_format();
    let lang = crate::i18n::Lang::resolve(cli.lang);
    let auth = AuthManager::new()?;
    let db = Database::open_default()?;
    let graph = GraphClient::new(auth.clone())?;
    let spo = SpoClient::new(auth.clone())?;
    let executor = TransactionExecutor::new(spo.clone(), db.clone());

    let actor_upn = auth
        .load_session()?
        .and_then(|s| s.user_upn)
        .unwrap_or_else(|| "cli-agent".to_string());

    match cmd {
        Commands::Tui => unreachable!(),
        Commands::Auth { action } => match action {
            AuthCommand::Status => {
                if let Some(sess) = auth.load_session()? {
                    let payload = json!({
                        "authenticated": true,
                        "tenant_id": sess.tenant_id,
                        "client_id": sess.client_id,
                        "user_upn": sess.user_upn,
                        "user_display_name": sess.user_display_name,
                        "root_site_url": sess.root_site_url,
                        "cached_resources": sess.tokens.keys().collect::<Vec<_>>(),
                    });
                    print_output(&payload, format, || {
                        println!("Estado: AUTENTICADO");
                        println!("Usuario: {} ({})", sess.user_display_name.unwrap_or_default(), sess.user_upn.unwrap_or_default());
                        println!("Tenant:  {}", sess.tenant_id);
                        println!("Root SPO: {}", sess.root_site_url.unwrap_or_default());
                    })?;
                } else {
                    let payload = json!({ "authenticated": false });
                    print_output(&payload, format, || {
                        println!("Estado: NO AUTENTICADO (ejecuta `spoiberia auth login`)");
                    })?;
                }
            }
            AuthCommand::Login {
                device_code,
                email,
                tenant,
                client_id,
            } => {
                let mut target = email.clone().or_else(|| tenant.clone());
                if target.is_none()
                    && auth.detect_default_login_hint().is_none()
                    && !cli.non_interactive
                {
                    use std::io::Write;
                    eprint!("Correo corporativo M365 (ej. usuario@dominio.com): ");
                    let _ = std::io::stderr().flush();
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    let trimmed = line.trim().to_string();
                    if !trimmed.is_empty() {
                        target = Some(trimmed);
                    }
                }
                let sess = if *device_code {
                    let (prompt, t, c) = auth
                        .start_device_code(target.as_deref(), client_id.as_deref())
                        .await?;
                    eprintln!("{}", prompt.message);
                    auth.poll_device_code(&prompt, &t, &c).await?
                } else {
                    eprintln!("Abriendo el navegador para iniciar sesión en Microsoft 365...");
                    auth.login_interactive_browser(target.as_deref(), client_id.as_deref())
                        .await?
                };
                let (me, root) = graph.get_me_and_root_site().await?;
                let payload = json!({
                    "status": "AUTHENTICATED",
                    "tenant_id": sess.tenant_id,
                    "user_upn": me.user_principal_name.or(me.mail),
                    "display_name": me.display_name,
                    "root_site_url": root.web_url,
                });
                print_output(&payload, format, || {
                    println!("✓ Sesión iniciada correctamente como {} ({})", payload["display_name"], payload["user_upn"]);
                })?;
            }
            AuthCommand::Logout => {
                auth.logout()?;
                let payload = json!({ "status": "LOGGED_OUT" });
                print_output(&payload, format, || {
                    println!("✓ Sesión cerrada correctamente.");
                })?;
            }
        },
        Commands::Sites { action } => match action {
            SitesCommand::List {
                search,
                role,
                cached,
            } => {
                let mut sites = if *cached {
                    db.load_cached_sites()?
                } else {
                    let discovered = spo
                        .discover_admin_and_owner_sites(&graph, search.as_deref())
                        .await?;
                    let _ = db.save_cached_sites(&discovered);
                    discovered
                };
                sites.retain(|s| s.role.matches_filter(role));
                print_output(&sites, format, || {
                    println!("{:<14} | {:<38} | URL", "ROL", "TÍTULO");
                    println!("{}", "-".repeat(95));
                    for s in &sites {
                        println!("{:<14} | {:<38} | {}", s.role.badge(), truncate(&s.title, 38), s.url);
                    }
                })?;
            }
            SitesCommand::Check { site } => {
                let checked = spo.check_user_site_role(site).await?;
                print_output(&checked, format, || match &checked {
                    Some(s) => println!("✓ Tienes acceso de {} en '{}' ({})", s.role.badge(), s.title, s.url),
                    None => println!("✗ No eres Administrador ni Propietario en '{}'", site),
                })?;
            }
            SitesCommand::Admins { site } => {
                let (admins_res, groups_res, m365_res) = tokio::join!(
                    spo.get_site_collection_admins(site),
                    spo.get_site_groups(site),
                    spo.get_site_m365_group_id(site)
                );
                let site_collection_admins = admins_res?;
                let groups = groups_res.unwrap_or_default();
                let owner_grp = groups
                    .into_iter()
                    .find(|g| g.kind == crate::models::GroupKind::AssociatedOwner);
                let (associated_owner_group_title, associated_owner_members) = match owner_grp {
                    Some(g) => {
                        let members = spo.get_group_members(site, g.id).await.unwrap_or_default();
                        (Some(g.title), members)
                    }
                    None => (None, Vec::new()),
                };
                let m365_group_id = m365_res.ok().flatten();
                let m365_group_owners = match m365_group_id.as_deref() {
                    Some(gid) => graph.get_m365_group_owners(gid).await.unwrap_or_default(),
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
                print_output(&report, format, || {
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
                let metrics = spo
                    .get_site_storage_metrics(site, library.as_deref(), path.as_deref())
                    .await?;
                print_output(&metrics, format, || {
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
            } => {
                if path.is_some() && library.is_none() {
                    return Err(anyhow::anyhow!(
                        "Debes especificar --library cuando uses --path"
                    ));
                }
                let report = spo
                    .check_user_permissions(site, user, library.as_deref(), path.as_deref())
                    .await?;
                print_output(&report, format, || {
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
                    println!("Permisos decodificados:");
                    if report.effective_permissions.is_empty() {
                        println!("  (Ninguno)");
                    } else {
                        println!("  {}", report.effective_permissions.join(", "));
                    }
                    for n in &report.notes {
                        println!("ℹ {}", n);
                    }
                })?;
            }
            SitesCommand::RecycleBin {
                site,
                stage,
                item_type,
                search,
            } => {
                let mut report = spo.get_recycle_bin_items(site).await?;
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

                print_output(&report, format, || {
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
                    print_output(&preview, format, || {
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
                    match spo.restore_recycle_bin_item(site, id).await {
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
                print_output(&result, format, || {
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    target_site,
                    "CLI_COPY_HOMEPAGE",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
        },
        Commands::Groups { action } => match action {
            GroupsCommand::List { site } => {
                let groups = spo.get_site_groups(site).await?;
                print_output(&groups, format, || {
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
                let grp = spo.resolve_group(site, group).await?;
                let members = spo.get_group_members(site, grp.id).await?;
                print_output(&members, format, || {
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            GroupsCommand::Grant {
                site,
                group,
                role,
                note,
                dry_run,
            } => {
                let grp = spo.resolve_group(site, group).await?;
                let mut q = StagingQueue::new();
                q.push(StagingOp::AssignSiteRole {
                    site_url: site.clone(),
                    group_title: grp.title,
                    role_name: role.clone(),
                });
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI_GROUP_GRANT",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            GroupsCommand::Revoke {
                site,
                group,
                role,
                note,
                dry_run,
            } => {
                let grp = spo.resolve_group(site, group).await?;
                let mut q = StagingQueue::new();
                q.push(StagingOp::RemoveSiteRole {
                    site_url: site.clone(),
                    group_title: grp.title,
                    role_name: role.clone(),
                });
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI_GROUP_REVOKE",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            GroupsCommand::SetRole {
                site,
                group,
                role,
                note,
                dry_run,
            } => {
                let grp = spo.resolve_group(site, group).await?;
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
                        format,
                        || println!("{}", msg),
                    )?;
                } else {
                    apply_and_print_queue(
                        &executor,
                        &q,
                        &actor_upn,
                        site,
                        "CLI_GROUP_SET_ROLE",
                        note.as_deref(),
                        *dry_run,
                        format,
                    )
                    .await?;
                }
            }
        },
        Commands::Users { action } => match action {
            UsersCommand::Search { query, site } => {
                let mut users = graph.search_directory_users(query).await.unwrap_or_default();
                if users.is_empty() {
                    if let Some(s_url) = site {
                        users = spo.search_people_picker(s_url, query).await.unwrap_or_default();
                    }
                }
                print_output(&users, format, || {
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
        },
        Commands::Members { action } => match action {
            MembersCommand::Add {
                site,
                group,
                users,
                note,
                dry_run,
            } => {
                let grp = spo.resolve_group(site, group).await?;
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            MembersCommand::Remove {
                site,
                group,
                users,
                note,
                dry_run,
            } => {
                let grp = spo.resolve_group(site, group).await?;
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
        },
        Commands::Tx { action } => match action {
            TxCommand::List { site, limit } => {
                let txs = db.list_transactions(site.as_deref(), *limit)?;
                print_output(&txs, format, || {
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
                let tx = db.get_transaction(*tx_id)?;
                let ops = db.get_transaction_operations(*tx_id)?;
                let payload = json!({
                    "transaction": tx,
                    "operations": ops,
                });
                print_output(&payload, format, || {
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
                    executor.revert_transaction(*tx_id, *op_id, *dry_run).await?;
                let payload = json!({
                    "transaction": updated_tx,
                    "reverted_operations": ops_summary,
                    "dry_run": dry_run,
                });
                print_output(&payload, format, || {
                    println!(
                        "Resultado Rollback Transacción #{} -> Estado: {}",
                        updated_tx.id, updated_tx.status
                    );
                    for s in &ops_summary {
                        println!("  [{:<14}] {}", s.status, s.target);
                    }
                })?;
            }
        },
        Commands::Libraries { action } => match action {
            LibrariesCommand::List { site } => {
                let libs = spo.get_document_libraries(site).await?;
                print_output(&libs, format, || {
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            LibrariesCommand::Permissions { site, library } => {
                let libs = spo.get_document_libraries(site).await?;
                let lib = libs
                    .into_iter()
                    .find(|l| {
                        l.title.eq_ignore_ascii_case(library)
                            || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                    })?;
                let info = spo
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
                print_output(&payload, format, || {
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
                let libs = spo.get_document_libraries(site).await?;
                let lib = libs
                    .into_iter()
                    .find(|l| {
                        l.title.eq_ignore_ascii_case(library)
                            || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                    })?;
                let info = spo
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI_LIBRARY_GRANT",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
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
                let libs = spo.get_document_libraries(site).await?;
                let lib = libs
                    .into_iter()
                    .find(|l| {
                        l.title.eq_ignore_ascii_case(library)
                            || (library.eq_ignore_ascii_case("Documents") && l.is_default_documents)
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("No se encontró la biblioteca '{}' en '{}'", library, site)
                    })?;
                let info = spo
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI_LIBRARY_REVOKE",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            LibrariesCommand::ResetInheritance {
                site,
                library,
                note,
                dry_run,
            } => {
                let libs = spo.get_document_libraries(site).await?;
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
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI_LIBRARY_RESET_INHERITANCE",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            LibrariesCommand::MemberManage { action } => match action {
                MemberManageCommand::Status {
                    site,
                    include_subsites,
                    skip_libraries,
                    members_only,
                } => {
                    let status = spo
                        .get_site_members_library_restriction_status(
                            site,
                            *include_subsites,
                            !*skip_libraries,
                            !*members_only,
                        )
                        .await?;
                    print_output(&status, format, || {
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
                    let status = spo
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
                            format,
                            || println!("{}", msg),
                        )?;
                    } else {
                        apply_and_print_queue(
                            &executor,
                            &q,
                            &actor_upn,
                            site,
                            "CLI_MEMBERS_RESTRICT_LIBRARIES",
                            note.as_deref(),
                            *dry_run,
                            format,
                        )
                        .await?;
                    }
                }
                MemberManageCommand::Enable {
                    site,
                    include_subsites,
                    note,
                    dry_run,
                } => {
                    let status = spo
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
                            format,
                            || println!("{}", msg),
                        )?;
                    } else {
                        apply_and_print_queue(
                            &executor,
                            &q,
                            &actor_upn,
                            site,
                            "CLI_MEMBERS_ALLOW_LIBRARIES",
                            note.as_deref(),
                            *dry_run,
                            format,
                        )
                        .await?;
                    }
                }
            },
        },
        Commands::Folders { action } => match action {
            FoldersCommand::List {
                site,
                library,
                path,
            } => {
                let (ancestors, folders) = spo
                    .list_folders_with_context(site, library, path.as_deref())
                    .await?;
                let inh = FolderInheritanceSummary::from_ancestors(&ancestors, crate::i18n::Lang::Es);
                print_output(&folders, format, || {
                    println!(
                        "Herencia actual: {} | Nivel: {}",
                        inh.inherited_from_label,
                        path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("(Raíz)")
                    );
                    println!(
                        "{:<34} | {:<22} | PERMISOS EFECTIVOS",
                        "CARPETA (RUTA RELATIVA)", "HERENCIA"
                    );
                    println!("{}", "-".repeat(100));
                    for f in &folders {
                        let perms_source = if f.has_unique_role_assignments {
                            &f.role_assignments
                        } else {
                            &inh.inherited_roles
                        };
                        let perms_str = if perms_source.is_empty() {
                            format!("(Hereda de {})", inh.inherited_from_label)
                        } else {
                            let joined = perms_source
                                .iter()
                                .map(|r| format!("{}: [{}]", r.principal_title, r.roles.join(",")))
                                .collect::<Vec<_>>()
                                .join("; ");
                            if f.has_unique_role_assignments {
                                joined
                            } else {
                                format!("(↳) {}", joined)
                            }
                        };
                        let inherit_col = if f.has_unique_role_assignments {
                            "Sí (Únicos)".to_string()
                        } else {
                            format!("↳ {}", truncate(&inh.inherited_from_label, 19))
                        };
                        println!(
                            "{:<34} | {:<22} | {}",
                            truncate(&f.relative_path, 34),
                            inherit_col,
                            perms_str
                        );
                    }
                })?;
            }
            FoldersCommand::Create {
                site,
                library,
                path,
                note,
                dry_run,
            } => {
                let mut q = StagingQueue::new();
                q.push(StagingOp::CreateFolder {
                    site_url: site.clone(),
                    library_title: library.clone(),
                    relative_folder_path: path.clone(),
                });
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            FoldersCommand::Grant {
                site,
                library,
                path,
                group,
                role,
                principal_type,
                create_group,
                no_create_group,
                copy_parent_roles,
                replace_inherited,
                clear_subscopes,
                note,
                dry_run,
            } => {
                let mut q = StagingQueue::new();
                let should_create_group = *create_group && !*no_create_group;
                let chain = spo
                    .get_folder_inheritance_chain(site, library, Some(path))
                    .await
                    .ok();
                let already_unique = chain
                    .as_ref()
                    .and_then(|c| c.last().map(|a| a.has_unique_role_assignments))
                    .unwrap_or(false);

                q.push(StagingOp::CreateFolder {
                    site_url: site.clone(),
                    library_title: library.clone(),
                    relative_folder_path: path.clone(),
                });
                if !already_unique || *clear_subscopes {
                    q.push(StagingOp::BreakFolderInheritance {
                        site_url: site.clone(),
                        library_title: library.clone(),
                        relative_folder_path: path.clone(),
                        copy_parent_roles: *copy_parent_roles,
                        clear_subscopes: *clear_subscopes,
                    });
                }

                for grp in group {
                    if should_create_group && principal_type.eq_ignore_ascii_case("SharePointGroup") {
                        q.push(StagingOp::CreateGroup {
                            site_url: site.clone(),
                            group_title: grp.clone(),
                            description: format!("Grupo creado para carpeta {}", path),
                        });
                    }

                    if *replace_inherited {
                        if let Some(ref chain) = chain {
                            let (target_unique, target_roles, parent_inh) =
                                if let Some(last) = chain.last().filter(|a| !a.relative_path.is_empty())
                                {
                                    if last.has_unique_role_assignments {
                                        let p_inh = FolderInheritanceSummary::from_ancestors(
                                            &chain[..chain.len().saturating_sub(1)],
                                            crate::i18n::Lang::Es,
                                        );
                                        (true, last.role_assignments.clone(), p_inh)
                                    } else {
                                        (
                                            false,
                                            Vec::new(),
                                            FolderInheritanceSummary::from_ancestors(
                                                chain,
                                                crate::i18n::Lang::Es,
                                            ),
                                        )
                                    }
                                } else {
                                    (
                                        false,
                                        Vec::new(),
                                        FolderInheritanceSummary::from_ancestors(
                                            chain,
                                            crate::i18n::Lang::Es,
                                        ),
                                    )
                                };
                            let impact = analyze_permission_change_impact(
                                target_unique,
                                &target_roles,
                                &parent_inh,
                                grp,
                                role,
                                *copy_parent_roles,
                                *clear_subscopes,
                            );
                            for old_role in impact.conflicting_roles {
                                q.push(StagingOp::RemoveFolderRole {
                                    site_url: site.clone(),
                                    library_title: library.clone(),
                                    relative_folder_path: path.clone(),
                                    principal_name: grp.clone(),
                                    principal_type: principal_type.clone(),
                                    role_name: old_role,
                                });
                            }
                        }
                    }

                    q.push(StagingOp::AssignFolderRole {
                        site_url: site.clone(),
                        library_title: library.clone(),
                        relative_folder_path: path.clone(),
                        principal_name: grp.clone(),
                        principal_type: principal_type.clone(),
                        role_name: role.clone(),
                        create_group_if_missing: should_create_group,
                    });
                }

                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            FoldersCommand::Permissions {
                site,
                library,
                path,
            } => {
                let sub = if path.trim().is_empty() {
                    None
                } else {
                    Some(path.as_str())
                };
                let chain = spo
                    .get_folder_inheritance_chain(site, library, sub)
                    .await?;
                let target = chain.last().cloned();
                let is_unique = target
                    .as_ref()
                    .map(|t| t.has_unique_role_assignments)
                    .unwrap_or(false);
                let parent_slice = if is_unique && chain.len() > 1 {
                    &chain[..chain.len() - 1]
                } else {
                    &chain[..]
                };
                let inh =
                    FolderInheritanceSummary::from_ancestors(parent_slice, crate::i18n::Lang::Es);
                let effective_roles = if is_unique {
                    target
                        .as_ref()
                        .map(|t| t.role_assignments.clone())
                        .unwrap_or_default()
                } else {
                    inh.inherited_roles.clone()
                };
                let payload = json!({
                    "site_url": site,
                    "library": library,
                    "path": path,
                    "has_unique_role_assignments": is_unique,
                    "inherited_from": if is_unique { serde_json::Value::Null } else { json!(inh.inherited_from_label) },
                    "effective_roles": effective_roles,
                    "ancestors": chain,
                });
                print_output(&payload, format, || {
                    println!(
                        "Carpeta: {}/{} | Herencia rota: {}",
                        library,
                        if path.trim().is_empty() { "(Raíz)" } else { path.trim() },
                        if is_unique { "Sí (Únicos)" } else { "No (Heredados)" }
                    );
                    if !is_unique {
                        println!("Hereda de: {}", inh.inherited_from_label);
                    }
                    println!("\nCadena de ancestros:");
                    println!("{:<32} | {:<10} | ROLES", "NIVEL", "ÚNICOS");
                    println!("{}", "-".repeat(90));
                    for anc in &chain {
                        let lvl = if anc.relative_path.is_empty() {
                            format!("[Biblioteca] {}", anc.name)
                        } else {
                            anc.relative_path.clone()
                        };
                        let roles_s = anc
                            .role_assignments
                            .iter()
                            .map(|r| format!("{}: [{}]", r.principal_title, r.roles.join(",")))
                            .collect::<Vec<_>>()
                            .join("; ");
                        println!(
                            "{:<32} | {:<10} | {}",
                            truncate(&lvl, 32),
                            if anc.has_unique_role_assignments { "Sí" } else { "No" },
                            roles_s
                        );
                    }
                })?;
            }
            FoldersCommand::Revoke {
                site,
                library,
                path,
                group,
                role,
                principal_type,
                break_inheritance,
                note,
                dry_run,
            } => {
                let mut q = StagingQueue::new();
                if *break_inheritance {
                    let already_unique = spo
                        .get_folder_inheritance_chain(site, library, Some(path))
                        .await
                        .ok()
                        .and_then(|c| c.last().map(|a| a.has_unique_role_assignments))
                        .unwrap_or(false);
                    if !already_unique {
                        q.push(StagingOp::BreakFolderInheritance {
                            site_url: site.clone(),
                            library_title: library.clone(),
                            relative_folder_path: path.clone(),
                            copy_parent_roles: true,
                            clear_subscopes: false,
                        });
                    }
                }
                for grp in group {
                    q.push(StagingOp::RemoveFolderRole {
                        site_url: site.clone(),
                        library_title: library.clone(),
                        relative_folder_path: path.clone(),
                        principal_name: grp.clone(),
                        principal_type: principal_type.clone(),
                        role_name: role.clone(),
                    });
                }
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            FoldersCommand::Roles { site } => {
                let defs: Vec<_> = spo
                    .get_role_definitions(site)
                    .await?
                    .into_iter()
                    .filter(|rd| rd.role_type_kind != 1 && rd.role_type_kind != 7)
                    .collect();
                print_output(&defs, format, || {
                    for rd in &defs {
                        println!("- [{}] {} — {}", rd.id, rd.name, rd.description);
                    }
                })?;
            }
            FoldersCommand::ResetInheritance {
                site,
                library,
                path,
                note,
                dry_run,
            } => {
                let mut q = StagingQueue::new();
                q.push(StagingOp::ResetFolderInheritance {
                    site_url: site.clone(),
                    library_title: library.clone(),
                    relative_folder_path: path.clone(),
                });
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    "CLI",
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
        },
        Commands::Matrix { action } => match action {
            MatrixCommand::Apply {
                site,
                file,
                library,
                note,
                dry_run,
            } => {
                let specs = MatrixImporter::load_from_file(file, library.as_deref())?;
                let q = MatrixImporter::specs_to_staging_queue(site, &specs);
                let src_tag = format!(
                    "MATRIX_IMPORT:{}",
                    file.file_name().and_then(|n| n.to_str()).unwrap_or("file")
                );
                apply_and_print_queue(
                    &executor,
                    &q,
                    &actor_upn,
                    site,
                    &src_tag,
                    note.as_deref(),
                    *dry_run,
                    format,
                )
                .await?;
            }
            MatrixCommand::Export { site, library, out } => {
                let count =
                    MatrixImporter::export_library_permissions_to_file(&spo, site, library, out)
                        .await?;
                let payload = json!({
                    "status": "EXPORTED",
                    "site_url": site,
                    "library": library,
                    "folders_with_unique_permissions": count,
                    "output_file": out.display().to_string(),
                });
                print_output(&payload, format, || {
                    println!(
                        "✓ Exportadas {} carpetas con permisos únicos a '{}'",
                        count,
                        out.display()
                    );
                })?;
            }
        },
        Commands::Clone {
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
        } => {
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
                    current_actor_upn: Some(actor_upn.clone()),
                };

                let cloner = SiteClonerEngine::new(spo.clone());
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
                    print_output(&plan, format, || {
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
                let report = executor
                    .apply_queue_with_progress(
                        &q,
                        &actor_upn,
                        &resolved_target,
                        &resolved_target,
                        &src_tag,
                        resolved_note.as_deref(),
                        true,
                        false,
                        lang,
                        None,
                    )
                    .await?;
                print_execution_report(&report, format)?;
            } else {
                let exec_state = std::sync::Mutex::new(CloneExecutionState::new(
                    resolved_source.clone(),
                    resolved_target.clone(),
                    resolved_target.clone(),
                    actor_upn.clone(),
                    resolved_note.clone(),
                    &q.ops,
                    lang,
                ));
                let live_stderr = format == OutputFormat::Table;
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
                        guard.apply_progress_event(ev, lang);
                    }
                };

                let report = executor
                    .apply_queue_with_progress(
                        &q,
                        &actor_upn,
                        &resolved_target,
                        &resolved_target,
                        &src_tag,
                        resolved_note.as_deref(),
                        false,
                        true,
                        lang,
                        Some(&progress_cb),
                    )
                    .await?;

                if let Ok(mut guard) = exec_state.lock() {
                    guard.mark_finished(&report, lang);
                    if let Some(ref path) = log_file {
                        let saved = guard.export_to_file(path, lang)?;
                        if format == OutputFormat::Table {
                            eprintln!("✓ Log de clonado exportado en '{}'", saved);
                        }
                    }
                }
                print_execution_report(&report, format)?;
            }
        }
        Commands::Sync { action } => match action {
            SyncCommand::Status {
                site,
                include_subsites,
            } => {
                let status = spo.get_site_sync_status(site, *include_subsites).await?;
                print_output(&status, format, || {
                    print_site_sync_status_table(&status, 0);
                })?;
            }
            SyncCommand::Sharepoint { action } => match action {
                SharepointSyncCommand::Disable {
                    site,
                    library,
                    site_only,
                    libraries_only,
                    include_subsites,
                    note,
                    dry_run,
                } => {
                    handle_sync_toggle(
                        &spo,
                        &executor,
                        &actor_upn,
                        site,
                        library,
                        *site_only,
                        *libraries_only,
                        *include_subsites,
                        SyncTarget::Sharepoint,
                        note,
                        *dry_run,
                        true,
                        format,
                    )
                    .await?;
                }
                SharepointSyncCommand::Enable {
                    site,
                    library,
                    site_only,
                    libraries_only,
                    include_subsites,
                    note,
                    dry_run,
                } => {
                    handle_sync_toggle(
                        &spo,
                        &executor,
                        &actor_upn,
                        site,
                        library,
                        *site_only,
                        *libraries_only,
                        *include_subsites,
                        SyncTarget::Sharepoint,
                        note,
                        *dry_run,
                        false,
                        format,
                    )
                    .await?;
                }
            },
            SyncCommand::Onedrive { action } => match action {
                OneDriveShortcutsCommand::Disable {
                    site,
                    library,
                    include_subsites,
                    note,
                    dry_run,
                } => {
                    handle_sync_toggle(
                        &spo,
                        &executor,
                        &actor_upn,
                        site,
                        library,
                        false,
                        true,
                        *include_subsites,
                        SyncTarget::Onedrive,
                        note,
                        *dry_run,
                        true,
                        format,
                    )
                    .await?;
                }
                OneDriveShortcutsCommand::Enable {
                    site,
                    library,
                    include_subsites,
                    note,
                    dry_run,
                } => {
                    handle_sync_toggle(
                        &spo,
                        &executor,
                        &actor_upn,
                        site,
                        library,
                        false,
                        true,
                        *include_subsites,
                        SyncTarget::Onedrive,
                        note,
                        *dry_run,
                        false,
                        format,
                    )
                    .await?;
                }
            },
            SyncCommand::Disable {
                site,
                library,
                site_only,
                libraries_only,
                include_subsites,
                target,
                skip_view_formatting,
                note,
                dry_run,
            } => {
                let effective_target = if *skip_view_formatting {
                    SyncTarget::Sharepoint
                } else {
                    *target
                };
                handle_sync_toggle(
                    &spo,
                    &executor,
                    &actor_upn,
                    site,
                    library,
                    *site_only,
                    *libraries_only,
                    *include_subsites,
                    effective_target,
                    note,
                    *dry_run,
                    true,
                    format,
                )
                .await?;
            }
            SyncCommand::Enable {
                site,
                library,
                site_only,
                libraries_only,
                include_subsites,
                target,
                skip_view_formatting,
                note,
                dry_run,
            } => {
                let effective_target = if *skip_view_formatting {
                    SyncTarget::Sharepoint
                } else {
                    *target
                };
                handle_sync_toggle(
                    &spo,
                    &executor,
                    &actor_upn,
                    site,
                    library,
                    *site_only,
                    *libraries_only,
                    *include_subsites,
                    effective_target,
                    note,
                    *dry_run,
                    false,
                    format,
                )
                .await?;
            }
        },
        Commands::Sharing { action } => match action {
            SharingCommand::Status {
                site,
                include_subsites,
            } => {
                let status = spo.get_site_sharing_status(site, *include_subsites).await?;
                print_output(&status, format, || {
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
                    &spo,
                    &executor,
                    &actor_upn,
                    site,
                    *include_subsites,
                    note,
                    *dry_run,
                    false,
                    format,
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
                    &spo,
                    &executor,
                    &actor_upn,
                    site,
                    *include_subsites,
                    note,
                    *dry_run,
                    true,
                    format,
                )
                .await?;
            }
        },
        Commands::Roles { action } => {
            run_roles_command(&spo, &executor, &actor_upn, action, format).await?;
        }
    }

    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn verify_cli_structure() {
        Cli::command().debug_assert();
    }

    #[test]
    fn test_sync_cli_parsing() {
        let status_cli = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "status",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
            "--json",
        ])
        .unwrap();
        assert!(matches!(
            status_cli.command,
            Some(Commands::Sync {
                action: SyncCommand::Status {
                    include_subsites: true,
                    ..
                }
            })
        ));

        let disable_cli = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            disable_cli.command,
            Some(Commands::Sync {
                action: SyncCommand::Disable { dry_run: true, .. }
            })
        ));

        let disable_lib_cli = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
            "--skip-view-formatting",
        ])
        .unwrap();
        match disable_lib_cli.command {
            Some(Commands::Sync {
                action:
                    SyncCommand::Disable {
                        library,
                        skip_view_formatting,
                        ..
                    },
            }) => {
                assert_eq!(library.as_deref(), Some("Documentos"));
                assert!(skip_view_formatting);
            }
            other => panic!("unexpected parsed command: {:?}", other),
        }

        let enable_cli = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "enable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
        ])
        .unwrap();
        assert!(matches!(
            enable_cli.command,
            Some(Commands::Sync {
                action: SyncCommand::Enable {
                    include_subsites: true,
                    ..
                }
            })
        ));

        assert!(Cli::try_parse_from([
            "spoiberia",
            "sync",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
            "--site-only",
        ])
        .is_err());

        assert!(Cli::try_parse_from([
            "spoiberia",
            "sync",
            "enable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--site-only",
            "--libraries-only",
        ])
        .is_err());

        // Suboptions: `sync sharepoint ...`, `sync onedrive ...`, and `--target`
        let sp_disable = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "sharepoint",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
        ])
        .unwrap();
        assert!(matches!(
            sp_disable.command,
            Some(Commands::Sync {
                action: SyncCommand::Sharepoint {
                    action: SharepointSyncCommand::Disable {
                        include_subsites: true,
                        ..
                    }
                }
            })
        ));

        let od_enable = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "onedrive",
            "enable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
        ])
        .unwrap();
        assert!(matches!(
            od_enable.command,
            Some(Commands::Sync {
                action: SyncCommand::Onedrive {
                    action: OneDriveShortcutsCommand::Enable { .. }
                }
            })
        ));

        let target_od = Cli::try_parse_from([
            "spoiberia",
            "sync",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--target",
            "onedrive",
        ])
        .unwrap();
        assert!(matches!(
            target_od.command,
            Some(Commands::Sync {
                action: SyncCommand::Disable {
                    target: SyncTarget::Onedrive,
                    ..
                }
            })
        ));

        // `--skip-view-formatting` conflicts with `--target`
        assert!(Cli::try_parse_from([
            "spoiberia",
            "sync",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--target",
            "all",
            "--skip-view-formatting",
        ])
        .is_err());
    }

    #[test]
    fn test_sharing_cli_parsing() {
        let status = Cli::try_parse_from([
            "spoiberia",
            "sharing",
            "status",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
        ])
        .unwrap();
        assert!(matches!(
            status.command,
            Some(Commands::Sharing {
                action: SharingCommand::Status {
                    include_subsites: true,
                    ..
                }
            })
        ));

        let disable = Cli::try_parse_from([
            "spoiberia",
            "share",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--note",
            "Restringir enlaces",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            disable.command,
            Some(Commands::Sharing {
                action: SharingCommand::Disable {
                    dry_run: true,
                    include_subsites: false,
                    ..
                }
            })
        ));

        let enable = Cli::try_parse_from([
            "spoiberia",
            "sharing",
            "enable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
        ])
        .unwrap();
        assert!(matches!(
            enable.command,
            Some(Commands::Sharing {
                action: SharingCommand::Enable {
                    include_subsites: true,
                    dry_run: false,
                    ..
                }
            })
        ));
    }

    #[test]
    fn test_roles_cli_parsing() {
        let create = Cli::try_parse_from([
            "spoiberia",
            "roles",
            "create",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--name",
            "Colaborar sin borrar",
            "--copy-from",
            "Contribute",
            "--remove-perm",
            "DeleteListItems,DeleteVersions",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            create.command,
            Some(Commands::Roles {
                action: RolesCommand::Create {
                    dry_run: true,
                    ..
                }
            })
        ));

        let imp = Cli::try_parse_from([
            "spoiberia",
            "role",
            "import",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--file",
            "./roles.json",
            "--update-existing",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            imp.command,
            Some(Commands::Roles {
                action: RolesCommand::Import {
                    update_existing: true,
                    dry_run: true,
                    ..
                }
            })
        ));
    }

    #[test]
    fn test_clone_mode_cli_parsing() {
        let additive = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--source-site",
            "https://contoso.sharepoint.com/sites/Src",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
        ])
        .unwrap();
        assert!(matches!(
            additive.command,
            Some(Commands::Clone {
                mode: CloneModeArg::Additive,
                confirm_destructive: false,
                ..
            })
        ));

        let destructive = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--source-site",
            "https://contoso.sharepoint.com/sites/Src",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
            "--mode",
            "destructive",
            "--confirm-destructive",
        ])
        .unwrap();
        assert!(matches!(
            destructive.command,
            Some(Commands::Clone {
                mode: CloneModeArg::Destructive,
                confirm_destructive: true,
                log_file: None,
                ..
            })
        ));

        let with_log = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--source-site",
            "https://contoso.sharepoint.com/sites/Src",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
            "--log-file",
            "/tmp/clone-run.log",
        ])
        .unwrap();
        match with_log.command {
            Some(Commands::Clone { log_file, .. }) => {
                assert_eq!(
                    log_file.as_deref(),
                    Some(std::path::Path::new("/tmp/clone-run.log"))
                );
            }
            other => panic!("unexpected parsed command: {:?}", other),
        }

        let export_plan = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--source-site",
            "https://contoso.sharepoint.com/sites/Src",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
            "--mode",
            "destructive",
            "--export-plan",
            "/tmp/plan.json",
        ])
        .unwrap();
        match export_plan.command {
            Some(Commands::Clone {
                export_plan,
                from_plan,
                mode,
                ..
            }) => {
                assert_eq!(
                    export_plan.as_deref(),
                    Some(std::path::Path::new("/tmp/plan.json"))
                );
                assert!(from_plan.is_none());
                assert_eq!(mode, CloneModeArg::Destructive);
            }
            other => panic!("unexpected parsed command: {:?}", other),
        }

        let from_plan_no_target = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--from-plan",
            "/tmp/plan.json",
            "--dry-run",
        ])
        .unwrap();
        match from_plan_no_target.command {
            Some(Commands::Clone {
                source_site,
                target_site,
                from_plan,
                dry_run,
                confirm_destructive,
                ..
            }) => {
                assert!(source_site.is_none());
                assert!(target_site.is_none());
                assert_eq!(
                    from_plan.as_deref(),
                    Some(std::path::Path::new("/tmp/plan.json"))
                );
                assert!(dry_run);
                assert!(!confirm_destructive);
            }
            other => panic!("unexpected parsed command: {:?}", other),
        }

        let from_plan_with_target = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--from-plan",
            "/tmp/plan.json",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
            "--confirm-destructive",
            "--log-file",
            "/tmp/from-plan.log",
        ])
        .unwrap();
        match from_plan_with_target.command {
            Some(Commands::Clone {
                target_site,
                from_plan,
                confirm_destructive,
                log_file,
                ..
            }) => {
                assert_eq!(
                    target_site.as_deref(),
                    Some("https://contoso.sharepoint.com/sites/Tgt")
                );
                assert_eq!(
                    from_plan.as_deref(),
                    Some(std::path::Path::new("/tmp/plan.json"))
                );
                assert!(confirm_destructive);
                assert_eq!(
                    log_file.as_deref(),
                    Some(std::path::Path::new("/tmp/from-plan.log"))
                );
            }
            other => panic!("unexpected parsed command: {:?}", other),
        }
    }

    #[test]
    fn test_lang_flag_parsing() {
        let cli_en = Cli::try_parse_from(["spoiberia", "--lang", "en"]).unwrap();
        assert_eq!(cli_en.lang, crate::i18n::LangArg::En);

        let cli_es = Cli::try_parse_from(["spoiberia", "--lang", "es", "tui"]).unwrap();
        assert_eq!(cli_es.lang, crate::i18n::LangArg::Es);

        let cli_auto = Cli::try_parse_from(["spoiberia"]).unwrap();
        assert_eq!(cli_auto.lang, crate::i18n::LangArg::Auto);
    }

    #[test]
    fn test_help_output_is_colorized() {
        let mut cmd = Cli::command();
        cmd.build();

        let root_help = cmd.render_long_help().ansi().to_string();
        assert!(root_help.contains("\x1b["), "root help should contain ANSI escapes");
        assert!(
            root_help.contains("\x1b[33m")
                && root_help.contains("\x1b[36m")
                && root_help.contains("\x1b[32m"),
            "root help should contain yellow header, cyan literal, and green placeholder ANSI codes"
        );

        let sync_help = cmd
            .find_subcommand_mut("sync")
            .expect("sync subcommand exists")
            .render_long_help()
            .ansi()
            .to_string();
        assert!(
            sync_help.contains("\x1b["),
            "subcommand help should inherit ANSI escapes"
        );
        assert!(
            sync_help.contains("\x1b[33m") && sync_help.contains("\x1b[36m"),
            "subcommand help should inherit yellow header and cyan literal ANSI codes"
        );
    }

    #[test]
    fn test_folders_tree_and_inheritance_cli_parsing() {
        let perms = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "permissions",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documents",
            "--path",
            "01_Dir/Sub/Deep",
            "--json",
        ])
        .unwrap();
        assert!(matches!(
            perms.command,
            Some(Commands::Folders {
                action: FoldersCommand::Permissions { .. }
            })
        ));

        let grant = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "grant",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--path",
            "01_Dir/Sub",
            "--group",
            "Site Members",
            "--role",
            "Read",
            "--copy-parent-roles",
            "--replace-inherited",
        ])
        .unwrap();
        assert!(matches!(
            grant.command,
            Some(Commands::Folders {
                action: FoldersCommand::Grant {
                    copy_parent_roles: true,
                    replace_inherited: true,
                    ..
                }
            })
        ));

        let revoke = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "revoke",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--path",
            "01_Dir/Sub",
            "--group",
            "Site Members",
            "--role",
            "Edit",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            revoke.command,
            Some(Commands::Folders {
                action: FoldersCommand::Revoke {
                    break_inheritance: true,
                    dry_run: true,
                    ..
                }
            })
        ));

        let reset = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "reset-inheritance",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--path",
            "01_Dir/Sub",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            reset.command,
            Some(Commands::Folders {
                action: FoldersCommand::ResetInheritance { dry_run: true, .. }
            })
        ));

        let multi_grant = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "grant",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--path",
            "01_Dir/Sub",
            "--group",
            "Grupo A",
            "--group",
            "Grupo B",
            "--role",
            "Editar",
            "--no-create-group",
        ])
        .unwrap();
        assert!(matches!(
            multi_grant.command,
            Some(Commands::Folders {
                action: FoldersCommand::Grant {
                    ref group,
                    no_create_group: true,
                    ..
                }
            }) if group == &vec!["Grupo A".to_string(), "Grupo B".to_string()]
        ));

        let multi_revoke = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "revoke",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--path",
            "01_Dir/Sub",
            "--group",
            "Grupo A",
            "--group",
            "Grupo B",
            "--role",
            "Leer",
        ])
        .unwrap();
        assert!(matches!(
            multi_revoke.command,
            Some(Commands::Folders {
                action: FoldersCommand::Revoke { ref group, .. }
            }) if group == &vec!["Grupo A".to_string(), "Grupo B".to_string()]
        ));

        let roles = Cli::try_parse_from([
            "spoiberia",
            "folders",
            "roles",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
        ])
        .unwrap();
        assert!(matches!(
            roles.command,
            Some(Commands::Folders {
                action: FoldersCommand::Roles { .. }
            })
        ));
    }

    #[test]
    fn test_cli_sites_storage_and_check_permissions() {
        let storage_site = Cli::try_parse_from([
            "spoiberia",
            "sites",
            "storage",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
        ])
        .unwrap();
        assert!(matches!(
            storage_site.command,
            Some(Commands::Sites {
                action: SitesCommand::Storage {
                    library: None,
                    path: None,
                    ..
                }
            })
        ));

        let storage_folder = Cli::try_parse_from([
            "spoiberia",
            "sites",
            "storage",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
            "--path",
            "01_Dir/Sub",
        ])
        .unwrap();
        assert!(matches!(
            storage_folder.command,
            Some(Commands::Sites {
                action: SitesCommand::Storage {
                    library: Some(ref lib),
                    path: Some(ref p),
                    ..
                }
            }) if lib == "Documentos" && p == "01_Dir/Sub"
        ));

        let check_perms = Cli::try_parse_from([
            "spoiberia",
            "sites",
            "check-permissions",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--user",
            "ana@contoso.com",
            "--library",
            "Documentos",
            "--path",
            "01_Dir",
        ])
        .unwrap();
        assert!(matches!(
            check_perms.command,
            Some(Commands::Sites {
                action: SitesCommand::CheckPermissions {
                    ref user,
                    library: Some(ref lib),
                    path: Some(ref p),
                    ..
                }
            }) if user == "ana@contoso.com" && lib == "Documentos" && p == "01_Dir"
        ));
    }

    #[test]
    fn test_libraries_permissions_cli_parsing() {
        let perms = Cli::try_parse_from([
            "spoiberia",
            "libraries",
            "permissions",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
        ])
        .unwrap();
        assert!(matches!(
            perms.command,
            Some(Commands::Libraries {
                action: LibrariesCommand::Permissions { ref library, .. }
            }) if library == "Documentos"
        ));

        let grant = Cli::try_parse_from([
            "spoiberia",
            "libraries",
            "grant",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
            "--group",
            "MiGrupo",
            "--role",
            "Read",
            "--copy-parent-roles",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            grant.command,
            Some(Commands::Libraries {
                action: LibrariesCommand::Grant {
                    copy_parent_roles: true,
                    dry_run: true,
                    ..
                }
            })
        ));

        let reset = Cli::try_parse_from([
            "spoiberia",
            "libraries",
            "reset-inheritance",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--library",
            "Documentos",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            reset.command,
            Some(Commands::Libraries {
                action: LibrariesCommand::ResetInheritance { dry_run: true, .. }
            })
        ));
    }

    #[test]
    fn test_groups_site_roles_and_member_manage_cli_parsing() {
        let grant = Cli::try_parse_from([
            "spoiberia",
            "groups",
            "grant",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--group",
            "Test Members",
            "--role",
            "Contribute",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            grant.command,
            Some(Commands::Groups {
                action: GroupsCommand::Grant { dry_run: true, .. }
            })
        ));

        let revoke = Cli::try_parse_from([
            "spoiberia",
            "groups",
            "revoke",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--group",
            "Test Members",
            "--role",
            "Edit",
        ])
        .unwrap();
        assert!(matches!(
            revoke.command,
            Some(Commands::Groups {
                action: GroupsCommand::Revoke { dry_run: false, .. }
            })
        ));

        let set_role = Cli::try_parse_from([
            "spoiberia",
            "groups",
            "set-role",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--group",
            "Test Members",
            "--role",
            "Contribute",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            set_role.command,
            Some(Commands::Groups {
                action: GroupsCommand::SetRole { dry_run: true, .. }
            })
        ));

        let status = Cli::try_parse_from([
            "spoiberia",
            "libraries",
            "member-manage",
            "status",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
            "--members-only",
        ])
        .unwrap();
        assert!(matches!(
            status.command,
            Some(Commands::Libraries {
                action: LibrariesCommand::MemberManage {
                    action: MemberManageCommand::Status {
                        include_subsites: true,
                        skip_libraries: false,
                        members_only: true,
                        ..
                    }
                }
            })
        ));

        let disable_alias = Cli::try_parse_from([
            "spoiberia",
            "libraries",
            "restrict-members",
            "disable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--skip-libraries",
            "--members-only",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            disable_alias.command,
            Some(Commands::Libraries {
                action: LibrariesCommand::MemberManage {
                    action: MemberManageCommand::Disable {
                        skip_libraries: true,
                        members_only: true,
                        dry_run: true,
                        ..
                    }
                }
            })
        ));

        let enable = Cli::try_parse_from([
            "spoiberia",
            "libraries",
            "member-manage",
            "enable",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--include-subsites",
        ])
        .unwrap();
        assert!(matches!(
            enable.command,
            Some(Commands::Libraries {
                action: LibrariesCommand::MemberManage {
                    action: MemberManageCommand::Enable {
                        include_subsites: true,
                        ..
                    }
                }
            })
        ));

        let copy_hp = Cli::try_parse_from([
            "spoiberia",
            "sites",
            "copy-homepage",
            "--source-site",
            "https://contoso.sharepoint.com/sites/Src",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
            "--no-overwrite",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            copy_hp.command,
            Some(Commands::Sites {
                action: SitesCommand::CopyHomepage {
                    no_overwrite: true,
                    dry_run: true,
                    ..
                }
            })
        ));

        let clone_hp = Cli::try_parse_from([
            "spoiberia",
            "clone",
            "--source-site",
            "https://contoso.sharepoint.com/sites/Src",
            "--target-site",
            "https://contoso.sharepoint.com/sites/Tgt",
            "--include-homepage",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            clone_hp.command,
            Some(Commands::Clone {
                include_homepage: true,
                dry_run: true,
                ..
            })
        ));
    }
}
