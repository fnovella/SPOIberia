use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::auth::{AuthManager, DeviceCodePrompt};
use crate::clone_log::{CloneExecutionState, ExecutionProgressEvent};
use crate::db::Database;
use crate::i18n::Lang;
use crate::models::{
    DirectoryUser, FolderAncestorInfo, FolderInheritanceSummary,
    FolderPermissionEntry, RecycleBinItem, RecycleBinReport, SiteStorageMetrics, SpoFolder,
    SpoGroup, SpoLibrary, SpoRoleDefinition, SpoSite, SpoUser, StagingOp, TransactionOpRecord,
    TransactionRecord, UserEffectivePermissionsReport,
};
use crate::staging::{ExecutionReport, StagingQueue};
use std::collections::HashSet;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};


mod actions;
mod sync;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Auth,
    SiteSelector,
    SiteWorkspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTab {
    GroupsAndUsers,      // Tab 1
    LibrariesAndFolders, // Tab 2
    CloneSite,           // Tab 3
    SiteInfo,            // Tab 4 (Otros: Storage Metrics, User Permissions & Recycle Bin)
    StagingAndHistory,   // Tab 5 (Staging + SQLite History & Rollback)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoSection {
    StorageMetrics,
    CheckPermissions,
    RecycleBin,
    RoleDefinitions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleEditField {
    Name,
    Description,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleBinStageFilter {
    All,
    FirstStage,
    SecondStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleBinTypeFilter {
    All,
    Folders,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleBinSortBy {
    DeletedDate,
    Name,
    Size,
    Location,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFocus {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMenuScope {
    SelectedLibrary,
    SiteAndLibraries,
}

#[derive(Debug, Clone)]
pub enum Modal {
    None,
    Help,
    TextInput {
        title: String,
        prompt: String,
        value: String,
        kind: TextInputKind,
    },
    AddUserToGroup {
        group_id: i64,
        group_title: String,
        query: String,
        results: Vec<DirectoryUser>,
        selected_idx: usize,
        marked_identifiers: HashSet<String>,
        searching: bool,
    },
    ManageGroupSiteRoles {
        group_id: i64,
        group_title: String,
        roles: Vec<(String, String, bool)>, // (role_name, description, currently_assigned_in_sp)
        selected_idx: usize,
    },
    GrantFolderPermission {
        library_title: String,
        relative_folder_path: String,
        target_has_unique_roles: bool,
        target_current_roles: Vec<FolderPermissionEntry>,
        inheritance: FolderInheritanceSummary,
        group_name: String,
        available_groups: Vec<String>,
        group_picker_idx: Option<usize>,
        available_roles: Vec<String>,
        role_idx: usize,
        copy_parent_roles: bool,
        replace_inherited_roles: bool,
        clear_subscopes: bool,
        create_group_if_missing: bool,
        active_field: usize, // 0=group_name, 1=role, 2=copy_parent, 3=replace_inherited, 4=clear_subscopes
    },
    ManageFolderPermissions {
        library_title: String,
        relative_folder_path: String,
        target_has_unique_roles: bool,
        target_current_roles: Vec<FolderPermissionEntry>,
        inheritance: FolderInheritanceSummary,
        entries: Vec<(String, String, String)>, // (principal_title, principal_type, role_name)
        available_roles: Vec<String>,
        selected_idx: usize,
        add_picker: Option<FolderAddGroupPicker>,
    },
    ConfirmResetFolderInheritance {
        library_title: String,
        relative_folder_path: String,
        inheritance: FolderInheritanceSummary,
    },
    ConfirmApplyStaging {
        note: String,
    },
    ConfirmRevertTransaction {
        tx_id: i64,
        only_op_id: Option<i64>,
        summary: String,
    },
    ConfirmDeleteGroup {
        site_url: String,
        group_id: i64,
        group_title: String,
    },
    ConfirmDeleteLibrary {
        site_url: String,
        library_id: String,
        library_title: String,
        item_count: u64,
    },
    SyncControlMenu {
        scope: SyncMenuScope,
        selected_idx: usize, // 0 = Sincronización SharePoint, 1 = Accesos directos OneDrive, 2 = Ambos
    },
    ConfirmDestructiveClone {
        source_url: String,
        target_url: String,
        typed_confirm: String,
    },
    ConfirmDestructiveCloneImport {
        plan_path: String,
        source_url: String,
        target_url: String,
        ops: Vec<StagingOp>,
        destructive_count: usize,
        typed_confirm: String,
    },
    CheckUserPermissionsPicker {
        query: String,
        results: Vec<DirectoryUser>,
        selected_idx: usize,
        searching: bool,
    },
    ConfirmRestoreRecycleBin {
        items: Vec<RecycleBinItem>,
    },
    EditRoleDefinition {
        is_new: bool,
        role_def_id: Option<i64>,
        original_name: String,
        name: String,
        description: String,
        order: i32,
        high: u64,
        low: u64,
        cursor: usize,
        editing_field: Option<RoleEditField>,
    },
    ClonePlanningProgress,
    CloneExecutionLog,
    ConfirmSendAccessEmail {
        to: String,
        cc: String,
        subject: String,
        method: crate::access_email::EmailSendMethod,
        active_field: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderAccessStatus {
    Active,
    Added,
    Changed,
    Removed,
}

#[derive(Debug, Clone)]
pub struct FolderAccessRow {
    pub principal_name: String,
    pub principal_type: String,
    pub original_role: Option<String>,
    pub effective_role: String,
    pub status: FolderAccessStatus,
}

#[derive(Debug, Clone)]
pub struct FolderAddGroupPicker {
    pub filter: String,
    pub available_groups: Vec<String>,
    pub selected_group_idx: usize,
    pub role_idx: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputKind {
    FilterSitesLocal,
    SearchSitesTenant,
    ManualSiteUrl,
    FilterCurrentPane,
    CreateSharePointGroup,
    CreateDocumentLibrary,
    CreateFolderRelativePath,
    ImportMatrixFilePath,
    ExportMatrixFilePath,
    SetCloneSourceUrl,
    CheckPermFolderPath,
    FilterRecycleBin,
    ExportCloneLogPath,
    ExportRoleDefinitions,
    ImportRoleDefinitions,
    ExportClonePlanPath,
    ImportClonePlanPath,
    ExportGroupMembersFilePath { all_groups: bool },
    ExportUserPermissionsFilePath,
}

pub const STANDARD_ROLES: &[&str] = &["Read", "Contribute", "Edit", "Full Control"];

pub enum AsyncEvent {
    AuthCompleted {
        user_upn: String,
        display_name: String,
        root_url: String,
    },
    DeviceCodeReady(DeviceCodePrompt),
    SitesDiscovered(Vec<SpoSite>),
    SingleSiteChecked(SpoSite),
    SiteWorkspaceLoaded {
        groups: Vec<SpoGroup>,
        loaded_group_id: Option<i64>,
        initial_members: Vec<SpoUser>,
        libraries: Vec<SpoLibrary>,
        loaded_library_title: Option<String>,
        loaded_folder_path: String,
        initial_ancestors: Vec<FolderAncestorInfo>,
        initial_folders: Vec<SpoFolder>,
        transactions: Vec<TransactionRecord>,
        site_exclude_from_offline_client: Option<bool>,
        site_members_can_share: Option<bool>,
        role_definitions: Vec<SpoRoleDefinition>,
    },
    RoleDefinitionsLoaded(Vec<SpoRoleDefinition>),
    GroupMembersLoaded {
        group_id: i64,
        members: Vec<SpoUser>,
    },
    LibraryFoldersLoaded {
        library_title: String,
        relative_subpath: String,
        ancestors: Vec<FolderAncestorInfo>,
        folders: Vec<SpoFolder>,
        select_folder_name: Option<String>,
    },
    DirectoryUsersFound {
        query: String,
        results: Vec<DirectoryUser>,
    },
    MatrixImported {
        queue_ops: Vec<StagingOp>,
        source_file: String,
    },
    MatrixExported {
        count: usize,
        path: String,
    },
    GroupMembersExported {
        groups_count: usize,
        total_rows: usize,
        unique_users: usize,
        path: String,
    },
    ClonePlanProgress(crate::clone_log::ClonePlanProgressEvent),
    ClonePlanned {
        queue_ops: Vec<StagingOp>,
        source_url: String,
    },
    ClonePlanExported {
        path: String,
        total_ops: usize,
        destructive_ops: usize,
    },
    StagingApplied {
        report: ExecutionReport,
    },
    CloneExecProgress(ExecutionProgressEvent),
    CloneExecFinished {
        report: ExecutionReport,
    },
    CloneExecFailed(String),
    TransactionReverted {
        tx: TransactionRecord,
        message: String,
    },
    TransactionsLoaded {
        transactions: Vec<TransactionRecord>,
        selected_ops: Vec<TransactionOpRecord>,
    },
    TransactionOpsLoaded {
        tx_id: i64,
        ops: Vec<TransactionOpRecord>,
    },
    StorageMetricsLoaded {
        metrics: SiteStorageMetrics,
        select_entry_name: Option<String>,
    },
    UserPermissionsChecked(UserEffectivePermissionsReport),
    AccessEmailSent {
        to: String,
        method_used: String,
        fallback_note: Option<String>,
    },
    RecycleBinLoaded(RecycleBinReport),
    RecycleBinItemsRestored {
        restored_count: usize,
        failed: Vec<(String, String)>,
    },
    MembersUniqueLibrariesChecked {
        site_url: String,
        unrestricted_libs: Vec<crate::models::LibraryMemberRestrictionEntry>,
    },
    Error(String),
}

pub struct App {
    pub lang: Lang,
    pub should_quit: bool,
    pub screen: Screen,
    pub tab: WorkspaceTab,
    pub focus: PaneFocus,
    pub modal: Modal,

    pub auth: AuthManager,
    pub db: Database,
    pub graph: GraphClient,
    pub spo: SpoClient,

    pub tx_sender: UnboundedSender<AsyncEvent>,
    pub rx_receiver: UnboundedReceiver<AsyncEvent>,

    pub busy_message: Option<String>,
    pub clone_plan_state: Option<crate::clone_log::ClonePlanningState>,
    pub status_toast: Option<(String, bool)>, // (message, is_error)

    // Auth state
    pub user_upn: String,
    pub user_display_name: String,
    pub root_site_url: String,
    pub device_code_prompt: Option<DeviceCodePrompt>,
    pub login_email_input: String,

    // Site selector state
    pub sites: Vec<SpoSite>,
    pub site_filter: String,
    pub selected_site_idx: usize,
    pub current_site: Option<SpoSite>,
    pub site_exclude_from_offline_client: Option<bool>,
    pub site_members_can_share: Option<bool>,

    // Tab 1: Groups & Users state
    pub groups: Vec<SpoGroup>,
    pub selected_group_idx: usize,
    pub marked_group_ids: HashSet<i64>,
    pub group_members: Vec<SpoUser>,
    pub selected_member_idx: usize,
    pub pane_filter: String,
    pub site_role_definitions: Vec<SpoRoleDefinition>,
    pub selected_role_def_idx: usize,

    // Tab 2: Libraries & Folders state
    pub libraries: Vec<SpoLibrary>,
    pub selected_library_idx: usize,
    pub current_folder_path: String, // "" = library root; "Dir/Sub" = nested folder
    pub folder_ancestors: Vec<FolderAncestorInfo>,
    pub folders: Vec<SpoFolder>,
    pub selected_folder_idx: usize,

    // Tab 3: Site Clone state
    pub clone_source_url: String,
    pub clone_target_base_folder: String,
    pub clone_include_groups: bool,
    pub clone_include_files: bool,
    pub clone_include_unique_perms: bool,
    pub clone_include_homepage: bool,
    pub clone_overwrite: bool,
    pub clone_destructive: bool,
    pub clone_selected_option: usize,

    // Tab 5: Staging & SQLite Transactions state
    pub staging: StagingQueue,
    pub selected_staging_idx: usize,
    pub last_staging_source: String,
    pub transactions: Vec<TransactionRecord>,
    pub selected_tx_idx: usize,
    pub selected_tx_ops: Vec<TransactionOpRecord>,
    pub selected_tx_op_idx: usize,

    // Tab 4: Other (Storage Metrics, Check User Permissions & Recycle Bin)
    pub info_section: InfoSection,
    pub info_storage_metrics: Option<SiteStorageMetrics>,
    pub info_storage_selected_idx: usize,
    pub info_storage_library: Option<String>,
    pub info_storage_path: String,
    pub info_perm_user_query: String,
    pub info_perm_scope_library_idx: Option<usize>,
    pub info_perm_scope_path: String,
    pub info_perm_include_folders: bool,
    pub info_perm_include_inherited: bool,
    pub info_perm_report: Option<UserEffectivePermissionsReport>,
    pub info_recycle_bin: Option<RecycleBinReport>,
    pub info_recycle_bin_selected_idx: usize,
    pub info_recycle_bin_marked: HashSet<String>,
    pub info_recycle_bin_filter: String,
    pub info_recycle_bin_stage_filter: RecycleBinStageFilter,
    pub info_recycle_bin_type_filter: RecycleBinTypeFilter,
    pub info_recycle_bin_sort_by: RecycleBinSortBy,
    pub info_recycle_bin_sort_desc: bool,

    // Live Clone Execution Log state
    pub clone_exec: Option<CloneExecutionState>,
    pub tick_count: usize,

    // Per-panel vertical scroll offsets updated dynamically during rendering
    pub scroll: ScrollOffsets,
}

#[derive(Debug, Default, Clone)]
pub struct ScrollOffsets {
    pub sites: std::cell::Cell<usize>,
    pub groups: std::cell::Cell<usize>,
    pub members: std::cell::Cell<usize>,
    pub libraries: std::cell::Cell<usize>,
    pub folders: std::cell::Cell<usize>,
    pub staging: std::cell::Cell<usize>,
    pub transactions: std::cell::Cell<usize>,
    pub tx_ops: std::cell::Cell<usize>,
    pub modal_users: std::cell::Cell<usize>,
    pub modal_folder_perms: std::cell::Cell<usize>,
    pub modal_folder_add_group: std::cell::Cell<usize>,
    pub modal_group_roles: std::cell::Cell<usize>,
    pub modal_clone_log: std::cell::Cell<usize>,
    pub info_storage: std::cell::Cell<usize>,
    pub info_perms: std::cell::Cell<usize>,
    pub info_recycle_bin: std::cell::Cell<usize>,
}

impl App {
    pub fn new(
        auth: AuthManager,
        db: Database,
        graph: GraphClient,
        spo: SpoClient,
        lang: Lang,
    ) -> Self {
        let (tx_sender, rx_receiver) = mpsc::unbounded_channel();
        let cached_sites = db.load_cached_sites().unwrap_or_default();
        let sess = auth.load_session().ok().flatten();
        let login_email_input = auth.detect_default_login_hint().unwrap_or_default();

        let (initial_screen, upn, disp, root) = if let Some(s) = sess {
            (
                Screen::SiteSelector,
                s.user_upn.unwrap_or_else(|| "usuario@m365".to_string()),
                s.user_display_name
                    .unwrap_or_else(|| lang.tr("Usuario M365", "M365 User").to_string()),
                s.root_site_url.unwrap_or_default(),
            )
        } else {
            (Screen::Auth, String::new(), String::new(), String::new())
        };

        let mut app = Self {
            lang,
            should_quit: false,
            screen: initial_screen,
            tab: WorkspaceTab::GroupsAndUsers,
            focus: PaneFocus::Left,
            modal: Modal::None,
            auth,
            db,
            graph,
            spo,
            tx_sender,
            rx_receiver,
            busy_message: None,
            clone_plan_state: None,
            status_toast: None,
            user_upn: upn,
            user_display_name: disp,
            root_site_url: root,
            device_code_prompt: None,
            login_email_input,
            sites: cached_sites,
            site_filter: String::new(),
            selected_site_idx: 0,
            current_site: None,
            site_exclude_from_offline_client: None,
            site_members_can_share: None,
            groups: Vec::new(),
            selected_group_idx: 0,
            marked_group_ids: HashSet::new(),
            group_members: Vec::new(),
            selected_member_idx: 0,
            pane_filter: String::new(),
            site_role_definitions: Vec::new(),
            selected_role_def_idx: 0,
            libraries: Vec::new(),
            selected_library_idx: 0,
            current_folder_path: String::new(),
            folder_ancestors: Vec::new(),
            folders: Vec::new(),
            selected_folder_idx: 0,
            clone_source_url: String::new(),
            clone_target_base_folder: String::new(),
            clone_include_groups: true,
            clone_include_files: true,
            clone_include_unique_perms: true,
            clone_include_homepage: false,
            clone_overwrite: true,
            clone_destructive: false,
            clone_selected_option: 0,
            staging: StagingQueue::new(),
            selected_staging_idx: 0,
            last_staging_source: "TUI".to_string(),
            transactions: Vec::new(),
            selected_tx_idx: 0,
            selected_tx_ops: Vec::new(),
            selected_tx_op_idx: 0,
            info_section: InfoSection::StorageMetrics,
            info_storage_metrics: None,
            info_storage_selected_idx: 0,
            info_storage_library: None,
            info_storage_path: String::new(),
            info_perm_user_query: String::new(),
            info_perm_scope_library_idx: None,
            info_perm_scope_path: String::new(),
            info_perm_include_folders: false,
            info_perm_include_inherited: false,
            info_perm_report: None,
            info_recycle_bin: None,
            info_recycle_bin_selected_idx: 0,
            info_recycle_bin_marked: HashSet::new(),
            info_recycle_bin_filter: String::new(),
            info_recycle_bin_stage_filter: RecycleBinStageFilter::All,
            info_recycle_bin_type_filter: RecycleBinTypeFilter::All,
            info_recycle_bin_sort_by: RecycleBinSortBy::DeletedDate,
            info_recycle_bin_sort_desc: true,
            clone_exec: None,
            tick_count: 0,
            scroll: ScrollOffsets::default(),
        };

        if app.screen == Screen::SiteSelector {
            app.trigger_discover_sites(None);
        }

        app
    }

    pub fn filtered_recycle_bin_items(&self) -> Vec<&RecycleBinItem> {
        let Some(ref rb) = self.info_recycle_bin else {
            return Vec::new();
        };
        let q = self.info_recycle_bin_filter.trim().to_lowercase();
        let mut items: Vec<&RecycleBinItem> = rb
            .items
            .iter()
            .filter(|item| {
                let stage_ok = match self.info_recycle_bin_stage_filter {
                    RecycleBinStageFilter::All => true,
                    RecycleBinStageFilter::FirstStage => item.item_state == 1,
                    RecycleBinStageFilter::SecondStage => item.item_state == 2,
                };
                if !stage_ok {
                    return false;
                }
                let type_ok = match self.info_recycle_bin_type_filter {
                    RecycleBinTypeFilter::All => true,
                    RecycleBinTypeFilter::Folders => item.is_folder,
                    RecycleBinTypeFilter::Files => !item.is_folder,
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
            })
            .collect();

        items.sort_by(|a, b| {
            let ord = match self.info_recycle_bin_sort_by {
                RecycleBinSortBy::DeletedDate => a
                    .deleted_date
                    .cmp(&b.deleted_date)
                    .then_with(|| a.leaf_name.to_lowercase().cmp(&b.leaf_name.to_lowercase())),
                RecycleBinSortBy::Name => a
                    .leaf_name
                    .to_lowercase()
                    .cmp(&b.leaf_name.to_lowercase())
                    .then_with(|| a.dir_name.to_lowercase().cmp(&b.dir_name.to_lowercase())),
                RecycleBinSortBy::Size => a
                    .size_bytes
                    .cmp(&b.size_bytes)
                    .then_with(|| a.leaf_name.to_lowercase().cmp(&b.leaf_name.to_lowercase())),
                RecycleBinSortBy::Location => a
                    .dir_name
                    .to_lowercase()
                    .cmp(&b.dir_name.to_lowercase())
                    .then_with(|| a.leaf_name.to_lowercase().cmp(&b.leaf_name.to_lowercase())),
            };
            if self.info_recycle_bin_sort_desc {
                ord.reverse()
            } else {
                ord
            }
        });
        items
    }

    pub fn filtered_sites(&self) -> Vec<&SpoSite> {
        let q = self.site_filter.trim().to_lowercase();
        self.sites
            .iter()
            .filter(|s| {
                q.is_empty()
                    || s.title.to_lowercase().contains(&q)
                    || s.url.to_lowercase().contains(&q)
                    || s.role.badge().to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn selected_site(&self) -> Option<SpoSite> {
        let list = self.filtered_sites();
        list.get(self.selected_site_idx).map(|s| (*s).clone())
    }

    pub fn selected_group(&self) -> Option<&SpoGroup> {
        self.groups.get(self.selected_group_idx)
    }

    pub fn open_manage_group_site_roles_modal(&mut self) {
        let Some(grp) = self.selected_group().cloned() else {
            return;
        };
        if grp.id == crate::models::SITE_COLLECTION_ADMINS_GROUP_ID {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "Los Administradores de colección (SCA) ya tienen control total sobre todo el sitio",
                        "Site Collection Administrators (SCA) always have full control over the entire site",
                    )
                    .to_string(),
                false,
            ));
            return;
        }

        let mut roles: Vec<(String, String, bool)> = if !self.site_role_definitions.is_empty() {
            self.site_role_definitions
                .iter()
                .filter(|rd| rd.role_type_kind != 1 && rd.role_type_kind != 7)
                .map(|rd| {
                    let assigned = grp
                        .permission_levels
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(&rd.name));
                    (rd.name.clone(), rd.description.clone(), assigned)
                })
                .collect()
        } else {
            STANDARD_ROLES
                .iter()
                .map(|r| {
                    let assigned = grp
                        .permission_levels
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(r));
                    ((*r).to_string(), String::new(), assigned)
                })
                .collect()
        };

        for perm in &grp.permission_levels {
            if !roles.iter().any(|(name, _, _)| name.eq_ignore_ascii_case(perm)) {
                roles.push((perm.clone(), String::new(), true));
            }
        }

        self.modal = Modal::ManageGroupSiteRoles {
            group_id: grp.id,
            group_title: grp.title,
            roles,
            selected_idx: 0,
        };
    }

    pub fn available_folder_role_names(&self) -> Vec<String> {
        let defs: Vec<String> = self
            .site_role_definitions
            .iter()
            .filter(|rd| rd.role_type_kind != 1 && rd.role_type_kind != 7)
            .map(|rd| rd.name.clone())
            .collect();
        if defs.is_empty() {
            STANDARD_ROLES.iter().map(|r| (*r).to_string()).collect()
        } else {
            defs
        }
    }

    pub fn open_grant_folder_permission_modal(
        &mut self,
        library_title: String,
        relative_folder_path: String,
        target_has_unique_roles: bool,
        target_current_roles: Vec<FolderPermissionEntry>,
        inheritance: FolderInheritanceSummary,
    ) {
        let available_groups: Vec<String> = self
            .groups
            .iter()
            .filter(|g| g.kind != crate::models::GroupKind::SiteCollectionAdmin)
            .map(|g| g.title.clone())
            .collect();
        let available_roles = self.available_folder_role_names();
        let role_idx = available_roles
            .iter()
            .position(|r| matches!(r.trim().to_lowercase().as_str(), "edit" | "editar"))
            .or_else(|| {
                available_roles
                    .iter()
                    .position(|r| matches!(r.trim().to_lowercase().as_str(), "read" | "leer"))
            })
            .unwrap_or(0);

        self.modal = Modal::GrantFolderPermission {
            library_title,
            relative_folder_path,
            target_has_unique_roles,
            target_current_roles,
            inheritance,
            group_name: String::new(),
            available_groups,
            group_picker_idx: None,
            available_roles,
            role_idx,
            copy_parent_roles: true,
            replace_inherited_roles: true,
            clear_subscopes: false,
            create_group_if_missing: true,
            active_field: 0,
        };
    }

    pub fn open_manage_folder_permissions_modal(&mut self) {
        let Some((
            lib_title,
            rel_path,
            target_has_unique_roles,
            target_current_roles,
            inheritance,
        )) = self.target_folder_context()
        else {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "Selecciona primero una carpeta para gestionar sus permisos",
                        "Select a folder first to manage its permissions",
                    )
                    .to_string(),
                true,
            ));
            return;
        };

        let mut entries = Vec::new();
        {
            let source_entries = if target_has_unique_roles {
                &target_current_roles
            } else {
                &inheritance.inherited_roles
            };
            for entry in source_entries {
                for role in &entry.roles {
                    entries.push((
                        entry.principal_title.clone(),
                        entry.principal_type.clone(),
                        role.clone(),
                    ));
                }
            }
        }

        self.scroll.modal_folder_perms.set(0);
        let available_roles = self.available_folder_role_names();
        self.modal = Modal::ManageFolderPermissions {
            library_title: lib_title,
            relative_folder_path: rel_path,
            target_has_unique_roles,
            target_current_roles,
            inheritance,
            entries,
            available_roles,
            selected_idx: 0,
            add_picker: None,
        };
    }

    pub fn folder_access_rows(
        &self,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
        entries: &[(String, String, String)],
    ) -> Vec<FolderAccessRow> {
        let target_site = site_url.trim_end_matches('/');
        let target_path = relative_folder_path.trim_matches('/');
        let is_library_root = target_path.is_empty();
        let mut rows = Vec::new();

        let assign_ops: Vec<(usize, &str, &str, &str)> = self
            .staging
            .ops
            .iter()
            .enumerate()
            .filter_map(|(op_idx, op)| match op {
                StagingOp::AssignFolderRole {
                    site_url: s,
                    library_title: l,
                    relative_folder_path: p,
                    principal_name,
                    principal_type,
                    role_name,
                    ..
                } if !is_library_root
                    && s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && l.eq_ignore_ascii_case(library_title)
                    && p.trim_matches('/').eq_ignore_ascii_case(target_path) =>
                {
                    Some((
                        op_idx,
                        principal_name.as_str(),
                        principal_type.as_str(),
                        role_name.as_str(),
                    ))
                }
                StagingOp::AssignLibraryRole {
                    site_url: s,
                    library_title: l,
                    principal_name,
                    principal_type,
                    role_name,
                    ..
                } if is_library_root
                    && s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && l.eq_ignore_ascii_case(library_title) =>
                {
                    Some((
                        op_idx,
                        principal_name.as_str(),
                        principal_type.as_str(),
                        role_name.as_str(),
                    ))
                }
                _ => None,
            })
            .collect();
        let mut consumed_assign_indices: HashSet<usize> = HashSet::new();

        for (principal, ptype, orig_role) in entries {
            let staged_remove = self.staging.ops.iter().any(|op| {
                if is_library_root {
                    matches!(
                        op,
                        StagingOp::RemoveLibraryRole {
                            site_url: s,
                            library_title: l,
                            principal_name: pr,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && l.eq_ignore_ascii_case(library_title)
                            && pr.eq_ignore_ascii_case(principal)
                            && r.eq_ignore_ascii_case(orig_role)
                    )
                } else {
                    matches!(
                        op,
                        StagingOp::RemoveFolderRole {
                            site_url: s,
                            library_title: l,
                            relative_folder_path: p,
                            principal_name: pr,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && l.eq_ignore_ascii_case(library_title)
                            && p.trim_matches('/').eq_ignore_ascii_case(target_path)
                            && pr.eq_ignore_ascii_case(principal)
                            && r.eq_ignore_ascii_case(orig_role)
                    )
                }
            });

            let staged_assign = if staged_remove {
                assign_ops
                    .iter()
                    .find(|(op_idx, pr, _, _)| {
                        !consumed_assign_indices.contains(op_idx)
                            && pr.eq_ignore_ascii_case(principal)
                    })
                    .map(|(op_idx, _, _, r)| {
                        consumed_assign_indices.insert(*op_idx);
                        (*r).to_string()
                    })
            } else {
                None
            };

            let (status, effective_role) = if let Some(new_role) = staged_assign {
                (FolderAccessStatus::Changed, new_role)
            } else if staged_remove {
                (FolderAccessStatus::Removed, orig_role.clone())
            } else {
                (FolderAccessStatus::Active, orig_role.clone())
            };

            rows.push(FolderAccessRow {
                principal_name: principal.clone(),
                principal_type: ptype.clone(),
                original_role: Some(orig_role.clone()),
                effective_role,
                status,
            });
        }

        for (op_idx, principal, ptype, role_name) in assign_ops {
            if consumed_assign_indices.contains(&op_idx) {
                continue;
            }
            if !entries.iter().any(|(p, _, r)| {
                p.eq_ignore_ascii_case(principal) && r.eq_ignore_ascii_case(role_name)
            }) {
                rows.push(FolderAccessRow {
                    principal_name: principal.to_string(),
                    principal_type: ptype.to_string(),
                    original_role: None,
                    effective_role: role_name.to_string(),
                    status: FolderAccessStatus::Added,
                });
            }
        }

        rows
    }

    pub fn open_text_input(
        &mut self,
        kind: TextInputKind,
        title_es: &str,
        title_en: &str,
        prompt_es: &str,
        prompt_en: &str,
        value: impl Into<String>,
    ) {
        self.modal = Modal::TextInput {
            kind,
            title: self.lang.tr(title_es, title_en).to_string(),
            prompt: self.lang.tr(prompt_es, prompt_en).to_string(),
            value: value.into(),
        };
    }

    #[allow(clippy::too_many_arguments)]
    fn clear_staged_folder_principal_ops(
        &mut self,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
        principal_name: &str,
        clear_assign: bool,
        only_assign_role: Option<&str>,
        clear_remove: bool,
        only_remove_role: Option<&str>,
    ) {
        let target_site = site_url.trim_end_matches('/');
        let target_path = relative_folder_path.trim_matches('/');
        let is_library_root = target_path.is_empty();
        self.staging.ops.retain(|op| {
            let (is_assign, is_remove, s, l, matches_path, pr, r) = match op {
                StagingOp::AssignFolderRole {
                    site_url,
                    library_title,
                    relative_folder_path,
                    principal_name,
                    role_name,
                    ..
                } if !is_library_root => (
                    true,
                    false,
                    site_url,
                    library_title,
                    relative_folder_path
                        .trim_matches('/')
                        .eq_ignore_ascii_case(target_path),
                    principal_name,
                    role_name,
                ),
                StagingOp::RemoveFolderRole {
                    site_url,
                    library_title,
                    relative_folder_path,
                    principal_name,
                    role_name,
                    ..
                } if !is_library_root => (
                    false,
                    true,
                    site_url,
                    library_title,
                    relative_folder_path
                        .trim_matches('/')
                        .eq_ignore_ascii_case(target_path),
                    principal_name,
                    role_name,
                ),
                StagingOp::AssignLibraryRole {
                    site_url,
                    library_title,
                    principal_name,
                    role_name,
                    ..
                } if is_library_root => (
                    true,
                    false,
                    site_url,
                    library_title,
                    true,
                    principal_name,
                    role_name,
                ),
                StagingOp::RemoveLibraryRole {
                    site_url,
                    library_title,
                    principal_name,
                    role_name,
                    ..
                } if is_library_root => (
                    false,
                    true,
                    site_url,
                    library_title,
                    true,
                    principal_name,
                    role_name,
                ),
                _ => return true,
            };
            let kind_matches = (clear_assign
                && is_assign
                && only_assign_role.is_none_or(|role| r.eq_ignore_ascii_case(role)))
                || (clear_remove
                    && is_remove
                    && only_remove_role.is_none_or(|role| r.eq_ignore_ascii_case(role)));
            !(kind_matches
                && s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                && l.eq_ignore_ascii_case(library_title)
                && matches_path
                && pr.eq_ignore_ascii_case(principal_name))
        });
    }

    fn ensure_folder_inheritance_broken(
        &mut self,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
        target_has_unique_roles: bool,
    ) {
        if !target_has_unique_roles {
            if relative_folder_path.trim_matches('/').is_empty() {
                self.staging.push(StagingOp::BreakLibraryInheritance {
                    site_url: site_url.to_string(),
                    library_title: library_title.to_string(),
                    copy_parent_roles: true,
                    clear_subscopes: false,
                });
            } else {
                self.staging.push(StagingOp::BreakFolderInheritance {
                    site_url: site_url.to_string(),
                    library_title: library_title.to_string(),
                    relative_folder_path: relative_folder_path.to_string(),
                    copy_parent_roles: true,
                    clear_subscopes: false,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stage_folder_group_role_change(
        &mut self,
        library_title: &str,
        relative_folder_path: &str,
        target_has_unique_roles: bool,
        principal_name: &str,
        principal_type: &str,
        original_role: Option<&str>,
        previous_effective_role: Option<&str>,
        new_role: &str,
    ) {
        let Some(site_url) = self.current_site.as_ref().map(|s| s.url.clone()) else {
            return;
        };

        let is_library_root = relative_folder_path.trim_matches('/').is_empty();
        if original_role.is_none() {
            let target_site = site_url.trim_end_matches('/');
            let target_path = relative_folder_path.trim_matches('/');
            for op in &mut self.staging.ops {
                match op {
                    StagingOp::AssignFolderRole {
                        site_url: s,
                        library_title: l,
                        relative_folder_path: p,
                        principal_name: pr,
                        role_name,
                        ..
                    } if !is_library_root
                        && s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                        && l.eq_ignore_ascii_case(library_title)
                        && p.trim_matches('/').eq_ignore_ascii_case(target_path)
                        && pr.eq_ignore_ascii_case(principal_name)
                        && previous_effective_role
                            .is_none_or(|prev| role_name.eq_ignore_ascii_case(prev)) =>
                    {
                        *role_name = new_role.to_string();
                        return;
                    }
                    StagingOp::AssignLibraryRole {
                        site_url: s,
                        library_title: l,
                        principal_name: pr,
                        role_name,
                        ..
                    } if is_library_root
                        && s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                        && l.eq_ignore_ascii_case(library_title)
                        && pr.eq_ignore_ascii_case(principal_name)
                        && previous_effective_role
                            .is_none_or(|prev| role_name.eq_ignore_ascii_case(prev)) =>
                    {
                        *role_name = new_role.to_string();
                        return;
                    }
                    _ => {}
                }
            }
            self.ensure_folder_inheritance_broken(
                &site_url,
                library_title,
                relative_folder_path,
                target_has_unique_roles,
            );
            let group_exists = self
                .groups
                .iter()
                .filter(|g| g.kind != crate::models::GroupKind::SiteCollectionAdmin)
                .any(|g| g.title.eq_ignore_ascii_case(principal_name));
            if is_library_root {
                self.staging.push(StagingOp::AssignLibraryRole {
                    site_url,
                    library_title: library_title.to_string(),
                    principal_name: principal_name.to_string(),
                    principal_type: principal_type.to_string(),
                    role_name: new_role.to_string(),
                    create_group_if_missing: !group_exists,
                });
            } else {
                self.staging.push(StagingOp::AssignFolderRole {
                    site_url,
                    library_title: library_title.to_string(),
                    relative_folder_path: relative_folder_path.to_string(),
                    principal_name: principal_name.to_string(),
                    principal_type: principal_type.to_string(),
                    role_name: new_role.to_string(),
                    create_group_if_missing: !group_exists,
                });
            }
            return;
        }

        let orig = original_role.expect("checked Some above");
        let prev_assign = previous_effective_role.filter(|prev| !prev.eq_ignore_ascii_case(orig));
        if let Some(prev) = prev_assign {
            self.clear_staged_folder_principal_ops(
                &site_url,
                library_title,
                relative_folder_path,
                principal_name,
                true,
                Some(prev),
                true,
                Some(orig),
            );
        } else {
            self.clear_staged_folder_principal_ops(
                &site_url,
                library_title,
                relative_folder_path,
                principal_name,
                false,
                None,
                true,
                Some(orig),
            );
        }

        if orig.eq_ignore_ascii_case(new_role) {
            return;
        }

        self.ensure_folder_inheritance_broken(
            &site_url,
            library_title,
            relative_folder_path,
            target_has_unique_roles,
        );
        if is_library_root {
            self.staging.push(StagingOp::RemoveLibraryRole {
                site_url: site_url.clone(),
                library_title: library_title.to_string(),
                principal_name: principal_name.to_string(),
                principal_type: principal_type.to_string(),
                role_name: orig.to_string(),
            });
            self.staging.push(StagingOp::AssignLibraryRole {
                site_url,
                library_title: library_title.to_string(),
                principal_name: principal_name.to_string(),
                principal_type: principal_type.to_string(),
                role_name: new_role.to_string(),
                create_group_if_missing: false,
            });
        } else {
            self.staging.push(StagingOp::RemoveFolderRole {
                site_url: site_url.clone(),
                library_title: library_title.to_string(),
                relative_folder_path: relative_folder_path.to_string(),
                principal_name: principal_name.to_string(),
                principal_type: principal_type.to_string(),
                role_name: orig.to_string(),
            });
            self.staging.push(StagingOp::AssignFolderRole {
                site_url,
                library_title: library_title.to_string(),
                relative_folder_path: relative_folder_path.to_string(),
                principal_name: principal_name.to_string(),
                principal_type: principal_type.to_string(),
                role_name: new_role.to_string(),
                create_group_if_missing: false,
            });
        }
    }

    pub fn stage_folder_group_toggle_remove(
        &mut self,
        library_title: &str,
        relative_folder_path: &str,
        target_has_unique_roles: bool,
        row: &FolderAccessRow,
    ) {
        let Some(site_url) = self.current_site.as_ref().map(|s| s.url.clone()) else {
            return;
        };

        if row.original_role.is_none() {
            self.clear_staged_folder_principal_ops(
                &site_url,
                library_title,
                relative_folder_path,
                &row.principal_name,
                true,
                Some(row.effective_role.as_str()),
                false,
                None,
            );
            return;
        }

        if row.status == FolderAccessStatus::Removed {
            self.clear_staged_folder_principal_ops(
                &site_url,
                library_title,
                relative_folder_path,
                &row.principal_name,
                false,
                None,
                true,
                row.original_role.as_deref(),
            );
            return;
        }

        let clear_assign = row.status == FolderAccessStatus::Changed;
        let assign_role = if clear_assign {
            Some(row.effective_role.as_str())
        } else {
            None
        };
        self.clear_staged_folder_principal_ops(
            &site_url,
            library_title,
            relative_folder_path,
            &row.principal_name,
            clear_assign,
            assign_role,
            true,
            row.original_role.as_deref(),
        );

        self.ensure_folder_inheritance_broken(
            &site_url,
            library_title,
            relative_folder_path,
            target_has_unique_roles,
        );
        if let Some(ref orig_role) = row.original_role {
            if relative_folder_path.trim_matches('/').is_empty() {
                self.staging.push(StagingOp::RemoveLibraryRole {
                    site_url,
                    library_title: library_title.to_string(),
                    principal_name: row.principal_name.clone(),
                    principal_type: row.principal_type.clone(),
                    role_name: orig_role.clone(),
                });
            } else {
                self.staging.push(StagingOp::RemoveFolderRole {
                    site_url,
                    library_title: library_title.to_string(),
                    relative_folder_path: relative_folder_path.to_string(),
                    principal_name: row.principal_name.clone(),
                    principal_type: row.principal_type.clone(),
                    role_name: orig_role.clone(),
                });
            }
        }
    }

    pub fn selected_library(&self) -> Option<&SpoLibrary> {
        self.libraries.get(self.selected_library_idx)
    }

    pub fn is_in_subfolder(&self) -> bool {
        !self.current_folder_path.is_empty()
    }

    pub fn folder_list_row_count(&self) -> usize {
        self.folders.len() + usize::from(self.is_in_subfolder())
    }

    pub fn is_parent_row_selected(&self) -> bool {
        self.is_in_subfolder() && self.selected_folder_idx == 0
    }

    pub fn selected_folder(&self) -> Option<&SpoFolder> {
        if self.is_in_subfolder() {
            if self.selected_folder_idx == 0 {
                None
            } else {
                self.folders.get(self.selected_folder_idx - 1)
            }
        } else {
            self.folders.get(self.selected_folder_idx)
        }
    }

    pub fn current_level_inheritance(&self) -> FolderInheritanceSummary {
        FolderInheritanceSummary::from_ancestors(&self.folder_ancestors, self.lang)
    }

    /// Resolve the target folder context for permission operations (`p`, `d`, `x`):
    /// uses the highlighted child folder if one is selected, or the current folder itself
    /// when `..` is highlighted inside a subfolder.
    pub fn target_folder_context(
        &self,
    ) -> Option<(
        String,
        String,
        bool,
        Vec<FolderPermissionEntry>,
        FolderInheritanceSummary,
    )> {
        let lib_title = self
            .selected_library()
            .map(|l| l.title.clone())
            .unwrap_or_else(|| "Documents".to_string());

        if self.focus == PaneFocus::Left {
            if let Some(lib_root) = self.folder_ancestors.first() {
                let inh = FolderInheritanceSummary {
                    inherited_from_label: self
                        .lang
                        .tr("Sitio raíz (SP.Web)", "Root Site (SP.Web)")
                        .to_string(),
                    inherited_from_path: String::new(),
                    source_has_unique_roles: true,
                    inherited_roles: lib_root.role_assignments.clone(),
                };
                return Some((
                    lib_title,
                    String::new(),
                    lib_root.has_unique_role_assignments,
                    lib_root.role_assignments.clone(),
                    inh,
                ));
            }
            return None;
        }

        if let Some(folder) = self.selected_folder() {
            let inheritance = self.current_level_inheritance();
            return Some((
                lib_title,
                folder.relative_path.clone(),
                folder.has_unique_role_assignments,
                folder.role_assignments.clone(),
                inheritance,
            ));
        }

        if self.is_in_subfolder() {
            if let Some(cur) = self.folder_ancestors.last() {
                let parent_slice =
                    &self.folder_ancestors[..self.folder_ancestors.len().saturating_sub(1)];
                let parent_inh = FolderInheritanceSummary::from_ancestors(parent_slice, self.lang);
                return Some((
                    lib_title,
                    cur.relative_path.clone(),
                    cur.has_unique_role_assignments,
                    cur.role_assignments.clone(),
                    parent_inh,
                ));
            }
        }

        None
    }

    fn resolve_login_target_or_toast(&mut self) -> Option<String> {
        let input = self.login_email_input.trim().to_string();
        let target = if input.is_empty() {
            self.auth.detect_default_login_hint()
        } else {
            Some(input)
        };
        if target.is_none() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "Introduce tu correo corporativo M365 (ej. usuario@dominio.com) antes de iniciar sesión",
                        "Enter your M365 corporate email (e.g. user@domain.com) before signing in",
                    )
                    .to_string(),
                true,
            ));
        }
        target
    }


    pub fn is_in_storage_sublevel(&self) -> bool {
        self.info_storage_library.is_some()
    }

    pub fn info_storage_row_count(&self) -> usize {
        let entries_len = self
            .info_storage_metrics
            .as_ref()
            .map(|m| m.entries.len())
            .unwrap_or(0);
        entries_len + usize::from(self.is_in_storage_sublevel())
    }

    pub fn refresh_transactions_from_db(&mut self) {
        let filter = self.current_site.as_ref().map(|s| s.url.as_str());
        self.transactions = self.db.list_transactions(filter, 50).unwrap_or_default();
        if self.selected_tx_idx >= self.transactions.len() {
            self.selected_tx_idx = 0;
        }
        if let Some(first) = self.transactions.get(self.selected_tx_idx) {
            self.selected_tx_ops = self
                .db
                .get_transaction_operations(first.id)
                .unwrap_or_default();
        } else {
            self.selected_tx_ops.clear();
        }
        self.selected_tx_op_idx = 0;
    }

    pub fn handle_async_event(&mut self, ev: AsyncEvent) {
        match ev {
            AsyncEvent::AuthCompleted {
                user_upn,
                display_name,
                root_url,
            } => {
                self.busy_message = None;
                self.device_code_prompt = None;
                self.user_upn = user_upn;
                self.user_display_name = display_name;
                self.root_site_url = root_url;
                self.screen = Screen::SiteSelector;
                self.status_toast = Some((
                    self.lang
                        .tr(
                            "✓ Sesión iniciada en Microsoft 365",
                            "✓ Signed in to Microsoft 365",
                        )
                        .to_string(),
                    false,
                ));
                self.trigger_discover_sites(None);
            }
            AsyncEvent::DeviceCodeReady(prompt) => {
                self.busy_message = Some(match self.lang {
                    Lang::Es => format!(
                        "Esperando confirmación del código {} en {}",
                        prompt.user_code, prompt.verification_uri
                    ),
                    Lang::En => format!(
                        "Waiting for code {} confirmation at {}",
                        prompt.user_code, prompt.verification_uri
                    ),
                });
                self.device_code_prompt = Some(prompt);
            }
            AsyncEvent::SitesDiscovered(sites) => {
                self.busy_message = None;
                let count = sites.len();
                self.sites = sites;
                self.selected_site_idx = 0;
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ {} sitio(s) SharePoint cargados donde eres Admin o Propietario",
                            count
                        ),
                        Lang::En => format!(
                            "✓ Loaded {} SharePoint site(s) where you are Admin or Owner",
                            count
                        ),
                    },
                    false,
                ));
            }
            AsyncEvent::SingleSiteChecked(site) => {
                self.busy_message = None;
                if let Some(pos) = self
                    .sites
                    .iter()
                    .position(|s| s.url.eq_ignore_ascii_case(&site.url))
                {
                    self.sites[pos] = site.clone();
                } else {
                    self.sites.insert(0, site.clone());
                }
                self.enter_site_workspace(site);
            }
            AsyncEvent::SiteWorkspaceLoaded {
                groups,
                loaded_group_id,
                initial_members,
                libraries,
                loaded_library_title,
                loaded_folder_path,
                initial_ancestors,
                initial_folders,
                transactions,
                site_exclude_from_offline_client,
                site_members_can_share,
                role_definitions,
            } => {
                self.busy_message = None;
                self.site_role_definitions = role_definitions;
                self.groups = groups;
                self.marked_group_ids
                    .retain(|id| self.groups.iter().any(|g| g.id == *id));
                self.selected_group_idx = loaded_group_id
                    .and_then(|id| self.groups.iter().position(|g| g.id == id))
                    .unwrap_or(0);
                self.group_members = initial_members;
                if self.selected_member_idx >= self.group_members.len() {
                    self.selected_member_idx = 0;
                }
                self.libraries = libraries;
                if let Some(ref title) = loaded_library_title {
                    if let Some(idx) = self
                        .libraries
                        .iter()
                        .position(|l| l.title.eq_ignore_ascii_case(title))
                    {
                        self.selected_library_idx = idx;
                    }
                }
                self.current_folder_path = loaded_folder_path;
                self.folder_ancestors = initial_ancestors;
                self.folders = initial_folders;
                if self.selected_folder_idx >= self.folder_list_row_count() {
                    self.selected_folder_idx = 0;
                }
                self.transactions = transactions;
                self.site_exclude_from_offline_client = site_exclude_from_offline_client;
                self.site_members_can_share = site_members_can_share;
                self.info_storage_metrics = None;
                self.info_storage_selected_idx = 0;
                self.info_storage_library = None;
                self.info_storage_path.clear();
                self.info_perm_scope_library_idx = None;
                self.info_perm_scope_path.clear();
                self.info_perm_report = None;
                self.scroll.info_perms.set(0);
                self.info_recycle_bin = None;
                self.info_recycle_bin_selected_idx = 0;
                self.info_recycle_bin_marked.clear();
                self.info_recycle_bin_filter.clear();
                self.info_recycle_bin_stage_filter = RecycleBinStageFilter::All;
                self.info_recycle_bin_type_filter = RecycleBinTypeFilter::All;
                self.info_recycle_bin_sort_by = RecycleBinSortBy::DeletedDate;
                self.info_recycle_bin_sort_desc = true;
                self.scroll.info_recycle_bin.set(0);
                self.selected_role_def_idx = 0;
                if let Some(first_tx) = self.transactions.first() {
                    self.selected_tx_ops = self
                        .db
                        .get_transaction_operations(first_tx.id)
                        .unwrap_or_default();
                } else {
                    self.selected_tx_ops.clear();
                }
            }
            AsyncEvent::RoleDefinitionsLoaded(defs) => {
                self.site_role_definitions = defs;
                if self.selected_role_def_idx >= self.site_role_definitions.len() {
                    self.selected_role_def_idx =
                        self.site_role_definitions.len().saturating_sub(1);
                }
                self.busy_message = None;
            }
            AsyncEvent::GroupMembersLoaded { group_id, members } => {
                self.busy_message = None;
                if self.selected_group().map(|g| g.id) == Some(group_id) {
                    self.group_members = members;
                    self.selected_member_idx = 0;
                }
            }
            AsyncEvent::LibraryFoldersLoaded {
                library_title,
                relative_subpath,
                ancestors,
                folders,
                select_folder_name,
            } => {
                self.busy_message = None;
                if self.selected_library().map(|l| l.title.as_str()) == Some(library_title.as_str())
                    && self.current_folder_path == relative_subpath
                {
                    self.folder_ancestors = ancestors;
                    self.folders = folders;
                    let parent_offset = usize::from(self.is_in_subfolder());
                    self.selected_folder_idx = select_folder_name
                        .as_deref()
                        .and_then(|name| {
                            self.folders
                                .iter()
                                .position(|f| f.name.eq_ignore_ascii_case(name))
                        })
                        .map(|i| i + parent_offset)
                        .unwrap_or(0);
                }
            }
            AsyncEvent::DirectoryUsersFound { query, results } => {
                match &mut self.modal {
                    Modal::AddUserToGroup {
                        query: modal_query,
                        results: modal_res,
                        selected_idx,
                        searching,
                        ..
                    }
                    | Modal::CheckUserPermissionsPicker {
                        query: modal_query,
                        results: modal_res,
                        selected_idx,
                        searching,
                    } if modal_query.trim().eq_ignore_ascii_case(query.trim()) => {
                        *modal_res = results;
                        *selected_idx = 0;
                        *searching = false;
                    }
                    _ => {}
                }
            }
            AsyncEvent::MatrixImported {
                queue_ops,
                source_file,
            } => {
                self.busy_message = None;
                let count = queue_ops.len();
                for op in queue_ops {
                    self.staging.push(op);
                }
                self.last_staging_source = format!("MATRIX_IMPORT:{}", source_file);
                self.tab = WorkspaceTab::StagingAndHistory;
                self.focus = PaneFocus::Left;
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ Matriz '{}' cargada: {} operación(es) añadidas a Staging. Pulsa 'A' para Aplicar.",
                            source_file, count
                        ),
                        Lang::En => format!(
                            "✓ Matrix '{}' loaded: {} operation(s) queued in Staging. Press 'A' to Apply.",
                            source_file, count
                        ),
                    },
                    false,
                ));
            }
            AsyncEvent::MatrixExported { count, path } => {
                self.busy_message = None;
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ Exportadas {} carpetas con permisos únicos en '{}'",
                            count, path
                        ),
                        Lang::En => format!(
                            "✓ Exported {} folder(s) with unique permissions to '{}'",
                            count, path
                        ),
                    },
                    false,
                ));
            }
            AsyncEvent::GroupMembersExported {
                groups_count,
                total_rows,
                unique_users,
                path,
            } => {
                self.busy_message = None;
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ Exportados {} usuario(s) único(s) ({} fila(s), {} grupo(s)) en '{}'",
                            unique_users, total_rows, groups_count, path
                        ),
                        Lang::En => format!(
                            "✓ Exported {} unique user(s) ({} row(s), {} group(s)) to '{}'",
                            unique_users, total_rows, groups_count, path
                        ),
                    },
                    false,
                ));
            }
            AsyncEvent::ClonePlanProgress(ev) => {
                if let Some(ref mut state) = self.clone_plan_state {
                    state.apply_event(ev, self.lang);
                }
            }
            AsyncEvent::ClonePlanned {
                queue_ops,
                source_url,
            } => {
                self.busy_message = None;
                self.clone_plan_state = None;
                if matches!(self.modal, Modal::ClonePlanningProgress) {
                    self.modal = Modal::None;
                }
                let count = queue_ops.len();
                for op in queue_ops {
                    self.staging.push(op);
                }
                self.last_staging_source = format!("SITE_CLONE:{}", source_url);
                self.tab = WorkspaceTab::StagingAndHistory;
                self.focus = PaneFocus::Left;
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ Plan de clonado listo ({} operaciones en Staging). Revisa y pulsa 'A' para Aplicar.",
                            count
                        ),
                        Lang::En => format!(
                            "✓ Clone plan ready ({} operation(s) in Staging). Review and press 'A' to Apply.",
                            count
                        ),
                    },
                    false,
                ));
            }
            AsyncEvent::ClonePlanExported {
                path,
                total_ops,
                destructive_ops,
            } => {
                self.busy_message = None;
                self.clone_plan_state = None;
                if matches!(self.modal, Modal::ClonePlanningProgress) {
                    self.modal = Modal::None;
                }
                let msg = match self.lang {
                    Lang::Es => {
                        if destructive_ops > 0 {
                            format!(
                                "✓ Plan exportado en '{}' ({} ops, ⚠ {} destructiva(s))",
                                path, total_ops, destructive_ops
                            )
                        } else {
                            format!(
                                "✓ Plan de clonado exportado en '{}' ({} operaciones)",
                                path, total_ops
                            )
                        }
                    }
                    Lang::En => {
                        if destructive_ops > 0 {
                            format!(
                                "✓ Plan exported to '{}' ({} ops, ⚠ {} destructive)",
                                path, total_ops, destructive_ops
                            )
                        } else {
                            format!(
                                "✓ Clone plan exported to '{}' ({} operation(s))",
                                path, total_ops
                            )
                        }
                    }
                };
                self.status_toast = Some((msg, false));
            }
            AsyncEvent::StagingApplied { report } => {
                self.busy_message = None;
                self.staging.clear();
                self.last_staging_source = "TUI".to_string();
                let is_err = report.status == "FAILED";
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ Transacción #{:?} [{}]: {}",
                            report.transaction_id.unwrap_or(0),
                            report.status,
                            report.summary
                        ),
                        Lang::En => format!(
                            "✓ Transaction #{:?} [{}]: {}",
                            report.transaction_id.unwrap_or(0),
                            report.status,
                            report.summary
                        ),
                    },
                    is_err,
                ));
                if let Some(site_url) = self.current_site.as_ref().map(|s| s.url.clone()) {
                    self.trigger_reload_workspace(&site_url);
                }
            }
            AsyncEvent::CloneExecProgress(ev) => {
                if let Some(ref mut exec) = self.clone_exec {
                    exec.apply_progress_event(ev, self.lang);
                }
            }
            AsyncEvent::CloneExecFinished { report } => {
                self.busy_message = None;
                self.staging.clear();
                self.last_staging_source = "TUI".to_string();
                if let Some(ref mut exec) = self.clone_exec {
                    exec.mark_finished(&report, self.lang);
                }
                self.refresh_transactions_from_db();
                let is_err = report.status == "FAILED";
                let dur_suffix = report
                    .total_duration_ms
                    .map(|ms| format!(" ({})", crate::clone_log::format_duration_human(ms)))
                    .unwrap_or_default();
                self.status_toast = Some((
                    match self.lang {
                        Lang::Es => format!(
                            "✓ Clonado finalizado{} — Tx #{} [{}]: {}",
                            dur_suffix,
                            report.transaction_id.unwrap_or(0),
                            report.status,
                            report.summary
                        ),
                        Lang::En => format!(
                            "✓ Clone finished{} — Tx #{} [{}]: {}",
                            dur_suffix,
                            report.transaction_id.unwrap_or(0),
                            report.status,
                            report.summary
                        ),
                    },
                    is_err,
                ));
            }
            AsyncEvent::CloneExecFailed(err) => {
                self.busy_message = None;
                if let Some(ref mut exec) = self.clone_exec {
                    exec.mark_fatal_error(&err, self.lang);
                }
                self.status_toast = Some((format!("✗ {}", err), true));
            }
            AsyncEvent::TransactionReverted { tx: _, message } => {
                self.busy_message = None;
                self.status_toast = Some((format!("✓ {}", message), false));
                self.refresh_transactions_from_db();
                if let Some(site_url) = self.current_site.as_ref().map(|s| s.url.clone()) {
                    self.trigger_reload_workspace(&site_url);
                }
            }
            AsyncEvent::TransactionsLoaded {
                transactions,
                selected_ops,
            } => {
                self.busy_message = None;
                self.transactions = transactions;
                self.selected_tx_ops = selected_ops;
            }
            AsyncEvent::TransactionOpsLoaded { tx_id, ops } => {
                if self.transactions.get(self.selected_tx_idx).map(|t| t.id) == Some(tx_id) {
                    self.selected_tx_ops = ops;
                    self.selected_tx_op_idx = 0;
                }
            }
            AsyncEvent::StorageMetricsLoaded {
                metrics,
                select_entry_name,
            } => {
                self.busy_message = None;
                self.info_storage_library = metrics.library_title.clone();
                self.info_storage_path = metrics.relative_path.clone();
                let parent_offset = usize::from(metrics.library_title.is_some());
                self.info_storage_selected_idx = select_entry_name
                    .as_deref()
                    .and_then(|name| {
                        metrics
                            .entries
                            .iter()
                            .position(|e| e.name.eq_ignore_ascii_case(name))
                    })
                    .map(|i| i + parent_offset)
                    .unwrap_or(0);
                if self.info_storage_selected_idx == 0 {
                    self.scroll.info_storage.set(0);
                }
                self.info_storage_metrics = Some(metrics);
            }
            AsyncEvent::UserPermissionsChecked(report) => {
                self.busy_message = None;
                self.scroll.info_perms.set(0);
                self.info_perm_report = Some(report);
            }
            AsyncEvent::AccessEmailSent {
                to,
                method_used,
                fallback_note,
            } => {
                self.busy_message = None;
                let msg = match self.lang {
                    Lang::Es => match fallback_note {
                        Some(note) => format!("✓ Correo enviado a {} ({}) — {}", to, method_used, note),
                        None => format!("✓ Correo enviado a {} vía {}", to, method_used),
                    },
                    Lang::En => match fallback_note {
                        Some(note) => format!("✓ Email sent to {} ({}) — {}", to, method_used, note),
                        None => format!("✓ Email sent to {} via {}", to, method_used),
                    },
                };
                self.status_toast = Some((msg, false));
            }
            AsyncEvent::RecycleBinLoaded(report) => {
                self.busy_message = None;
                let present_ids: HashSet<String> =
                    report.items.iter().map(|i| i.id.clone()).collect();
                self.info_recycle_bin_marked
                    .retain(|id| present_ids.contains(id));
                self.info_recycle_bin = Some(report);
                let len = self.filtered_recycle_bin_items().len();
                if len == 0 {
                    self.info_recycle_bin_selected_idx = 0;
                } else if self.info_recycle_bin_selected_idx >= len {
                    self.info_recycle_bin_selected_idx = len - 1;
                }
            }
            AsyncEvent::RecycleBinItemsRestored {
                restored_count,
                failed,
            } => {
                self.busy_message = None;
                self.info_recycle_bin_marked.clear();
                self.info_storage_metrics = None;
                if failed.is_empty() {
                    let msg = match self.lang {
                        Lang::Es => format!(
                            "✓ Restaurado(s) {} elemento(s) de la papelera de reciclaje.",
                            restored_count
                        ),
                        Lang::En => format!(
                            "✓ Restored {} item(s) from the Recycle Bin.",
                            restored_count
                        ),
                    };
                    self.status_toast = Some((msg, false));
                } else {
                    let first_err = failed
                        .first()
                        .map(|(n, e)| format!("{}: {}", n, e))
                        .unwrap_or_default();
                    let msg = match self.lang {
                        Lang::Es => format!(
                            "⚠ Restaurados: {}, con error: {} ({})",
                            restored_count,
                            failed.len(),
                            first_err
                        ),
                        Lang::En => format!(
                            "⚠ Restored: {}, failed: {} ({})",
                            restored_count,
                            failed.len(),
                            first_err
                        ),
                    };
                    self.status_toast = Some((msg, true));
                }
                self.trigger_load_recycle_bin();
            }
            AsyncEvent::MembersUniqueLibrariesChecked {
                site_url,
                unrestricted_libs,
            } => {
                if !unrestricted_libs.is_empty()
                    && self
                        .current_site
                        .as_ref()
                        .map(|s| s.url.eq_ignore_ascii_case(&site_url))
                        .unwrap_or(false)
                {
                    let lib_count = unrestricted_libs.len();
                    for lib in unrestricted_libs {
                        if lib.principal_name.trim().is_empty() {
                            continue;
                        }
                        if !lib.member_roles.iter().any(|r| {
                            crate::api::spo_folders::role_names_equivalent(r, "Contribute")
                        }) {
                            self.staging.push(StagingOp::AssignLibraryRole {
                                site_url: site_url.clone(),
                                library_title: lib.library_title.clone(),
                                principal_name: lib.principal_name.clone(),
                                principal_type: "SharePointGroup".to_string(),
                                role_name: "Contribute".to_string(),
                                create_group_if_missing: false,
                            });
                        }
                        for r in lib.manage_lists_roles {
                            self.staging.push(StagingOp::RemoveLibraryRole {
                                site_url: site_url.clone(),
                                library_title: lib.library_title.clone(),
                                principal_name: lib.principal_name.clone(),
                                principal_type: "SharePointGroup".to_string(),
                                role_name: r,
                            });
                        }
                    }
                    self.status_toast = Some((
                        match self.lang {
                            Lang::Es => format!(
                                "Encolado bloqueo en sitio + {} biblioteca(s)/grupo(s) con herencia rota. Pulsa 'A' para Aplicar.",
                                lib_count
                            ),
                            Lang::En => format!(
                                "Queued site restriction + {} unique-permission library/group entry(ies). Press 'A' to Apply.",
                                lib_count
                            ),
                        },
                        false,
                    ));
                }
            }
            AsyncEvent::Error(err) => {
                self.busy_message = None;
                self.clone_plan_state = None;
                if matches!(self.modal, Modal::ClonePlanningProgress) {
                    self.modal = Modal::None;
                }
                self.status_toast = Some((format!("✗ {}", err), true));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GroupKind;

    fn make_test_app() -> App {
        let tmp_cfg = std::env::temp_dir().join(format!(
            "spoiberia-app-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp_cfg);
        std::env::set_var("SPOIBERIA_CONFIG_DIR", &tmp_cfg);

        let auth = AuthManager::new().unwrap();
        let db = Database::open_in_memory().unwrap();
        let graph = GraphClient::new(auth.clone()).unwrap();
        let spo = SpoClient::new(auth.clone()).unwrap();
        let app = App::new(auth, db, graph, spo, Lang::Es);
        let _ = std::fs::remove_dir_all(&tmp_cfg);
        app
    }

    fn sample_group(id: i64, title: &str) -> SpoGroup {
        SpoGroup {
            id,
            title: title.to_string(),
            description: String::new(),
            owner_title: "Owner".to_string(),
            kind: GroupKind::Custom,
            permission_levels: vec!["Read".to_string()],
        }
    }

    fn sample_user(id: i64, title: &str) -> SpoUser {
        SpoUser {
            id,
            title: title.to_string(),
            email: format!("{}@contoso.com", title.to_lowercase()),
            login_name: format!("i:0#.f|membership|{}@contoso.com", title.to_lowercase()),
            upn: Some(format!("{}@contoso.com", title.to_lowercase())),
            is_site_admin: false,
            principal_type: 1,
        }
    }

    #[test]
    fn test_resolve_target_group_id_preserves_preferred_and_falls_back() {
        let groups = vec![
            sample_group(10, "Owners"),
            sample_group(20, "Members"),
            sample_group(30, "Custom"),
        ];

        assert_eq!(actions::resolve_target_group_id(&groups, Some(30)), Some(30));
        assert_eq!(actions::resolve_target_group_id(&groups, Some(999)), Some(10));
        assert_eq!(actions::resolve_target_group_id(&groups, None), Some(10));
        assert_eq!(actions::resolve_target_group_id(&[], Some(30)), None);
    }

    #[test]
    fn test_site_workspace_loaded_preserves_selected_group_and_clamps_indices() {
        let mut app = make_test_app();
        app.selected_group_idx = 2;
        app.selected_member_idx = 5;

        let groups = vec![
            sample_group(10, "Owners"),
            sample_group(20, "Members"),
            sample_group(30, "Custom"),
        ];
        let members = vec![sample_user(101, "Alice"), sample_user(102, "Bob")];

        app.handle_async_event(AsyncEvent::SiteWorkspaceLoaded {
            groups: groups.clone(),
            loaded_group_id: Some(30),
            initial_members: members.clone(),
            libraries: Vec::new(),
            loaded_library_title: None,
            loaded_folder_path: String::new(),
            initial_ancestors: Vec::new(),
            initial_folders: Vec::new(),
            transactions: Vec::new(),
            site_exclude_from_offline_client: None,
            site_members_can_share: None,
            role_definitions: Vec::new(),
        });

        assert_eq!(app.selected_group_idx, 2);
        assert_eq!(app.selected_group().map(|g| g.id), Some(30));
        assert_eq!(app.group_members.len(), 2);
        assert_eq!(app.group_members[1].title, "Bob");
        assert_eq!(app.selected_member_idx, 0);

        // When loaded_group_id is missing or not found, selected_group_idx resets to 0
        app.selected_member_idx = 1;
        app.handle_async_event(AsyncEvent::SiteWorkspaceLoaded {
            groups,
            loaded_group_id: Some(999),
            initial_members: members,
            libraries: Vec::new(),
            loaded_library_title: None,
            loaded_folder_path: String::new(),
            initial_ancestors: Vec::new(),
            initial_folders: Vec::new(),
            transactions: Vec::new(),
            site_exclude_from_offline_client: None,
            site_members_can_share: None,
            role_definitions: Vec::new(),
        });

        assert_eq!(app.selected_group_idx, 0);
        assert_eq!(app.selected_member_idx, 1);
    }

    #[test]
    fn test_tab_groups_space_mark_and_export_modals() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::GroupsAndUsers;
        app.focus = PaneFocus::Left;
        app.current_site = Some(SpoSite {
            title: "TestSite".to_string(),
            url: "https://contoso.sharepoint.com/sites/TestSite".to_string(),
            description: None,
            role: crate::models::SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.groups = vec![sample_group(10, "Owners"), sample_group(20, "Members")];
        app.selected_group_idx = 0;

        // Space toggles mark on selected group
        crate::tui_input::handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
        );
        assert!(app.marked_group_ids.contains(&10));

        // Pressing Space again unmarks it
        crate::tui_input::handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
        );
        assert!(!app.marked_group_ids.contains(&10));

        // 'e' opens ExportGroupMembersFilePath { all_groups: false }
        crate::tui_input::handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE),
        );
        assert!(matches!(
            app.modal,
            Modal::TextInput {
                kind: TextInputKind::ExportGroupMembersFilePath { all_groups: false },
                ..
            }
        ));

        app.modal = Modal::None;
        // 'E' opens ExportGroupMembersFilePath { all_groups: true }
        crate::tui_input::handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('E'), KeyModifiers::SHIFT),
        );
        assert!(matches!(
            app.modal,
            Modal::TextInput {
                kind: TextInputKind::ExportGroupMembersFilePath { all_groups: true },
                ..
            }
        ));
    }
}
