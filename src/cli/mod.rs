use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::auth::AuthManager;
use crate::db::Database;
use crate::staging::{StagingQueue, TransactionExecutor};
use anyhow::Result;
use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

mod auth;
mod clone;
mod folders;
mod groups;
mod libraries;
mod output;
mod roles;
mod sites;
mod sync;
mod tx;

use auth::*;
use clone::*;
use folders::*;
use groups::*;
use libraries::*;
use output::*;
use roles::*;
use sites::*;
use sync::*;
use tx::*;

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

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum EmailMethodArg {
    Auto,
    Graph,
    Sharepoint,
}

impl From<EmailMethodArg> for crate::access_email::EmailSendMethod {
    fn from(arg: EmailMethodArg) -> Self {
        match arg {
            EmailMethodArg::Auto => crate::access_email::EmailSendMethod::Auto,
            EmailMethodArg::Graph => crate::access_email::EmailSendMethod::Graph,
            EmailMethodArg::Sharepoint => crate::access_email::EmailSendMethod::SharePoint,
        }
    }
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
        /// Incluir bibliotecas y carpetas con permisos propios a las que el usuario tiene acceso (Modo 1)
        #[arg(long = "include-folders")]
        include_folders: bool,
        /// Incluir también subcarpetas que heredan permisos (Modo 2; activa --include-folders)
        #[arg(long = "include-inherited")]
        include_inherited: bool,
        /// Profundidad máxima de carpetas al escanear con --include-folders (por defecto: 2 en bibliotecas >5000 ítems, 3 en el resto; 0 = sin límite)
        #[arg(long = "max-depth")]
        max_depth: Option<usize>,
        /// Exportar el informe a un fichero `.csv` o `.json`
        #[arg(long = "out")]
        out: Option<PathBuf>,
        /// Formato explícito de exportación (`csv` o `json`; por defecto se infiere de `--out`)
        #[arg(long = "export-format", visible_alias = "type", value_enum)]
        export_format: Option<GroupExportFormatArg>,
        /// Enviar por correo al usuario el resumen con enlaces a bibliotecas y carpetas con acceso
        #[arg(long = "send-email")]
        send_email: bool,
        /// Destinatario(s) alternativos separados por coma (por defecto, el email del usuario consultado)
        #[arg(long = "email-to")]
        email_to: Option<String>,
        /// Destinatario(s) en copia (CC) separados por coma
        #[arg(long = "email-cc")]
        email_cc: Option<String>,
        /// Asunto personalizado del correo
        #[arg(long = "email-subject")]
        email_subject: Option<String>,
        /// Método de envío: auto (Graph -> SharePoint), graph o sharepoint
        #[arg(long = "email-method", value_enum, default_value_t = EmailMethodArg::Auto)]
        email_method: EmailMethodArg,
        /// Previsualizar el correo sin enviarlo
        #[arg(long = "dry-run")]
        dry_run: bool,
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
    /// Elimina un grupo custom de SharePoint del sitio (protege Owners, Members, Visitors y SCA)
    Delete {
        #[arg(long = "site")]
        site: String,
        /// ID numérico o nombre exacto del grupo custom a eliminar
        #[arg(long = "group")]
        group: String,
        /// Nota descriptiva para la transacción en SQLite
        #[arg(long = "note")]
        note: Option<String>,
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Exporta los miembros de uno, varios o todos los grupos del sitio a CSV o JSON
    Export {
        #[arg(long = "site")]
        site: String,
        /// ID numérico, nombre exacto del grupo, o `[SCA]` (repetible: --group A --group B)
        #[arg(long = "group")]
        groups: Vec<String>,
        /// Exportar todos los grupos del sitio
        #[arg(long = "all")]
        all: bool,
        /// Incluir también los Administradores de Colección de Sitios (`[SCA]`)
        #[arg(long = "include-sca")]
        include_sca: bool,
        /// Incluir grupos vacíos en CSV (una fila sin usuario)
        #[arg(long = "include-empty")]
        include_empty: bool,
        /// Deduplicar usuarios entre varios grupos (agrupando sus grupos en una columna/lista)
        #[arg(long = "unique")]
        unique: bool,
        /// Ruta del fichero de salida (.csv o .json)
        #[arg(long = "out")]
        out: PathBuf,
        /// Formato explícito (`csv` o `json`; por defecto se infiere de la extensión de `--out`)
        #[arg(long = "export-format", visible_alias = "type", value_enum)]
        export_format: Option<GroupExportFormatArg>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum GroupExportFormatArg {
    Csv,
    Json,
}

impl From<GroupExportFormatArg> for crate::group_export::GroupExportFormat {
    fn from(arg: GroupExportFormatArg) -> Self {
        match arg {
            GroupExportFormatArg::Csv => crate::group_export::GroupExportFormat::Csv,
            GroupExportFormatArg::Json => crate::group_export::GroupExportFormat::Json,
        }
    }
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
    /// Elimina una biblioteca de documentos personalizada del sitio (protege la biblioteca predeterminada)
    Delete {
        #[arg(long = "site")]
        site: String,
        /// Título de la biblioteca a eliminar
        #[arg(long = "library")]
        library: String,
        /// Confirmación explícita requerida para ejecutar el borrado sin `--dry-run`
        #[arg(long = "confirm-delete")]
        confirm_delete: bool,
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


pub(super) struct CliContext {
    pub auth: AuthManager,
    pub db: Database,
    pub graph: GraphClient,
    pub spo: SpoClient,
    pub executor: TransactionExecutor,
    pub actor_upn: String,
    pub format: OutputFormat,
    pub lang: crate::i18n::Lang,
    pub non_interactive: bool,
}

impl CliContext {
    pub(super) async fn apply_and_print(
        &self,
        q: &StagingQueue,
        site: &str,
        source_tag: &str,
        note: Option<&str>,
        dry_run: bool,
    ) -> Result<()> {
        let report = self
            .executor
            .apply_queue(q, &self.actor_upn, site, site, source_tag, note, dry_run)
            .await?;
        print_execution_report(&report, self.format)
    }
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

    let ctx = CliContext {
        auth,
        db,
        graph,
        spo,
        executor,
        actor_upn,
        format,
        lang,
        non_interactive: cli.non_interactive,
    };

    match cmd {
        Commands::Tui => unreachable!(),
        Commands::Auth { action } => run_auth_command(&ctx, action).await,
        Commands::Sites { action } => run_sites_command(&ctx, action).await,
        Commands::Groups { action } => run_groups_command(&ctx, action).await,
        Commands::Users { action } => run_users_command(&ctx, action).await,
        Commands::Members { action } => run_members_command(&ctx, action).await,
        Commands::Tx { action } => run_tx_command(&ctx, action).await,
        Commands::Libraries { action } => run_libraries_command(&ctx, action).await,
        Commands::Folders { action } => run_folders_command(&ctx, action).await,
        Commands::Matrix { action } => run_matrix_command(&ctx, action).await,
        Commands::Clone { .. } => run_clone_command(&ctx, cmd).await,
        Commands::Sync { action } => run_sync_command(&ctx, action).await,
        Commands::Sharing { action } => run_sharing_command(&ctx, action).await,
        Commands::Roles { action } => run_roles_command(&ctx, action).await,
    }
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
    fn test_groups_export_cli_parsing() {
        let multi = Cli::try_parse_from([
            "spoiberia",
            "groups",
            "export",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--group",
            "Integrantes",
            "--group",
            "[SCA]",
            "--out",
            "usuarios.csv",
            "--unique",
        ])
        .unwrap();
        match multi.command {
            Some(Commands::Groups {
                action:
                    GroupsCommand::Export {
                        groups,
                        all,
                        include_sca,
                        unique,
                        out,
                        ..
                    },
            }) => {
                assert_eq!(groups, vec!["Integrantes", "[SCA]"]);
                assert!(!all);
                assert!(!include_sca);
                assert!(unique);
                assert_eq!(out, PathBuf::from("usuarios.csv"));
            }
            other => panic!("Unexpected command: {:?}", other),
        }

        let all_cli = Cli::try_parse_from([
            "spoiberia",
            "groups",
            "export",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--all",
            "--include-sca",
            "--include-empty",
            "--out",
            "report.json",
        ])
        .unwrap();
        assert!(matches!(
            all_cli.command,
            Some(Commands::Groups {
                action: GroupsCommand::Export {
                    all: true,
                    include_sca: true,
                    include_empty: true,
                    ..
                }
            })
        ));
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

        let check_folders = Cli::try_parse_from([
            "spoiberia",
            "sites",
            "check-permissions",
            "--site",
            "https://contoso.sharepoint.com/sites/Test",
            "--user",
            "ana@contoso.com",
            "--include-folders",
            "--include-inherited",
            "--max-depth",
            "4",
            "--out",
            "perms.csv",
            "--send-email",
            "--email-to",
            "otro@contoso.com",
            "--email-cc",
            "jefe@contoso.com",
            "--email-method",
            "auto",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            check_folders.command,
            Some(Commands::Sites {
                action: SitesCommand::CheckPermissions {
                    include_folders: true,
                    include_inherited: true,
                    max_depth: Some(4),
                    out: Some(_),
                    send_email: true,
                    dry_run: true,
                    ..
                }
            })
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

    #[test]
    fn test_groups_delete_cli_parsing() {
        let cli = Cli::try_parse_from([
            "spoiberia",
            "groups",
            "delete",
            "--site",
            "https://contoso.sharepoint.com/sites/Obra1",
            "--group",
            "Custom_Subcontratas",
            "--note",
            "Limpieza",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Groups {
                action: GroupsCommand::Delete {
                    dry_run: true,
                    ..
                }
            })
        ));
    }
}
