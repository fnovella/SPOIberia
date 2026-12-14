use super::*;

#[derive(Default)]
pub(crate) struct TxLookupCache {
    pub(super) libraries: HashMap<(String, String), SpoLibrary>,
    pub(super) role_defs: HashMap<(String, String), SpoRoleDefinition>,
    pub(super) groups: HashMap<(String, String), SpoGroup>,
    pub(super) ensured_users: HashMap<(String, String), i64>,
    pub(super) confirmed_folders: HashMap<(String, String, String), String>,
}

impl TxLookupCache {
    pub(super) fn site_key(site_url: &str) -> String {
        site_url.trim().trim_end_matches('/').to_ascii_lowercase()
    }

    pub(super) fn insert_library(&mut self, site_url: &str, library_title: &str, lib: &SpoLibrary) {
        let sk = Self::site_key(site_url);
        self.libraries
            .insert((sk.clone(), library_title.trim().to_ascii_lowercase()), lib.clone());
        self.libraries
            .insert((sk, lib.title.trim().to_ascii_lowercase()), lib.clone());
    }

    pub(super) fn invalidate_library(&mut self, site_url: &str, library_title: &str) {
        let sk = Self::site_key(site_url);
        let lk = library_title.trim().to_ascii_lowercase();
        self.libraries.remove(&(sk.clone(), lk.clone()));
        self.confirmed_folders
            .retain(|(s, l, _), _| !(s == &sk && l == &lk));
    }

    pub(super) fn invalidate_role_defs_for_site(&mut self, site_url: &str) {
        let sk = Self::site_key(site_url);
        self.role_defs.retain(|(s, _), _| s != &sk);
    }

    pub(super) fn insert_group(&mut self, site_url: &str, grp: &SpoGroup) {
        let sk = Self::site_key(site_url);
        self.groups
            .insert((sk, grp.title.trim().to_ascii_lowercase()), grp.clone());
    }

    pub(super) fn invalidate_group(&mut self, site_url: &str, group_title: &str) {
        let sk = Self::site_key(site_url);
        self.groups
            .remove(&(sk, group_title.trim().to_ascii_lowercase()));
    }

    pub(super) fn invalidate_folder_tree(&mut self, site_url: &str, folder_server_relative_url: &str) {
        let sk = Self::site_key(site_url);
        let target = folder_server_relative_url
            .trim()
            .trim_end_matches('/')
            .to_ascii_lowercase();
        let target_prefix = format!("{}/", target);
        self.confirmed_folders.retain(|(s, _, _), srv_url| {
            if s != &sk {
                return true;
            }
            let cached = srv_url.trim().trim_end_matches('/').to_ascii_lowercase();
            cached != target && !cached.starts_with(&target_prefix)
        });
    }
}

pub(crate) struct QueuePermissionRequirements {
    pub requires_site_admin: bool,
    pub requires_manage_permissions: bool,
}

/// Inspect a `StagingQueue` to determine whether pre-flight site-level permissions
/// (`IsSiteAdmin` and/or `ManagePermissions`) are required before executing any step.
pub(crate) fn queue_permission_requirements(queue: &StagingQueue) -> QueuePermissionRequirements {
    let mut requires_site_admin = false;
    let mut requires_manage_permissions = false;
    for op in &queue.ops {
        match op {
            StagingOp::SetSiteAdmin { .. } => {
                requires_site_admin = true;
                requires_manage_permissions = true;
                break;
            }
            StagingOp::DeleteGroup { .. }
            | StagingOp::DeleteLibrary { .. }
            | StagingOp::DeleteFolder { .. }
            | StagingOp::DeleteFile { .. }
            | StagingOp::CreateGroup { .. }
            | StagingOp::CreateRoleDefinition { .. }
            | StagingOp::UpdateRoleDefinition { .. }
            | StagingOp::DeleteRoleDefinition { .. }
            | StagingOp::AssignSiteRole { .. }
            | StagingOp::RemoveSiteRole { .. }
            | StagingOp::ResetLibraryInheritance { .. }
            | StagingOp::BreakLibraryInheritance { .. }
            | StagingOp::AssignLibraryRole { .. }
            | StagingOp::RemoveLibraryRole { .. }
            | StagingOp::BreakFolderInheritance { .. }
            | StagingOp::ResetFolderInheritance { .. }
            | StagingOp::AssignFolderRole { .. }
            | StagingOp::RemoveFolderRole { .. }
            | StagingOp::CreateLibrary { .. }
            | StagingOp::SetSiteOfflineSync { .. }
            | StagingOp::SetLibraryOfflineSync { .. }
            | StagingOp::SetLibraryOneDriveShortcuts { .. }
            | StagingOp::SetSiteMembersCanShare { .. }
            | StagingOp::CopyHomePage { .. } => {
                requires_manage_permissions = true;
            }
            StagingOp::AddUserToGroup { .. }
            | StagingOp::RemoveUserFromGroup { .. }
            | StagingOp::CreateFolder { .. }
            | StagingOp::ServerSideCopy { .. } => {}
        }
    }
    QueuePermissionRequirements {
        requires_site_admin,
        requires_manage_permissions,
    }
}

/// Validate that the operator holds the minimum required site-level permissions
/// before creating a SQLite transaction or mutating SharePoint.
pub(crate) fn evaluate_preflight_access(
    reqs: QueuePermissionRequirements,
    site_access: Option<&SpoSite>,
    site_url: &str,
    actor_upn: &str,
    lang: Lang,
) -> Result<()> {
    if !reqs.requires_site_admin && !reqs.requires_manage_permissions {
        return Ok(());
    }
    match site_access {
        None => Err(anyhow!(
            "{}",
            match lang {
                Lang::Es => format!(
                    "Pre-flight abortado sin modificar el sitio: '{}' no tiene permisos de Site Collection Administrator (SCA) ni Control Total (ManagePermissions) en '{}'.",
                    actor_upn, site_url
                ),
                Lang::En => format!(
                    "Pre-flight aborted without modifying the site: '{}' has neither Site Collection Administrator (SCA) nor Full Control (ManagePermissions) access on '{}'.",
                    actor_upn, site_url
                ),
            }
        )),
        Some(site) if reqs.requires_site_admin && !site.is_site_admin => Err(anyhow!(
            "{}",
            match lang {
                Lang::Es => format!(
                    "Pre-flight abortado sin modificar el sitio: el plan incluye cambios de Site Collection Administrator ([SCA]), pero '{}' solo tiene rol {} (IsSiteAdmin=false) en '{}'. Añádelo primero como SCA en ese sitio.",
                    actor_upn,
                    site.role.badge(),
                    site_url
                ),
                Lang::En => format!(
                    "Pre-flight aborted without modifying the site: the plan includes Site Collection Administrator ([SCA]) changes, but '{}' only has role {} (IsSiteAdmin=false) on '{}'. Add them as a Site Collection Administrator on that site first.",
                    actor_upn,
                    site.role.badge(),
                    site_url
                ),
            }
        )),
        Some(_) => Ok(()),
    }
}
