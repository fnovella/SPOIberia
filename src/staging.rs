use crate::api::spo::SpoClient;
use crate::api::spo_copy::compute_copy_dest_path;
use crate::clone_log::{ExecutionProgressEvent, VerificationResult, VerificationStatus};
use crate::db::Database;
use crate::i18n::Lang;
use crate::models::{
    FolderPermissionEntry, ReversePayload, SpoGroup, SpoLibrary, SpoRoleDefinition, SpoSite,
    SpoUser, StagingOp, TransactionOpRecord, TransactionRecord, SITE_COLLECTION_ADMINS_GROUP_ID,
};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Queue of pending changes in memory before the user clicks "Aplicar" (Apply) or executes via CLI.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct StagingQueue {
    pub ops: Vec<StagingOp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub status: String,
    pub dry_run: bool,
    pub transaction_id: Option<i64>,
    pub site_url: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_duration_ms: Option<u64>,
    pub operations: Vec<ExecutedOpSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutedOpSummary {
    pub op_id: Option<i64>,
    pub seq_order: i32,
    pub op_type: String,
    pub target: String,
    pub status: String,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_detail: Option<String>,
}

impl StagingQueue {
    pub fn new() -> Self {
        Self { ops: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn clear(&mut self) {
        self.ops.clear();
    }

    pub fn destructive_ops_count(&self) -> usize {
        self.ops.iter().filter(|op| op.is_destructive()).count()
    }

    pub fn has_destructive_ops(&self) -> bool {
        self.destructive_ops_count() > 0
    }

    pub fn remove_at(&mut self, index: usize) -> Option<StagingOp> {
        if index < self.ops.len() {
            Some(self.ops.remove(index))
        } else {
            None
        }
    }

    /// Push a new operation onto the staging queue, automatically neutralizing opposite operations
    /// (e.g. adding and then removing the same user in the same group before pressing Apply)
    /// and avoiding exact duplicates.
    pub fn push(&mut self, op: StagingOp) {
        match &op {
            StagingOp::AddUserToGroup {
                site_url,
                group_id,
                group_title,
                user_identifier,
                ..
            } => {
                // If there's a pending Remove for the same user & group, cancel it out
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::RemoveUserFromGroup {
                            site_url: s,
                            group_id: g,
                            group_title: existing_title,
                            user_identifier: u,
                            ..
                        } if s.eq_ignore_ascii_case(site_url)
                            && if *group_id > 0 && *g > 0 {
                                *g == *group_id
                            } else {
                                existing_title.eq_ignore_ascii_case(group_title)
                            }
                            && u.eq_ignore_ascii_case(user_identifier)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::RemoveUserFromGroup {
                site_url,
                group_id,
                group_title,
                user_identifier,
                ..
            } => {
                // If there's a pending Add for the same user & group, cancel it out
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::AddUserToGroup {
                            site_url: s,
                            group_id: g,
                            group_title: existing_title,
                            user_identifier: u,
                            ..
                        } if s.eq_ignore_ascii_case(site_url)
                            && if *group_id > 0 && *g > 0 {
                                *g == *group_id
                            } else {
                                existing_title.eq_ignore_ascii_case(group_title)
                            }
                            && u.eq_ignore_ascii_case(user_identifier)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::SetSiteOfflineSync {
                site_url,
                exclude_from_offline_client,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::SetSiteOfflineSync { site_url: s, .. }
                            if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    )
                }) {
                    if let StagingOp::SetSiteOfflineSync {
                        exclude_from_offline_client: prev_ex,
                        ..
                    } = &self.ops[pos]
                    {
                        if *prev_ex != *exclude_from_offline_client {
                            self.ops.remove(pos);
                        }
                        return;
                    }
                }
            }
            StagingOp::SetSiteMembersCanShare {
                site_url,
                members_can_share,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::SetSiteMembersCanShare { site_url: s, .. }
                            if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    )
                }) {
                    if let StagingOp::SetSiteMembersCanShare {
                        members_can_share: prev_share,
                        ..
                    } = &self.ops[pos]
                    {
                        if *prev_share != *members_can_share {
                            self.ops.remove(pos);
                        }
                        return;
                    }
                }
            }
            StagingOp::SetLibraryOfflineSync {
                site_url,
                library_id,
                library_title,
                exclude_from_offline_client,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                let has_lib_id = !library_id.trim().is_empty();
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::SetLibraryOfflineSync {
                            site_url: s,
                            library_id: id,
                            library_title: title,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && if has_lib_id && !id.trim().is_empty() {
                                id.eq_ignore_ascii_case(library_id)
                            } else {
                                title.eq_ignore_ascii_case(library_title)
                            }
                    )
                }) {
                    if let StagingOp::SetLibraryOfflineSync {
                        exclude_from_offline_client: prev_ex,
                        ..
                    } = &self.ops[pos]
                    {
                        if *prev_ex != *exclude_from_offline_client {
                            self.ops.remove(pos);
                        }
                        return;
                    }
                }
            }
            StagingOp::SetLibraryOneDriveShortcuts {
                site_url,
                library_id,
                library_title,
                hide_shortcut_button,
            } => {
                let target_site = site_url.trim_end_matches('/');
                let has_lib_id = !library_id.trim().is_empty();
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::SetLibraryOneDriveShortcuts {
                            site_url: s,
                            library_id: id,
                            library_title: title,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && if has_lib_id && !id.trim().is_empty() {
                                id.eq_ignore_ascii_case(library_id)
                            } else {
                                title.eq_ignore_ascii_case(library_title)
                            }
                    )
                }) {
                    if let StagingOp::SetLibraryOneDriveShortcuts {
                        hide_shortcut_button: prev_hide,
                        ..
                    } = &self.ops[pos]
                    {
                        if *prev_hide != *hide_shortcut_button {
                            self.ops.remove(pos);
                        }
                        return;
                    }
                }
            }
            StagingOp::AssignFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::RemoveFolderRole {
                            site_url: s,
                            library_title: l,
                            relative_folder_path: p,
                            principal_name: pr,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && l.eq_ignore_ascii_case(library_title)
                            && p.trim_matches('/').eq_ignore_ascii_case(relative_folder_path.trim_matches('/'))
                            && pr.eq_ignore_ascii_case(principal_name)
                            && r.eq_ignore_ascii_case(role_name)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::RemoveFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::AssignFolderRole {
                            site_url: s,
                            library_title: l,
                            relative_folder_path: p,
                            principal_name: pr,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && l.eq_ignore_ascii_case(library_title)
                            && p.trim_matches('/').eq_ignore_ascii_case(relative_folder_path.trim_matches('/'))
                            && pr.eq_ignore_ascii_case(principal_name)
                            && r.eq_ignore_ascii_case(role_name)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::AssignSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::RemoveSiteRole {
                            site_url: s,
                            group_title: g,
                            role_name: r,
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && g.eq_ignore_ascii_case(group_title)
                            && r.eq_ignore_ascii_case(role_name)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::RemoveSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::AssignSiteRole {
                            site_url: s,
                            group_title: g,
                            role_name: r,
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && g.eq_ignore_ascii_case(group_title)
                            && r.eq_ignore_ascii_case(role_name)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::SetSiteAdmin {
                site_url,
                user_identifier,
                is_site_admin,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::SetSiteAdmin {
                            site_url: s,
                            user_identifier: u,
                            is_site_admin: flag,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && u.eq_ignore_ascii_case(user_identifier)
                            && *flag != *is_site_admin
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
                if self.ops.iter().any(|existing| {
                    matches!(
                        existing,
                        StagingOp::SetSiteAdmin {
                            site_url: s,
                            user_identifier: u,
                            is_site_admin: flag,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && u.eq_ignore_ascii_case(user_identifier)
                            && *flag == *is_site_admin
                    )
                }) {
                    return;
                }
            }
            _ => {}
        }

        if !self.ops.contains(&op) {
            self.ops.push(op);
        }
    }

    /// Return the staged `ExcludeFromOfflineClient` target for the site, if a site-level sync change is pending.
    pub fn site_sync_staging_state(&self, site_url: &str) -> Option<bool> {
        let target_site = site_url.trim_end_matches('/');
        for op in &self.ops {
            if let StagingOp::SetSiteOfflineSync {
                site_url: s,
                exclude_from_offline_client,
                ..
            } = op
            {
                if s.trim_end_matches('/').eq_ignore_ascii_case(target_site) {
                    return Some(*exclude_from_offline_client);
                }
            }
        }
        None
    }

    /// Return the staged `MembersCanShare` target for the site, if a site-level sharing change is pending.
    pub fn site_sharing_staging_state(&self, site_url: &str) -> Option<bool> {
        let target_site = site_url.trim_end_matches('/');
        for op in &self.ops {
            if let StagingOp::SetSiteMembersCanShare {
                site_url: s,
                members_can_share,
                ..
            } = op
            {
                if s.trim_end_matches('/').eq_ignore_ascii_case(target_site) {
                    return Some(*members_can_share);
                }
            }
        }
        None
    }

    /// Return the staged `ExcludeFromOfflineClient` target for a library, if a library-level sync change is pending.
    pub fn library_sync_staging_state(&self, site_url: &str, library_id: &str) -> Option<bool> {
        let target_site = site_url.trim_end_matches('/');
        for op in &self.ops {
            if let StagingOp::SetLibraryOfflineSync {
                site_url: s,
                library_id: id,
                exclude_from_offline_client,
                ..
            } = op
            {
                if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && id.eq_ignore_ascii_case(library_id)
                {
                    return Some(*exclude_from_offline_client);
                }
            }
        }
        None
    }

    /// Return the staged `hide_shortcut_button` target for a library, if a OneDrive shortcut change is pending.
    pub fn library_shortcut_staging_state(&self, site_url: &str, library_id: &str) -> Option<bool> {
        let target_site = site_url.trim_end_matches('/');
        for op in &self.ops {
            if let StagingOp::SetLibraryOneDriveShortcuts {
                site_url: s,
                library_id: id,
                hide_shortcut_button,
                ..
            } = op
            {
                if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && id.eq_ignore_ascii_case(library_id)
                {
                    return Some(*hide_shortcut_button);
                }
            }
        }
        None
    }

    /// Check if a user is currently staged to be added (`Some(true)`) or removed (`Some(false)`) in a given group.
    pub fn user_group_staging_state(
        &self,
        site_url: &str,
        group_id: i64,
        user_identifier: &str,
    ) -> Option<bool> {
        for op in &self.ops {
            match op {
                StagingOp::AddUserToGroup {
                    site_url: s,
                    group_id: g,
                    user_identifier: u,
                    ..
                } if s.eq_ignore_ascii_case(site_url)
                    && *g == group_id
                    && u.eq_ignore_ascii_case(user_identifier) =>
                {
                    return Some(true);
                }
                StagingOp::RemoveUserFromGroup {
                    site_url: s,
                    group_id: g,
                    user_identifier: u,
                    ..
                } if s.eq_ignore_ascii_case(site_url)
                    && *g == group_id
                    && u.eq_ignore_ascii_case(user_identifier) =>
                {
                    return Some(false);
                }
                StagingOp::SetSiteAdmin {
                    site_url: s,
                    user_identifier: u,
                    is_site_admin,
                    ..
                } if group_id == SITE_COLLECTION_ADMINS_GROUP_ID
                    && s.trim_end_matches('/')
                        .eq_ignore_ascii_case(site_url.trim_end_matches('/'))
                    && u.eq_ignore_ascii_case(user_identifier) =>
                {
                    return Some(*is_site_admin);
                }
                _ => {}
            }
        }
        None
    }

    /// Return pending additions for a specific group so the UI can render them with `[+]` in green.
    pub fn pending_additions_for_group(
        &self,
        site_url: &str,
        group_id: i64,
    ) -> Vec<(String, String)> {
        let target_site = site_url.trim_end_matches('/');
        self.ops
            .iter()
            .filter_map(|op| match op {
                StagingOp::AddUserToGroup {
                    site_url: s,
                    group_id: g,
                    user_identifier,
                    user_display_name,
                    ..
                } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && *g == group_id =>
                {
                    Some((user_display_name.clone(), user_identifier.clone()))
                }
                StagingOp::SetSiteAdmin {
                    site_url: s,
                    user_identifier,
                    user_display_name,
                    is_site_admin: true,
                    ..
                } if group_id == SITE_COLLECTION_ADMINS_GROUP_ID
                    && s.trim_end_matches('/').eq_ignore_ascii_case(target_site) =>
                {
                    Some((user_display_name.clone(), user_identifier.clone()))
                }
                _ => None,
            })
            .collect()
    }

    /// Count pending operations for a specific group.
    pub fn count_for_group(&self, site_url: &str, group_id: i64) -> usize {
        let target_site = site_url.trim_end_matches('/');
        self.ops
            .iter()
            .filter(|op| match op {
                StagingOp::AddUserToGroup {
                    site_url: s,
                    group_id: g,
                    ..
                }
                | StagingOp::RemoveUserFromGroup {
                    site_url: s,
                    group_id: g,
                    ..
                } => {
                    s.trim_end_matches('/').eq_ignore_ascii_case(target_site) && *g == group_id
                }
                StagingOp::SetSiteAdmin { site_url: s, .. } => {
                    group_id == SITE_COLLECTION_ADMINS_GROUP_ID
                        && s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                }
                _ => false,
            })
            .count()
    }

    /// Return `Some(true)` if a site role assignment is pending for the group, `Some(false)` if a removal is pending, or `None`.
    pub fn site_role_staging_state(
        &self,
        site_url: &str,
        group_title: &str,
        role_name: &str,
    ) -> Option<bool> {
        let target_site = site_url.trim_end_matches('/');
        for op in &self.ops {
            match op {
                StagingOp::AssignSiteRole {
                    site_url: s,
                    group_title: g,
                    role_name: r,
                } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && g.eq_ignore_ascii_case(group_title)
                    && r.eq_ignore_ascii_case(role_name) =>
                {
                    return Some(true);
                }
                StagingOp::RemoveSiteRole {
                    site_url: s,
                    group_title: g,
                    role_name: r,
                } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && g.eq_ignore_ascii_case(group_title)
                    && r.eq_ignore_ascii_case(role_name) =>
                {
                    return Some(false);
                }
                _ => {}
            }
        }
        None
    }

    /// Count pending site-level role assignment/removal operations for a specific group.
    pub fn count_site_role_ops_for_group(&self, site_url: &str, group_title: &str) -> usize {
        let target_site = site_url.trim_end_matches('/');
        self.ops
            .iter()
            .filter(|op| match op {
                StagingOp::AssignSiteRole {
                    site_url: s,
                    group_title: g,
                    ..
                }
                | StagingOp::RemoveSiteRole {
                    site_url: s,
                    group_title: g,
                    ..
                } => {
                    s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                        && g.eq_ignore_ascii_case(group_title)
                }
                _ => false,
            })
            .count()
    }

    /// Return `Some(true)` if `AssignFolderRole` is staged, `Some(false)` if `RemoveFolderRole` is staged, or `None`.
    pub fn folder_role_staging_state(
        &self,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
        principal_name: &str,
        role_name: &str,
    ) -> Option<bool> {
        let target_site = site_url.trim_end_matches('/');
        let target_path = relative_folder_path.trim_matches('/');
        for op in &self.ops {
            match op {
                StagingOp::AssignFolderRole {
                    site_url: s,
                    library_title: l,
                    relative_folder_path: p,
                    principal_name: pr,
                    role_name: r,
                    ..
                } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && l.eq_ignore_ascii_case(library_title)
                    && p.trim_matches('/').eq_ignore_ascii_case(target_path)
                    && pr.eq_ignore_ascii_case(principal_name)
                    && r.eq_ignore_ascii_case(role_name) =>
                {
                    return Some(true);
                }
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
                    && pr.eq_ignore_ascii_case(principal_name)
                    && r.eq_ignore_ascii_case(role_name) =>
                {
                    return Some(false);
                }
                _ => {}
            }
        }
        None
    }

    /// Return pending `(principal_name, principal_type, role_name)` additions staged for a folder.
    pub fn pending_folder_role_additions(
        &self,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
    ) -> Vec<(String, String, String)> {
        let target_site = site_url.trim_end_matches('/');
        let target_path = relative_folder_path.trim_matches('/');
        self.ops
            .iter()
            .filter_map(|op| match op {
                StagingOp::AssignFolderRole {
                    site_url: s,
                    library_title: l,
                    relative_folder_path: p,
                    principal_name,
                    principal_type,
                    role_name,
                    ..
                } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    && l.eq_ignore_ascii_case(library_title)
                    && p.trim_matches('/').eq_ignore_ascii_case(target_path) =>
                {
                    Some((
                        principal_name.clone(),
                        principal_type.clone(),
                        role_name.clone(),
                    ))
                }
                _ => None,
            })
            .collect()
    }

    pub fn build_summary(&self) -> String {
        self.build_summary_for(crate::i18n::Lang::Es)
    }

    pub fn build_summary_for(&self, lang: crate::i18n::Lang) -> String {
        use crate::i18n::Lang;
        if self.ops.is_empty() {
            return lang
                .tr("Sin operaciones pendientes", "No pending operations")
                .to_string();
        }
        let mut adds = 0usize;
        let mut rems = 0usize;
        let mut groups = 0usize;
        let mut folders = 0usize;
        let mut perms = 0usize;
        let mut copies = 0usize;
        let mut sync_changes = 0usize;
        let mut shortcut_changes = 0usize;
        let mut sharing_changes = 0usize;
        let mut deletes = 0usize;

        for op in &self.ops {
            match op {
                StagingOp::AddUserToGroup { .. }
                | StagingOp::SetSiteAdmin {
                    is_site_admin: true,
                    ..
                } => adds += 1,
                StagingOp::RemoveUserFromGroup { .. }
                | StagingOp::SetSiteAdmin {
                    is_site_admin: false,
                    ..
                } => rems += 1,
                StagingOp::CreateGroup { .. } => groups += 1,
                StagingOp::CreateLibrary { .. } | StagingOp::CreateFolder { .. } => folders += 1,
                StagingOp::BreakFolderInheritance { .. }
                | StagingOp::AssignFolderRole { .. }
                | StagingOp::RemoveFolderRole { .. }
                | StagingOp::ResetFolderInheritance { .. }
                | StagingOp::BreakLibraryInheritance { .. }
                | StagingOp::ResetLibraryInheritance { .. }
                | StagingOp::AssignLibraryRole { .. }
                | StagingOp::RemoveLibraryRole { .. }
                | StagingOp::AssignSiteRole { .. }
                | StagingOp::RemoveSiteRole { .. }
                | StagingOp::CreateRoleDefinition { .. } => perms += 1,
                StagingOp::ServerSideCopy { .. } => copies += 1,
                StagingOp::SetSiteOfflineSync { .. } | StagingOp::SetLibraryOfflineSync { .. } => {
                    sync_changes += 1
                }
                StagingOp::SetLibraryOneDriveShortcuts { .. } => shortcut_changes += 1,
                StagingOp::SetSiteMembersCanShare { .. } => sharing_changes += 1,
                StagingOp::DeleteLibrary { .. }
                | StagingOp::DeleteFolder { .. }
                | StagingOp::DeleteFile { .. }
                | StagingOp::DeleteGroup { .. } => deletes += 1,
            }
        }

        let mut parts = Vec::new();
        match lang {
            Lang::Es => {
                if deletes > 0 {
                    parts.push(format!("-{} eliminación(es) DESTRUCTIVA(S)", deletes));
                }
                if adds > 0 {
                    parts.push(format!("+{} alta(s)", adds));
                }
                if rems > 0 {
                    parts.push(format!("-{} baja(s)", rems));
                }
                if groups > 0 {
                    parts.push(format!("+{} grupo(s)", groups));
                }
                if folders > 0 {
                    parts.push(format!("+{} carpeta(s)/bib", folders));
                }
                if perms > 0 {
                    parts.push(format!("{} permiso(s)", perms));
                }
                if copies > 0 {
                    parts.push(format!("{} copia(s) server-side", copies));
                }
                if sync_changes > 0 {
                    parts.push(format!("{} cambio(s) sync SharePoint", sync_changes));
                }
                if shortcut_changes > 0 {
                    parts.push(format!("{} cambio(s) accesos OneDrive", shortcut_changes));
                }
                if sharing_changes > 0 {
                    parts.push(format!("{} cambio(s) compartir", sharing_changes));
                }
            }
            Lang::En => {
                if deletes > 0 {
                    parts.push(format!("-{} DESTRUCTIVE deletion(s)", deletes));
                }
                if adds > 0 {
                    parts.push(format!("+{} addition(s)", adds));
                }
                if rems > 0 {
                    parts.push(format!("-{} removal(s)", rems));
                }
                if groups > 0 {
                    parts.push(format!("+{} group(s)", groups));
                }
                if folders > 0 {
                    parts.push(format!("+{} folder(s)/lib", folders));
                }
                if perms > 0 {
                    parts.push(format!("{} permission(s)", perms));
                }
                if copies > 0 {
                    parts.push(format!("{} server-side copy/copies", copies));
                }
                if sync_changes > 0 {
                    parts.push(format!("{} SharePoint sync change(s)", sync_changes));
                }
                if shortcut_changes > 0 {
                    parts.push(format!("{} OneDrive shortcut change(s)", shortcut_changes));
                }
                if sharing_changes > 0 {
                    parts.push(format!("{} sharing change(s)", sharing_changes));
                }
            }
        }
        parts.join(", ")
    }
}

#[derive(Default)]
struct TxLookupCache {
    libraries: HashMap<(String, String), SpoLibrary>,
    role_defs: HashMap<(String, String), SpoRoleDefinition>,
    groups: HashMap<(String, String), SpoGroup>,
    ensured_users: HashMap<(String, String), i64>,
    confirmed_folders: HashMap<(String, String, String), String>,
}

impl TxLookupCache {
    fn site_key(site_url: &str) -> String {
        site_url.trim().trim_end_matches('/').to_ascii_lowercase()
    }

    fn insert_library(&mut self, site_url: &str, library_title: &str, lib: &SpoLibrary) {
        let sk = Self::site_key(site_url);
        self.libraries
            .insert((sk.clone(), library_title.trim().to_ascii_lowercase()), lib.clone());
        self.libraries
            .insert((sk, lib.title.trim().to_ascii_lowercase()), lib.clone());
    }

    fn invalidate_library(&mut self, site_url: &str, library_title: &str) {
        let sk = Self::site_key(site_url);
        let lk = library_title.trim().to_ascii_lowercase();
        self.libraries.remove(&(sk.clone(), lk.clone()));
        self.confirmed_folders
            .retain(|(s, l, _), _| !(s == &sk && l == &lk));
    }

    fn invalidate_role_defs_for_site(&mut self, site_url: &str) {
        let sk = Self::site_key(site_url);
        self.role_defs.retain(|(s, _), _| s != &sk);
    }

    fn insert_group(&mut self, site_url: &str, grp: &SpoGroup) {
        let sk = Self::site_key(site_url);
        self.groups
            .insert((sk, grp.title.trim().to_ascii_lowercase()), grp.clone());
    }

    fn invalidate_group(&mut self, site_url: &str, group_title: &str) {
        let sk = Self::site_key(site_url);
        self.groups
            .remove(&(sk, group_title.trim().to_ascii_lowercase()));
    }

    fn invalidate_folder_tree(&mut self, site_url: &str, folder_server_relative_url: &str) {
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
            | StagingOp::SetSiteMembersCanShare { .. } => {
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

pub struct TransactionExecutor {
    spo: SpoClient,
    db: Database,
}

impl TransactionExecutor {
    pub fn new(spo: SpoClient, db: Database) -> Self {
        Self { spo, db }
    }

    /// Execute (or dry-run) all operations in a `StagingQueue`, persisting the transaction and reverse payloads in SQLite.
    #[allow(clippy::too_many_arguments)]
    pub async fn apply_queue(
        &self,
        queue: &StagingQueue,
        actor_upn: &str,
        site_url: &str,
        site_title: &str,
        source: &str,
        note: Option<&str>,
        dry_run: bool,
    ) -> Result<ExecutionReport> {
        self.apply_queue_with_progress(
            queue,
            actor_upn,
            site_url,
            site_title,
            source,
            note,
            dry_run,
            false,
            Lang::Es,
            None,
        )
        .await
    }

    /// Execute (or dry-run) all operations in a `StagingQueue`, optionally verifying each step
    /// against the target SharePoint site and streaming `ExecutionProgressEvent`s.
    #[allow(clippy::too_many_arguments)]
    pub async fn apply_queue_with_progress(
        &self,
        queue: &StagingQueue,
        actor_upn: &str,
        site_url: &str,
        site_title: &str,
        source: &str,
        note: Option<&str>,
        dry_run: bool,
        verify_after_apply: bool,
        lang: Lang,
        progress_cb: Option<&(dyn Fn(ExecutionProgressEvent) + Send + Sync)>,
    ) -> Result<ExecutionReport> {
        let summary = queue.build_summary_for(lang);
        if dry_run {
            let operations = queue
                .ops
                .iter()
                .enumerate()
                .map(|(i, op)| ExecutedOpSummary {
                    op_id: None,
                    seq_order: (i + 1) as i32,
                    op_type: op.op_type_code().to_string(),
                    target: op.label_for(lang),
                    status: "DRY_RUN".to_string(),
                    error: None,
                    verified: None,
                    verification_detail: None,
                })
                .collect();
            return Ok(ExecutionReport {
                status: "DRY_RUN".to_string(),
                dry_run: true,
                transaction_id: None,
                site_url: site_url.to_string(),
                summary,
                total_duration_ms: None,
                operations,
            });
        }

        if queue.is_empty() {
            return Err(anyhow!(
                "{}",
                lang.tr(
                    "No hay cambios pendientes en la cola para aplicar",
                    "No pending changes in queue to apply"
                )
            ));
        }

        let preflight_reqs = queue_permission_requirements(queue);
        if preflight_reqs.requires_site_admin || preflight_reqs.requires_manage_permissions {
            let site_access = self.spo.check_user_site_role(site_url).await?;
            evaluate_preflight_access(
                preflight_reqs,
                site_access.as_ref(),
                site_url,
                actor_upn,
                lang,
            )?;
        }

        let tx_id = self.db.create_transaction(
            actor_upn,
            site_url,
            site_title,
            source,
            note,
            &summary,
        )?;
        let total_ops = queue.ops.len();
        if let Some(cb) = progress_cb {
            cb(ExecutionProgressEvent::TransactionStarted {
                transaction_id: tx_id,
                total_ops,
            });
        }

        let tx_t0 = Instant::now();
        let mut cache = TxLookupCache::default();
        let mut op_summaries = Vec::new();
        let mut success_count = 0usize;
        let mut fail_count = 0usize;
        let mut verify_fail_count = 0usize;

        for (idx, op) in queue.ops.iter().enumerate() {
            let seq_usize = idx + 1;
            let seq = seq_usize as i32;
            let op_type = op.op_type_code();
            let label = op.label_for(lang);
            let forward_json = serde_json::to_string(op).unwrap_or_else(|_| "{}".to_string());

            if let Some(cb) = progress_cb {
                cb(ExecutionProgressEvent::StepStarted {
                    seq_order: seq_usize,
                    total_ops,
                    op_type: op_type.to_string(),
                    label: label.clone(),
                });
            }

            let exec_t0 = Instant::now();
            let exec_res = self.execute_single_forward(&mut cache, op).await;
            let exec_ms = exec_t0.elapsed().as_millis() as u64;

            match exec_res {
                Ok(rev_payload) => {
                    success_count += 1;
                    let exec_detail = match &rev_payload {
                        ReversePayload::NoOp { reason } => Some(reason.clone()),
                        _ => None,
                    };
                    if let Some(cb) = progress_cb {
                        cb(ExecutionProgressEvent::StepExecuted {
                            seq_order: seq_usize,
                            total_ops,
                            succeeded: true,
                            duration_ms: exec_ms,
                            detail: exec_detail,
                            error: None,
                        });
                    }

                    if verify_after_apply {
                        if let Some(cb) = progress_cb {
                            cb(ExecutionProgressEvent::StepVerifying {
                                seq_order: seq_usize,
                                total_ops,
                            });
                        }
                        let ver_t0 = Instant::now();
                        let ver = self
                            .verify_single_op_with_retry_cached(&mut cache, op, lang)
                            .await;
                        let ver_ms = ver_t0.elapsed().as_millis() as u64;
                        let verified_ok = ver.status != VerificationStatus::Failed;

                        if let Some(cb) = progress_cb {
                            cb(ExecutionProgressEvent::StepVerified {
                                seq_order: seq_usize,
                                total_ops,
                                verified: verified_ok,
                                detail: ver.detail.clone(),
                                duration_ms: ver_ms,
                            });
                        }

                        // Keep DB status as APPLIED even if verification fails so LIFO Rollback
                        // can still revert the forward mutation; store verification warning in error_message.
                        let db_err_msg = if verified_ok {
                            None
                        } else {
                            verify_fail_count += 1;
                            Some(format!("[VERIFY_FAILED] {}", ver.detail))
                        };

                        let op_id = self.db.record_operation(
                            tx_id,
                            seq,
                            op_type,
                            &label,
                            &forward_json,
                            &rev_payload,
                            "APPLIED",
                            db_err_msg.as_deref(),
                        )?;
                        op_summaries.push(ExecutedOpSummary {
                            op_id: Some(op_id),
                            seq_order: seq,
                            op_type: op_type.to_string(),
                            target: label,
                            status: if verified_ok {
                                "APPLIED".to_string()
                            } else {
                                "VERIFY_FAILED".to_string()
                            },
                            error: db_err_msg,
                            verified: Some(verified_ok),
                            verification_detail: Some(ver.detail),
                        });
                    } else {
                        let op_id = self.db.record_operation(
                            tx_id,
                            seq,
                            op_type,
                            &label,
                            &forward_json,
                            &rev_payload,
                            "APPLIED",
                            None,
                        )?;
                        op_summaries.push(ExecutedOpSummary {
                            op_id: Some(op_id),
                            seq_order: seq,
                            op_type: op_type.to_string(),
                            target: label,
                            status: "APPLIED".to_string(),
                            error: None,
                            verified: None,
                            verification_detail: None,
                        });
                    }
                }
                Err(err) => {
                    fail_count += 1;
                    let err_str = err.to_string();
                    if let Some(cb) = progress_cb {
                        cb(ExecutionProgressEvent::StepExecuted {
                            seq_order: seq_usize,
                            total_ops,
                            succeeded: false,
                            duration_ms: exec_ms,
                            detail: None,
                            error: Some(err_str.clone()),
                        });
                    }
                    let noop = ReversePayload::NoOp {
                        reason: "Operación fallida durante la aplicación".to_string(),
                    };
                    let op_id = self.db.record_operation(
                        tx_id,
                        seq,
                        op_type,
                        &label,
                        &forward_json,
                        &noop,
                        "FAILED",
                        Some(&err_str),
                    )?;
                    op_summaries.push(ExecutedOpSummary {
                        op_id: Some(op_id),
                        seq_order: seq,
                        op_type: op_type.to_string(),
                        target: label,
                        status: "FAILED".to_string(),
                        error: Some(err_str),
                        verified: None,
                        verification_detail: None,
                    });
                }
            }
        }

        let final_status = match (success_count, fail_count, verify_fail_count) {
            (_, 0, 0) => "APPLIED",
            (0, _, _) => "FAILED",
            _ => "PARTIAL",
        };
        self.db.update_transaction_status(tx_id, final_status)?;

        Ok(ExecutionReport {
            status: final_status.to_string(),
            dry_run: false,
            transaction_id: Some(tx_id),
            site_url: site_url.to_string(),
            summary,
            total_duration_ms: Some(tx_t0.elapsed().as_millis() as u64),
            operations: op_summaries,
        })
    }

    async fn resolve_library_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        library_title: &str,
    ) -> Result<SpoLibrary> {
        let key = (
            TxLookupCache::site_key(site_url),
            library_title.trim().to_ascii_lowercase(),
        );
        if let Some(lib) = cache.libraries.get(&key) {
            return Ok(lib.clone());
        }
        let lib = self.spo.resolve_library(site_url, library_title).await?;
        cache.insert_library(site_url, library_title, &lib);
        Ok(lib)
    }

    async fn resolve_role_definition_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        role_name: &str,
    ) -> Result<SpoRoleDefinition> {
        let key = (
            TxLookupCache::site_key(site_url),
            role_name.trim().to_ascii_lowercase(),
        );
        if let Some(rd) = cache.role_defs.get(&key) {
            return Ok(rd.clone());
        }
        let rd = self.spo.resolve_role_definition(site_url, role_name).await?;
        cache.role_defs.insert(key, rd.clone());
        Ok(rd)
    }

    async fn resolve_group_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        group_title: &str,
    ) -> Result<SpoGroup> {
        let key = (
            TxLookupCache::site_key(site_url),
            group_title.trim().to_ascii_lowercase(),
        );
        if let Some(grp) = cache.groups.get(&key) {
            return Ok(grp.clone());
        }
        let grp = self.spo.resolve_group(site_url, group_title).await?;
        cache.insert_group(site_url, &grp);
        Ok(grp)
    }

    async fn ensure_user_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        principal_name: &str,
    ) -> Result<i64> {
        let key = (
            TxLookupCache::site_key(site_url),
            principal_name.trim().to_ascii_lowercase(),
        );
        if let Some(&id) = cache.ensured_users.get(&key) {
            return Ok(id);
        }
        let ensured = self.spo.ensure_user(site_url, principal_name).await?;
        cache.ensured_users.insert(key, ensured.id);
        Ok(ensured.id)
    }

    async fn ensure_folder_path_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
    ) -> Result<String> {
        let key = (
            TxLookupCache::site_key(site_url),
            library_title.trim().to_ascii_lowercase(),
            relative_folder_path.trim_matches('/').to_ascii_lowercase(),
        );
        if let Some(srv_url) = cache.confirmed_folders.get(&key) {
            return Ok(srv_url.clone());
        }
        let (srv_url, _) = self
            .spo
            .ensure_folder_path(site_url, library_title, relative_folder_path)
            .await?;
        cache.confirmed_folders.insert(key, srv_url.clone());
        Ok(srv_url)
    }

    async fn resolve_principal_id(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        principal_name: &str,
        principal_type: &str,
        create_group_if_missing: bool,
    ) -> Result<i64> {
        if principal_type.eq_ignore_ascii_case("SharePointGroup") {
            match self
                .resolve_group_cached(cache, site_url, principal_name)
                .await
            {
                Ok(g) => Ok(g.id),
                Err(_) if create_group_if_missing => {
                    let created = self
                        .spo
                        .create_group(
                            site_url,
                            principal_name,
                            "Grupo creado automáticamente por SPOIberia",
                        )
                        .await?;
                    cache.insert_group(site_url, &created);
                    Ok(created.id)
                }
                Err(e) => Err(e),
            }
        } else {
            self.ensure_user_cached(cache, site_url, principal_name)
                .await
        }
    }

    async fn resolve_target_group_id(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        group_id: i64,
        group_title: &str,
    ) -> Result<i64> {
        if group_id > 0 {
            Ok(group_id)
        } else {
            Ok(self
                .resolve_group_cached(cache, site_url, group_title)
                .await?
                .id)
        }
    }

    async fn execute_single_forward(
        &self,
        cache: &mut TxLookupCache,
        op: &StagingOp,
    ) -> Result<ReversePayload> {
        match op {
            StagingOp::AddUserToGroup {
                site_url,
                group_id,
                group_title,
                user_identifier,
                ..
            } => {
                let resolved_gid = self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await?;
                let added = self
                    .spo
                    .add_user_to_group(site_url, resolved_gid, user_identifier)
                    .await?;
                Ok(ReversePayload::RemoveAddedUser {
                    site_url: site_url.clone(),
                    group_id: resolved_gid,
                    user_id: Some(added.id),
                    login_name: added.login_name,
                })
            }
            StagingOp::RemoveUserFromGroup {
                site_url,
                group_id,
                group_title,
                user_id,
                user_identifier,
                ..
            } => {
                let resolved_gid = self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await?;
                let canonical_login = self
                    .spo
                    .remove_user_from_group(site_url, resolved_gid, *user_id, user_identifier)
                    .await?;
                Ok(ReversePayload::RestoreRemovedUser {
                    site_url: site_url.clone(),
                    group_id: resolved_gid,
                    login_name: canonical_login,
                })
            }
            StagingOp::CreateLibrary {
                site_url,
                library_title,
                description,
            } => {
                if let Ok(existing) = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await
                {
                    if existing.title.eq_ignore_ascii_case(library_title) {
                        return Ok(ReversePayload::NoOp {
                            reason: format!("La biblioteca '{}' ya existía", library_title),
                        });
                    }
                }
                let created = self
                    .spo
                    .create_document_library(site_url, library_title, description)
                    .await?;
                cache.insert_library(site_url, library_title, &created);
                Ok(ReversePayload::DeleteCreatedLibrary {
                    site_url: site_url.clone(),
                    library_id: created.id,
                })
            }
            StagingOp::CreateGroup {
                site_url,
                group_title,
                description,
            } => {
                if self
                    .resolve_group_cached(cache, site_url, group_title)
                    .await
                    .is_ok()
                {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("El grupo '{}' ya existía", group_title),
                    });
                }
                let created = self
                    .spo
                    .create_group(site_url, group_title, description)
                    .await?;
                cache.insert_group(site_url, &created);
                Ok(ReversePayload::DeleteCreatedGroup {
                    site_url: site_url.clone(),
                    group_id: created.id,
                })
            }
            StagingOp::CreateRoleDefinition {
                site_url,
                role_name,
                description,
                order,
                base_permissions_high,
                base_permissions_low,
            } => {
                let existing = self.spo.get_role_definitions(site_url).await?;
                if existing
                    .iter()
                    .any(|d| d.name.trim().eq_ignore_ascii_case(role_name.trim()))
                {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("El nivel de permiso '{}' ya existía en el destino", role_name),
                    });
                }
                let created = self
                    .spo
                    .create_role_definition(
                        site_url,
                        role_name,
                        description,
                        *order,
                        *base_permissions_high,
                        *base_permissions_low,
                    )
                    .await?;
                cache.invalidate_role_defs_for_site(site_url);
                Ok(ReversePayload::DeleteCreatedRoleDefinition {
                    site_url: site_url.clone(),
                    role_def_id: created.id,
                })
            }
            StagingOp::CreateFolder {
                site_url,
                library_title,
                relative_folder_path,
            } => {
                let (srv_url, created_new) = self
                    .spo
                    .ensure_folder_path(site_url, library_title, relative_folder_path)
                    .await?;
                cache.confirmed_folders.insert(
                    (
                        TxLookupCache::site_key(site_url),
                        library_title.trim().to_ascii_lowercase(),
                        relative_folder_path.trim_matches('/').to_ascii_lowercase(),
                    ),
                    srv_url.clone(),
                );
                if created_new {
                    Ok(ReversePayload::DeleteCreatedFolder {
                        site_url: site_url.clone(),
                        folder_server_relative_url: srv_url,
                    })
                } else {
                    Ok(ReversePayload::NoOp {
                        reason: format!("La carpeta '{}' ya existía", srv_url),
                    })
                }
            }
            StagingOp::BreakFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
                copy_parent_roles,
                clear_subscopes,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let had_unique_before = self
                    .spo
                    .folder_has_unique_roles(site_url, &srv_url)
                    .await
                    .unwrap_or(false);
                if had_unique_before && !*clear_subscopes {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("La carpeta '{}' ya tenía permisos únicos", srv_url),
                    });
                }
                self.spo
                    .break_folder_inheritance(
                        site_url,
                        &srv_url,
                        *copy_parent_roles,
                        *clear_subscopes,
                    )
                    .await?;
                Ok(ReversePayload::ResetFolderInheritance {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    had_unique_roles_before: had_unique_before,
                })
            }
            StagingOp::AssignFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                principal_type,
                role_name,
                create_group_if_missing,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(
                        cache,
                        site_url,
                        principal_name,
                        principal_type,
                        *create_group_if_missing,
                    )
                    .await?;

                self.spo
                    .add_folder_role_assignment(site_url, &srv_url, principal_id, role_def.id)
                    .await?;

                Ok(ReversePayload::RemoveFolderRoleAssignment {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::RemoveFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                principal_type,
                role_name,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(cache, site_url, principal_name, principal_type, false)
                    .await?;

                self.spo
                    .remove_folder_role_assignment(site_url, &srv_url, principal_id, role_def.id)
                    .await?;

                Ok(ReversePayload::RestoreFolderRoleAssignment {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::ResetFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let had_unique_before = self
                    .spo
                    .folder_has_unique_roles(site_url, &srv_url)
                    .await
                    .unwrap_or(false);
                let previous_assignments = if had_unique_before {
                    self.spo
                        .get_folder_role_assignments(site_url, &srv_url)
                        .await
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                if had_unique_before {
                    self.spo.reset_folder_inheritance(site_url, &srv_url).await?;
                }
                Ok(ReversePayload::RestoreFolderUniqueRoles {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    had_unique_roles_before: had_unique_before,
                    previous_assignments,
                })
            }
            StagingOp::BreakLibraryInheritance {
                site_url,
                library_title,
                copy_parent_roles,
                clear_subscopes,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let had_unique_before = self
                    .spo
                    .library_has_unique_roles(site_url, &lib.id)
                    .await
                    .unwrap_or(false);
                if had_unique_before && !*clear_subscopes {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("La biblioteca '{}' ya tenía permisos únicos", lib.title),
                    });
                }
                self.spo
                    .break_library_inheritance(
                        site_url,
                        &lib.id,
                        *copy_parent_roles,
                        *clear_subscopes,
                    )
                    .await?;
                Ok(ReversePayload::ResetLibraryInheritance {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    had_unique_roles_before: had_unique_before,
                })
            }
            StagingOp::ResetLibraryInheritance {
                site_url,
                library_title,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let had_unique_before = self
                    .spo
                    .library_has_unique_roles(site_url, &lib.id)
                    .await
                    .unwrap_or(false);
                if !had_unique_before {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "La biblioteca '{}' ya heredaba permisos del sitio",
                            lib.title
                        ),
                    });
                }
                let previous_assignments = self
                    .spo
                    .get_library_role_assignments(site_url, &lib.id)
                    .await
                    .unwrap_or_default();
                self.spo
                    .reset_library_inheritance(site_url, &lib.id)
                    .await?;
                Ok(ReversePayload::RestoreLibraryUniqueRoles {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    had_unique_roles_before: true,
                    previous_assignments,
                })
            }
            StagingOp::AssignLibraryRole {
                site_url,
                library_title,
                principal_name,
                principal_type,
                role_name,
                create_group_if_missing,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(
                        cache,
                        site_url,
                        principal_name,
                        principal_type,
                        *create_group_if_missing,
                    )
                    .await?;
                self.spo
                    .add_library_role_assignment(site_url, &lib.id, principal_id, role_def.id)
                    .await?;
                Ok(ReversePayload::RemoveLibraryRoleAssignment {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::RemoveLibraryRole {
                site_url,
                library_title,
                principal_name,
                principal_type,
                role_name,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(cache, site_url, principal_name, principal_type, false)
                    .await?;
                self.spo
                    .remove_library_role_assignment(site_url, &lib.id, principal_id, role_def.id)
                    .await?;
                Ok(ReversePayload::RestoreLibraryRoleAssignment {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::AssignSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = self
                    .resolve_group_cached(cache, site_url, group_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                self.spo
                    .add_site_role_assignment(site_url, grp.id, role_def.id)
                    .await?;
                Ok(ReversePayload::RemoveSiteRoleAssignment {
                    site_url: site_url.clone(),
                    principal_id: grp.id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::RemoveSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = self
                    .resolve_group_cached(cache, site_url, group_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                self.spo
                    .remove_site_role_assignment(site_url, grp.id, role_def.id)
                    .await?;
                Ok(ReversePayload::RestoreSiteRoleAssignment {
                    site_url: site_url.clone(),
                    principal_id: grp.id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::ServerSideCopy {
                source_site_url,
                target_site_url,
                source_server_relative_url,
                target_folder_server_relative_url,
                is_folder,
                overwrite,
            } => {
                self.spo
                    .server_side_copy_item(
                        source_site_url,
                        source_server_relative_url,
                        target_site_url,
                        target_folder_server_relative_url,
                        *is_folder,
                        *overwrite,
                    )
                    .await?;
                let copied_dest = compute_copy_dest_path(
                    source_server_relative_url,
                    target_folder_server_relative_url,
                );
                if *is_folder {
                    Ok(ReversePayload::DeleteCreatedFolder {
                        site_url: target_site_url.clone(),
                        folder_server_relative_url: copied_dest,
                    })
                } else {
                    Ok(ReversePayload::NoOp {
                        reason: format!("Archivo copiado server-side en '{}'", copied_dest),
                    })
                }
            }
            StagingOp::SetSiteOfflineSync {
                site_url,
                site_title,
                exclude_from_offline_client,
            } => {
                let (_, prev) = self.spo.get_web_offline_sync(site_url).await?;
                if prev == *exclude_from_offline_client {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "El sitio '{}' ya tenía ExcludeFromOfflineClient={}",
                            site_title, prev
                        ),
                    });
                }
                self.spo
                    .set_web_offline_sync(site_url, *exclude_from_offline_client)
                    .await?;
                Ok(ReversePayload::RestoreSiteOfflineSync {
                    site_url: site_url.clone(),
                    previous_exclude_from_offline_client: prev,
                })
            }
            StagingOp::SetSiteMembersCanShare {
                site_url,
                site_title,
                members_can_share,
            } => {
                let (_, prev) = self.spo.get_web_members_can_share(site_url).await?;
                if prev == *members_can_share {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "El sitio '{}' ya tenía MembersCanShare={}",
                            site_title, prev
                        ),
                    });
                }
                self.spo
                    .set_web_members_can_share(site_url, *members_can_share)
                    .await?;
                Ok(ReversePayload::RestoreSiteMembersCanShare {
                    site_url: site_url.clone(),
                    previous_members_can_share: prev,
                })
            }
            StagingOp::SetLibraryOfflineSync {
                site_url,
                library_id,
                library_title,
                exclude_from_offline_client,
                apply_view_formatting,
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    self.resolve_library_cached(cache, site_url, library_title)
                        .await?
                        .id
                } else {
                    library_id.clone()
                };
                let prev_exclude = self
                    .spo
                    .get_library_offline_sync(site_url, &resolved_lib_id)
                    .await?;
                let mut changed_exclude = false;
                if prev_exclude != *exclude_from_offline_client {
                    self.spo
                        .set_library_offline_sync(
                            site_url,
                            &resolved_lib_id,
                            *exclude_from_offline_client,
                        )
                        .await?;
                    changed_exclude = true;
                }
                let view_backups = if *apply_view_formatting {
                    self.spo
                        .apply_library_sync_view_formatting(
                            site_url,
                            &resolved_lib_id,
                            *exclude_from_offline_client,
                        )
                        .await?
                } else {
                    self.spo
                        .apply_library_sync_button_view_formatting(
                            site_url,
                            &resolved_lib_id,
                            *exclude_from_offline_client,
                        )
                        .await?
                };
                if !changed_exclude && view_backups.is_empty() {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "La biblioteca '{}' ya tenía el estado solicitado (ExcludeFromOfflineClient={} y vistas actualizadas)",
                            library_title, prev_exclude
                        ),
                    });
                }
                Ok(ReversePayload::RestoreLibraryOfflineSync {
                    site_url: site_url.clone(),
                    library_id: resolved_lib_id,
                    previous_exclude_from_offline_client: prev_exclude,
                    restore_exclude_flag: changed_exclude,
                    previous_view_formatters: view_backups,
                })
            }
            StagingOp::SetLibraryOneDriveShortcuts {
                site_url,
                library_id,
                library_title,
                hide_shortcut_button,
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    self.resolve_library_cached(cache, site_url, library_title)
                        .await?
                        .id
                } else {
                    library_id.clone()
                };
                let view_backups = self
                    .spo
                    .apply_library_shortcut_view_formatting(
                        site_url,
                        &resolved_lib_id,
                        *hide_shortcut_button,
                    )
                    .await?;
                if view_backups.is_empty() {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "La biblioteca '{}' ya tenía los accesos directos a OneDrive en el estado solicitado (ocultos={})",
                            library_title, hide_shortcut_button
                        ),
                    });
                }
                Ok(ReversePayload::RestoreLibraryOneDriveShortcuts {
                    site_url: site_url.clone(),
                    library_id: resolved_lib_id,
                    previous_view_formatters: view_backups,
                })
            }
            StagingOp::DeleteLibrary {
                site_url,
                library_id,
                library_title,
            } => {
                self.spo
                    .delete_document_library(site_url, library_id)
                    .await?;
                cache.invalidate_library(site_url, library_title);
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de biblioteca '{}' (no reversible desde SQLite)",
                        library_title
                    ),
                })
            }
            StagingOp::DeleteFolder {
                site_url,
                folder_server_relative_url,
            } => {
                self.spo
                    .delete_folder(site_url, folder_server_relative_url)
                    .await?;
                cache.invalidate_folder_tree(site_url, folder_server_relative_url);
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de carpeta '{}' (no reversible desde SQLite)",
                        folder_server_relative_url
                    ),
                })
            }
            StagingOp::DeleteFile {
                site_url,
                file_server_relative_url,
            } => {
                self.spo
                    .delete_file(site_url, file_server_relative_url)
                    .await?;
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de archivo '{}' (no reversible desde SQLite)",
                        file_server_relative_url
                    ),
                })
            }
            StagingOp::DeleteGroup {
                site_url,
                group_id,
                group_title,
            } => {
                self.spo.delete_group(site_url, *group_id).await?;
                cache.invalidate_group(site_url, group_title);
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de grupo '{}' (no reversible desde SQLite)",
                        group_title
                    ),
                })
            }
            StagingOp::SetSiteAdmin {
                site_url,
                user_identifier,
                user_display_name,
                is_site_admin,
            } => {
                let (user_id, prev) = self
                    .spo
                    .set_site_collection_admin(site_url, user_identifier, *is_site_admin)
                    .await?;
                if prev == *is_site_admin {
                    Ok(ReversePayload::NoOp {
                        reason: format!(
                            "'{}' ({}) ya tenía IsSiteAdmin={}",
                            user_display_name, user_identifier, prev
                        ),
                    })
                } else {
                    Ok(ReversePayload::RestoreSiteAdmin {
                        site_url: site_url.clone(),
                        user_id,
                        previous_is_site_admin: prev,
                    })
                }
            }
        }
    }

    /// Revert an entire transaction (or a specific operation `only_op_id`) in LIFO order (`seq_order DESC`).
    pub async fn revert_transaction(
        &self,
        transaction_id: i64,
        only_op_id: Option<i64>,
        dry_run: bool,
    ) -> Result<(TransactionRecord, Vec<ExecutedOpSummary>)> {
        let tx = self
            .db
            .get_transaction(transaction_id)?
            .ok_or_else(|| anyhow!("No existe la transacción #{}", transaction_id))?;

        let mut ops: Vec<TransactionOpRecord> =
            self.db.get_transaction_operations(transaction_id)?;
        // Reverse order (LIFO) for safe rollback
        ops.reverse();

        if let Some(target_op) = only_op_id {
            ops.retain(|o| o.id == target_op);
            if ops.is_empty() {
                return Err(anyhow!(
                    "No se encontró la operación #{} dentro de la transacción #{}",
                    target_op,
                    transaction_id
                ));
            }
        }

        let mut summaries = Vec::new();

        for op in ops {
            if op.status != "APPLIED" {
                summaries.push(ExecutedOpSummary {
                    op_id: Some(op.id),
                    seq_order: op.seq_order,
                    op_type: op.op_type.clone(),
                    target: op.target_label.clone(),
                    status: format!("SKIPPED ({})", op.status),
                    error: None,
                    verified: None,
                    verification_detail: None,
                });
                continue;
            }

            if dry_run {
                summaries.push(ExecutedOpSummary {
                    op_id: Some(op.id),
                    seq_order: op.seq_order,
                    op_type: op.op_type.clone(),
                    target: format!("REVERT: {}", op.target_label),
                    status: "DRY_RUN_REVERT".to_string(),
                    error: None,
                    verified: None,
                    verification_detail: None,
                });
                continue;
            }

            let rev: ReversePayload = serde_json::from_str(&op.reverse_payload)?;
            match self.execute_single_reverse(&rev).await {
                Ok(()) => {
                    self.db.update_operation_status(op.id, "REVERTED", None)?;
                    summaries.push(ExecutedOpSummary {
                        op_id: Some(op.id),
                        seq_order: op.seq_order,
                        op_type: op.op_type.clone(),
                        target: op.target_label.clone(),
                        status: "REVERTED".to_string(),
                        error: None,
                        verified: None,
                        verification_detail: None,
                    });
                }
                Err(e) => {
                    let msg = e.to_string();
                    self.db
                        .update_operation_status(op.id, "APPLIED", Some(&msg))?;
                    summaries.push(ExecutedOpSummary {
                        op_id: Some(op.id),
                        seq_order: op.seq_order,
                        op_type: op.op_type.clone(),
                        target: op.target_label.clone(),
                        status: "REVERT_FAILED".to_string(),
                        error: Some(msg),
                        verified: None,
                        verification_detail: None,
                    });
                }
            }
        }

        if !dry_run {
            let all_ops = self.db.get_transaction_operations(transaction_id)?;
            let any_applied = all_ops.iter().any(|o| o.status == "APPLIED");
            let any_reverted = all_ops.iter().any(|o| o.status == "REVERTED");
            let new_tx_status = match (any_applied, any_reverted) {
                (false, true) => "REVERTED",
                (true, true) => "PARTIAL",
                _ => &tx.status,
            };
            self.db
                .update_transaction_status(transaction_id, new_tx_status)?;
        }

        let updated_tx = self
            .db
            .get_transaction(transaction_id)?
            .unwrap_or(tx);
        Ok((updated_tx, summaries))
    }

    async fn execute_single_reverse(&self, rev: &ReversePayload) -> Result<()> {
        match rev {
            ReversePayload::RemoveAddedUser {
                site_url,
                group_id,
                user_id,
                login_name,
            } => {
                self.spo
                    .remove_user_from_group(site_url, *group_id, *user_id, login_name)
                    .await?;
                Ok(())
            }
            ReversePayload::RestoreRemovedUser {
                site_url,
                group_id,
                login_name,
            } => {
                self.spo
                    .add_user_to_group(site_url, *group_id, login_name)
                    .await?;
                Ok(())
            }
            ReversePayload::DeleteCreatedGroup { site_url, group_id } => {
                self.spo.delete_group(site_url, *group_id).await
            }
            ReversePayload::DeleteCreatedRoleDefinition {
                site_url,
                role_def_id,
            } => {
                self.spo
                    .delete_role_definition(site_url, *role_def_id)
                    .await
            }
            ReversePayload::DeleteCreatedLibrary {
                site_url,
                library_id,
            } => self.spo.delete_document_library(site_url, library_id).await,
            ReversePayload::DeleteCreatedFolder {
                site_url,
                folder_server_relative_url,
            } => {
                self.spo
                    .delete_folder(site_url, folder_server_relative_url)
                    .await
            }
            ReversePayload::ResetFolderInheritance {
                site_url,
                folder_server_relative_url,
                had_unique_roles_before,
            } => {
                if !had_unique_roles_before {
                    self.spo
                        .reset_folder_inheritance(site_url, folder_server_relative_url)
                        .await?;
                }
                Ok(())
            }
            ReversePayload::RemoveFolderRoleAssignment {
                site_url,
                folder_server_relative_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .remove_folder_role_assignment(
                        site_url,
                        folder_server_relative_url,
                        *principal_id,
                        *role_def_id,
                    )
                    .await
            }
            ReversePayload::RestoreFolderRoleAssignment {
                site_url,
                folder_server_relative_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .add_folder_role_assignment(
                        site_url,
                        folder_server_relative_url,
                        *principal_id,
                        *role_def_id,
                    )
                    .await
            }
            ReversePayload::RestoreFolderUniqueRoles {
                site_url,
                folder_server_relative_url,
                had_unique_roles_before,
                previous_assignments,
            } => {
                if *had_unique_roles_before {
                    self.spo
                        .break_folder_inheritance(
                            site_url,
                            folder_server_relative_url,
                            false,
                            false,
                        )
                        .await?;
                    for entry in previous_assignments {
                        for role_name in &entry.roles {
                            if let Ok(role_def) =
                                self.spo.resolve_role_definition(site_url, role_name).await
                            {
                                self.spo
                                    .add_folder_role_assignment(
                                        site_url,
                                        folder_server_relative_url,
                                        entry.principal_id,
                                        role_def.id,
                                    )
                                    .await?;
                            }
                        }
                    }
                }
                Ok(())
            }
            ReversePayload::ResetLibraryInheritance {
                site_url,
                library_id,
                had_unique_roles_before,
            } => {
                if !had_unique_roles_before {
                    self.spo
                        .reset_library_inheritance(site_url, library_id)
                        .await?;
                }
                Ok(())
            }
            ReversePayload::RemoveLibraryRoleAssignment {
                site_url,
                library_id,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .remove_library_role_assignment(site_url, library_id, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreLibraryRoleAssignment {
                site_url,
                library_id,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .add_library_role_assignment(site_url, library_id, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreLibraryUniqueRoles {
                site_url,
                library_id,
                had_unique_roles_before,
                previous_assignments,
            } => {
                if *had_unique_roles_before {
                    self.spo
                        .break_library_inheritance(site_url, library_id, false, false)
                        .await?;
                    for entry in previous_assignments {
                        for role_name in &entry.roles {
                            if let Ok(role_def) =
                                self.spo.resolve_role_definition(site_url, role_name).await
                            {
                                self.spo
                                    .add_library_role_assignment(
                                        site_url,
                                        library_id,
                                        entry.principal_id,
                                        role_def.id,
                                    )
                                    .await?;
                            }
                        }
                    }
                }
                Ok(())
            }
            ReversePayload::RestoreSiteAdmin {
                site_url,
                user_id,
                previous_is_site_admin,
            } => {
                self.spo
                    .set_site_collection_admin_by_id(site_url, *user_id, *previous_is_site_admin)
                    .await
            }
            ReversePayload::RemoveSiteRoleAssignment {
                site_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .remove_site_role_assignment(site_url, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreSiteRoleAssignment {
                site_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .add_site_role_assignment(site_url, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreSiteOfflineSync {
                site_url,
                previous_exclude_from_offline_client,
            } => {
                self.spo
                    .set_web_offline_sync(site_url, *previous_exclude_from_offline_client)
                    .await
            }
            ReversePayload::RestoreSiteMembersCanShare {
                site_url,
                previous_members_can_share,
            } => {
                self.spo
                    .set_web_members_can_share(site_url, *previous_members_can_share)
                    .await
            }
            ReversePayload::RestoreLibraryOfflineSync {
                site_url,
                library_id,
                previous_exclude_from_offline_client,
                restore_exclude_flag,
                previous_view_formatters,
            } => {
                if *restore_exclude_flag {
                    self.spo
                        .set_library_offline_sync(
                            site_url,
                            library_id,
                            *previous_exclude_from_offline_client,
                        )
                        .await?;
                }
                for backup in previous_view_formatters {
                    self.spo
                        .set_view_custom_formatter(
                            site_url,
                            library_id,
                            &backup.view_id,
                            &backup.previous_custom_formatter,
                        )
                        .await?;
                }
                Ok(())
            }
            ReversePayload::RestoreLibraryOneDriveShortcuts {
                site_url,
                library_id,
                previous_view_formatters,
            } => {
                for backup in previous_view_formatters {
                    self.spo
                        .set_view_custom_formatter(
                            site_url,
                            library_id,
                            &backup.view_id,
                            &backup.previous_custom_formatter,
                        )
                        .await?;
                }
                Ok(())
            }
            ReversePayload::NoOp { .. } => Ok(()),
        }
    }

    /// Verify a forward operation against the target SharePoint site with brief retries
    /// (`0 ms`, `500 ms`, `1500 ms`) to absorb SharePoint Online eventual consistency.
    pub async fn verify_single_op_with_retry(
        &self,
        op: &StagingOp,
        lang: Lang,
    ) -> VerificationResult {
        let mut cache = TxLookupCache::default();
        self.verify_single_op_with_retry_cached(&mut cache, op, lang)
            .await
    }

    async fn verify_single_op_with_retry_cached(
        &self,
        cache: &mut TxLookupCache,
        op: &StagingOp,
        lang: Lang,
    ) -> VerificationResult {
        const RETRY_DELAYS_MS: [u64; 3] = [0, 500, 1500];
        let mut last_res = VerificationResult {
            status: VerificationStatus::Failed,
            detail: String::new(),
        };
        for (attempt, delay_ms) in RETRY_DELAYS_MS.iter().enumerate() {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(*delay_ms)).await;
            }
            let res = self.verify_single_op_cached(cache, op, lang).await;
            if res.status != VerificationStatus::Failed {
                return res;
            }
            last_res = res;
        }
        last_res
    }

    async fn resolve_folder_server_relative_url(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
    ) -> Result<String> {
        let lib = self
            .resolve_library_cached(cache, site_url, library_title)
            .await?;
        let lib_root = lib.server_relative_url.trim_end_matches('/');
        let clean_rel = relative_folder_path.trim_matches('/');
        if clean_rel.is_empty() {
            Ok(lib_root.to_string())
        } else {
            Ok(format!("{}/{}", lib_root, clean_rel))
        }
    }

    /// Perform a single destination verification check for `op` against SharePoint Online.
    pub async fn verify_single_op(&self, op: &StagingOp, lang: Lang) -> VerificationResult {
        let mut cache = TxLookupCache::default();
        self.verify_single_op_cached(&mut cache, op, lang).await
    }

    async fn verify_single_op_cached(
        &self,
        cache: &mut TxLookupCache,
        op: &StagingOp,
        lang: Lang,
    ) -> VerificationResult {
        let ok = |detail: String| VerificationResult {
            status: VerificationStatus::Verified,
            detail,
        };
        let fail = |detail: String| VerificationResult {
            status: VerificationStatus::Failed,
            detail,
        };

        match op {
            StagingOp::AddUserToGroup {
                site_url,
                group_id,
                group_title,
                user_identifier,
                ..
            } => {
                let target_gid = match self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await
                {
                    Ok(gid) => gid,
                    Err(e) => {
                        return fail(match lang {
                            Lang::Es => format!("No se pudo resolver el grupo '{}': {}", group_title, e),
                            Lang::En => format!("Could not resolve group '{}': {}", group_title, e),
                        });
                    }
                };
                match self.spo.get_group_members(site_url, target_gid).await {
                    Ok(members) if members.iter().any(|u| user_matches_identifier(u, user_identifier)) => {
                        ok(match lang {
                            Lang::Es => format!("Usuario '{}' confirmado en el grupo '{}'", user_identifier, group_title),
                            Lang::En => format!("User '{}' confirmed in group '{}'", user_identifier, group_title),
                        })
                    }
                    Ok(_) => fail(match lang {
                        Lang::Es => format!("Usuario '{}' no encontrado en el grupo '{}'", user_identifier, group_title),
                        Lang::En => format!("User '{}' not found in group '{}'", user_identifier, group_title),
                    }),
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::RemoveUserFromGroup {
                site_url,
                group_id,
                group_title,
                user_id,
                user_identifier,
                ..
            } => {
                let target_gid = match self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await
                {
                    Ok(gid) => gid,
                    Err(e) => {
                        return fail(match lang {
                            Lang::Es => format!("No se pudo resolver el grupo '{}': {}", group_title, e),
                            Lang::En => format!("Could not resolve group '{}': {}", group_title, e),
                        });
                    }
                };
                match self.spo.get_group_members(site_url, target_gid).await {
                    Ok(members) => {
                        let still_present = members.iter().any(|u| {
                            (*user_id == Some(u.id)) || user_matches_identifier(u, user_identifier)
                        });
                        if still_present {
                            fail(match lang {
                                Lang::Es => format!("Usuario '{}' sigue presente en el grupo '{}'", user_identifier, group_title),
                                Lang::En => format!("User '{}' is still present in group '{}'", user_identifier, group_title),
                            })
                        } else {
                            ok(match lang {
                                Lang::Es => format!("Baja confirmada: '{}' ya no pertenece a '{}'", user_identifier, group_title),
                                Lang::En => format!("Removal confirmed: '{}' is no longer in '{}'", user_identifier, group_title),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::CreateGroup {
                site_url,
                group_title,
                ..
            } => match self.spo.resolve_group(site_url, group_title).await {
                Ok(g) => ok(match lang {
                    Lang::Es => format!("Grupo '{}' confirmado en destino (Id {})", g.title, g.id),
                    Lang::En => format!("Group '{}' confirmed at target (Id {})", g.title, g.id),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::CreateRoleDefinition {
                site_url,
                role_name,
                base_permissions_high,
                base_permissions_low,
                ..
            } => match self.spo.get_role_definitions(site_url).await {
                Ok(defs) => match defs
                    .iter()
                    .find(|d| d.name.trim().eq_ignore_ascii_case(role_name.trim()))
                {
                    Some(found)
                        if found.base_permissions_high == *base_permissions_high
                            && found.base_permissions_low == *base_permissions_low =>
                    {
                        ok(match lang {
                            Lang::Es => format!(
                                "Nivel de permiso '{}' confirmado en destino (Id {}, High={}, Low={})",
                                found.name, found.id, found.base_permissions_high, found.base_permissions_low
                            ),
                            Lang::En => format!(
                                "Permission level '{}' confirmed at target (Id {}, High={}, Low={})",
                                found.name, found.id, found.base_permissions_high, found.base_permissions_low
                            ),
                        })
                    }
                    Some(found) => fail(match lang {
                        Lang::Es => format!(
                            "Nivel de permiso '{}' existe en destino con máscara diferente (esperado High={}, Low={}; actual High={}, Low={})",
                            found.name,
                            base_permissions_high,
                            base_permissions_low,
                            found.base_permissions_high,
                            found.base_permissions_low
                        ),
                        Lang::En => format!(
                            "Permission level '{}' exists at target with different mask (expected High={}, Low={}; got High={}, Low={})",
                            found.name,
                            base_permissions_high,
                            base_permissions_low,
                            found.base_permissions_high,
                            found.base_permissions_low
                        ),
                    }),
                    None => fail(match lang {
                        Lang::Es => format!(
                            "No se encontró el nivel de permiso '{}' en destino",
                            role_name
                        ),
                        Lang::En => format!(
                            "Permission level '{}' not found at target",
                            role_name
                        ),
                    }),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteGroup {
                site_url,
                group_id,
                group_title,
            } => match self.spo.get_site_groups(site_url).await {
                Ok(groups) if groups.iter().any(|g| g.id == *group_id) => fail(match lang {
                    Lang::Es => format!("El grupo '{}' (Id {}) aún existe en destino", group_title, group_id),
                    Lang::En => format!("Group '{}' (Id {}) still exists at target", group_title, group_id),
                }),
                Ok(_) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: grupo '{}' ya no existe", group_title),
                    Lang::En => format!("Deletion confirmed: group '{}' no longer exists", group_title),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::AssignSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = match self.spo.resolve_group(site_url, group_title).await {
                    Ok(g) => g,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                if grp
                    .permission_levels
                    .iter()
                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                {
                    ok(match lang {
                        Lang::Es => format!("Rol '{}' confirmado en grupo '{}' en el sitio", role_name, group_title),
                        Lang::En => format!("Role '{}' confirmed on group '{}' at site level", role_name, group_title),
                    })
                } else {
                    fail(match lang {
                        Lang::Es => format!(
                            "El grupo '{}' no muestra el rol '{}' en destino (roles actuales: {:?})",
                            group_title, role_name, grp.permission_levels
                        ),
                        Lang::En => format!(
                            "Group '{}' does not show role '{}' at target (current roles: {:?})",
                            group_title, role_name, grp.permission_levels
                        ),
                    })
                }
            }
            StagingOp::RemoveSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = match self.spo.resolve_group(site_url, group_title).await {
                    Ok(g) => g,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                let still_has_role = grp
                    .permission_levels
                    .iter()
                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()));
                if still_has_role {
                    fail(match lang {
                        Lang::Es => format!(
                            "El grupo '{}' aún conserva el rol '{}' en destino",
                            group_title, role_name
                        ),
                        Lang::En => format!(
                            "Group '{}' still has role '{}' at target",
                            group_title, role_name
                        ),
                    })
                } else {
                    ok(match lang {
                        Lang::Es => format!(
                            "Revocación confirmada: '{}' ya no tiene el rol '{}' en el sitio",
                            group_title, role_name
                        ),
                        Lang::En => format!(
                            "Revocation confirmed: '{}' no longer has site role '{}'",
                            group_title, role_name
                        ),
                    })
                }
            }
            StagingOp::CreateLibrary {
                site_url,
                library_title,
                ..
            } => match self.spo.get_document_libraries(site_url).await {
                Ok(libs) if libs.iter().any(|l| l.title.eq_ignore_ascii_case(library_title)) => {
                    ok(match lang {
                        Lang::Es => format!("Biblioteca '{}' confirmada en destino", library_title),
                        Lang::En => format!("Library '{}' confirmed at target", library_title),
                    })
                }
                Ok(_) => fail(match lang {
                    Lang::Es => format!("No se encontró la biblioteca '{}' en destino", library_title),
                    Lang::En => format!("Library '{}' not found at target", library_title),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteLibrary {
                site_url,
                library_id,
                library_title,
            } => match self.spo.get_document_libraries(site_url).await {
                Ok(libs) if libs.iter().any(|l| l.id.eq_ignore_ascii_case(library_id)) => {
                    fail(match lang {
                        Lang::Es => format!("La biblioteca '{}' ({}) aún existe en destino", library_title, library_id),
                        Lang::En => format!("Library '{}' ({}) still exists at target", library_title, library_id),
                    })
                }
                Ok(_) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: biblioteca '{}' no existe en destino", library_title),
                    Lang::En => format!("Deletion confirmed: library '{}' no longer exists at target", library_title),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::CreateFolder {
                site_url,
                library_title,
                relative_folder_path,
            } => match self
                .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                .await
            {
                Ok(srv_url) => match self.spo.folder_exists(site_url, &srv_url).await {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!("Carpeta '{}' confirmada en destino", srv_url),
                        Lang::En => format!("Folder '{}' confirmed at target", srv_url),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!("La carpeta '{}' no existe en destino", srv_url),
                        Lang::En => format!("Folder '{}' does not exist at target", srv_url),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteFolder {
                site_url,
                folder_server_relative_url,
            } => match self.spo.folder_exists(site_url, folder_server_relative_url).await {
                Ok(false) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: carpeta '{}' no existe", folder_server_relative_url),
                    Lang::En => format!("Deletion confirmed: folder '{}' removed", folder_server_relative_url),
                }),
                Ok(true) => fail(match lang {
                    Lang::Es => format!("La carpeta '{}' sigue existiendo en destino", folder_server_relative_url),
                    Lang::En => format!("Folder '{}' still exists at target", folder_server_relative_url),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteFile {
                site_url,
                file_server_relative_url,
            } => match self.spo.file_exists(site_url, file_server_relative_url).await {
                Ok(false) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: archivo '{}' no existe", file_server_relative_url),
                    Lang::En => format!("Deletion confirmed: file '{}' removed", file_server_relative_url),
                }),
                Ok(true) => fail(match lang {
                    Lang::Es => format!("El archivo '{}' sigue existiendo en destino", file_server_relative_url),
                    Lang::En => format!("File '{}' still exists at target", file_server_relative_url),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::ServerSideCopy {
                target_site_url,
                source_server_relative_url,
                target_folder_server_relative_url,
                is_folder,
                ..
            } => {
                let copied_dest = compute_copy_dest_path(
                    source_server_relative_url,
                    target_folder_server_relative_url,
                );
                let exists_res = if *is_folder {
                    self.spo.folder_exists(target_site_url, &copied_dest).await
                } else {
                    self.spo.file_exists(target_site_url, &copied_dest).await
                };
                match exists_res {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!("Elemento copiado verificado en '{}'", copied_dest),
                        Lang::En => format!("Copied item verified at '{}'", copied_dest),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!("No se encontró el elemento copiado en '{}'", copied_dest),
                        Lang::En => format!("Copied item not found at '{}'", copied_dest),
                    }),
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::BreakFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
                ..
            } => match self
                .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                .await
            {
                Ok(srv_url) => match self.spo.folder_has_unique_roles(site_url, &srv_url).await {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!("Herencia rota confirmada (HasUniqueRoleAssignments=true) en '{}'", srv_url),
                        Lang::En => format!("Broken inheritance confirmed (HasUniqueRoleAssignments=true) on '{}'", srv_url),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!("La carpeta '{}' sigue heredando permisos del padre", srv_url),
                        Lang::En => format!("Folder '{}' still inherits parent permissions", srv_url),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::ResetFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
            } => match self
                .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                .await
            {
                Ok(srv_url) => match self.spo.folder_has_unique_roles(site_url, &srv_url).await {
                    Ok(false) => ok(match lang {
                        Lang::Es => format!("Herencia restaurada confirmada (HasUniqueRoleAssignments=false) en '{}'", srv_url),
                        Lang::En => format!("Restored inheritance confirmed (HasUniqueRoleAssignments=false) on '{}'", srv_url),
                    }),
                    Ok(true) => fail(match lang {
                        Lang::Es => format!("La carpeta '{}' mantiene permisos únicos", srv_url),
                        Lang::En => format!("Folder '{}' still has unique permissions", srv_url),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::AssignFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } => {
                let srv_url = match self
                    .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                    .await
                {
                    Ok(u) => u,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_folder_role_assignments(site_url, &srv_url).await {
                    Ok(assignments) => {
                        let found = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if found {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Permiso '{}' para '{}' verificado en '{}'",
                                    role_name, principal_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' verified on '{}'",
                                    role_name, principal_name, srv_url
                                ),
                            })
                        } else {
                            fail(match lang {
                                Lang::Es => format!(
                                    "No se encontró el permiso '{}' para '{}' en '{}'",
                                    role_name, principal_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' not found on '{}'",
                                    role_name, principal_name, srv_url
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::RemoveFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } => {
                let srv_url = match self
                    .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                    .await
                {
                    Ok(u) => u,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_folder_role_assignments(site_url, &srv_url).await {
                    Ok(assignments) => {
                        let still_present = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if still_present {
                            fail(match lang {
                                Lang::Es => format!(
                                    "El permiso '{}' para '{}' sigue asignado en '{}'",
                                    role_name, principal_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' is still assigned on '{}'",
                                    role_name, principal_name, srv_url
                                ),
                            })
                        } else {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Revocación confirmada: '{}' ya no tiene '{}' en '{}'",
                                    principal_name, role_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Revocation confirmed: '{}' no longer has '{}' on '{}'",
                                    principal_name, role_name, srv_url
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::BreakLibraryInheritance {
                site_url,
                library_title,
                ..
            } => match self
                .resolve_library_cached(cache, site_url, library_title)
                .await
            {
                Ok(lib) => match self.spo.library_has_unique_roles(site_url, &lib.id).await {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!(
                            "Herencia rota confirmada (HasUniqueRoleAssignments=true) en biblioteca '{}'",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Broken inheritance confirmed (HasUniqueRoleAssignments=true) on library '{}'",
                            lib.title
                        ),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!(
                            "La biblioteca '{}' sigue heredando permisos del sitio",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Library '{}' still inherits site permissions",
                            lib.title
                        ),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::ResetLibraryInheritance {
                site_url,
                library_title,
            } => match self
                .resolve_library_cached(cache, site_url, library_title)
                .await
            {
                Ok(lib) => match self.spo.library_has_unique_roles(site_url, &lib.id).await {
                    Ok(false) => ok(match lang {
                        Lang::Es => format!(
                            "Herencia restaurada confirmada (HasUniqueRoleAssignments=false) en biblioteca '{}'",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Restored inheritance confirmed (HasUniqueRoleAssignments=false) on library '{}'",
                            lib.title
                        ),
                    }),
                    Ok(true) => fail(match lang {
                        Lang::Es => format!(
                            "La biblioteca '{}' mantiene permisos únicos",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Library '{}' still has unique permissions",
                            lib.title
                        ),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::AssignLibraryRole {
                site_url,
                library_title,
                principal_name,
                role_name,
                ..
            } => {
                let lib = match self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await
                {
                    Ok(l) => l,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_library_role_assignments(site_url, &lib.id).await {
                    Ok(assignments) => {
                        let found = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if found {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Permiso '{}' para '{}' verificado en biblioteca '{}'",
                                    role_name, principal_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' verified on library '{}'",
                                    role_name, principal_name, lib.title
                                ),
                            })
                        } else {
                            fail(match lang {
                                Lang::Es => format!(
                                    "No se encontró el permiso '{}' para '{}' en biblioteca '{}'",
                                    role_name, principal_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' not found on library '{}'",
                                    role_name, principal_name, lib.title
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::RemoveLibraryRole {
                site_url,
                library_title,
                principal_name,
                role_name,
                ..
            } => {
                let lib = match self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await
                {
                    Ok(l) => l,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_library_role_assignments(site_url, &lib.id).await {
                    Ok(assignments) => {
                        let still_present = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if still_present {
                            fail(match lang {
                                Lang::Es => format!(
                                    "El permiso '{}' para '{}' sigue asignado en biblioteca '{}'",
                                    role_name, principal_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' is still assigned on library '{}'",
                                    role_name, principal_name, lib.title
                                ),
                            })
                        } else {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Revocación confirmada: '{}' ya no tiene '{}' en biblioteca '{}'",
                                    principal_name, role_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Revocation confirmed: '{}' no longer has '{}' on library '{}'",
                                    principal_name, role_name, lib.title
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::SetSiteOfflineSync {
                site_url,
                site_title,
                exclude_from_offline_client,
            } => match self.spo.get_web_offline_sync(site_url).await {
                Ok((_, actual)) if actual == *exclude_from_offline_client => ok(match lang {
                    Lang::Es => format!("Sitio '{}': ExcludeFromOfflineClient={} verificado", site_title, actual),
                    Lang::En => format!("Site '{}': ExcludeFromOfflineClient={} verified", site_title, actual),
                }),
                Ok((_, actual)) => fail(match lang {
                    Lang::Es => format!(
                        "Sitio '{}': se esperaba ExcludeFromOfflineClient={}, pero es {}",
                        site_title, exclude_from_offline_client, actual
                    ),
                    Lang::En => format!(
                        "Site '{}': expected ExcludeFromOfflineClient={}, got {}",
                        site_title, exclude_from_offline_client, actual
                    ),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::SetSiteMembersCanShare {
                site_url,
                site_title,
                members_can_share,
            } => match self.spo.get_web_members_can_share(site_url).await {
                Ok((_, actual)) if actual == *members_can_share => ok(match lang {
                    Lang::Es => format!("Sitio '{}': MembersCanShare={} verificado", site_title, actual),
                    Lang::En => format!("Site '{}': MembersCanShare={} verified", site_title, actual),
                }),
                Ok((_, actual)) => fail(match lang {
                    Lang::Es => format!(
                        "Sitio '{}': se esperaba MembersCanShare={}, pero es {}",
                        site_title, members_can_share, actual
                    ),
                    Lang::En => format!(
                        "Site '{}': expected MembersCanShare={}, got {}",
                        site_title, members_can_share, actual
                    ),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::SetLibraryOfflineSync {
                site_url,
                library_id,
                library_title,
                exclude_from_offline_client,
                ..
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    match self
                        .resolve_library_cached(cache, site_url, library_title)
                        .await
                    {
                        Ok(lib) => lib.id,
                        Err(e) => return fail(e.to_string()),
                    }
                } else {
                    library_id.clone()
                };
                match self
                    .spo
                    .get_library_offline_sync(site_url, &resolved_lib_id)
                    .await
                {
                    Ok(actual) if actual == *exclude_from_offline_client => ok(match lang {
                        Lang::Es => format!(
                            "Biblioteca '{}': ExcludeFromOfflineClient={} verificado",
                            library_title, actual
                        ),
                        Lang::En => format!(
                            "Library '{}': ExcludeFromOfflineClient={} verified",
                            library_title, actual
                        ),
                    }),
                    Ok(actual) => fail(match lang {
                        Lang::Es => format!(
                            "Biblioteca '{}': se esperaba ExcludeFromOfflineClient={}, pero es {}",
                            library_title, exclude_from_offline_client, actual
                        ),
                        Lang::En => format!(
                            "Library '{}': expected ExcludeFromOfflineClient={}, got {}",
                            library_title, exclude_from_offline_client, actual
                        ),
                    }),
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::SetLibraryOneDriveShortcuts {
                site_url,
                library_id,
                library_title,
                hide_shortcut_button,
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    match self
                        .resolve_library_cached(cache, site_url, library_title)
                        .await
                    {
                        Ok(lib) => lib.id,
                        Err(e) => return fail(e.to_string()),
                    }
                } else {
                    library_id.clone()
                };
                match self
                    .spo
                    .get_library_views(site_url, &resolved_lib_id)
                    .await
                {
                    Ok(views) => {
                        let all_match = views.iter().all(|v| {
                            SpoClient::view_formatter_hides_shortcut(v.custom_formatter.as_deref())
                                == *hide_shortcut_button
                        });
                        if all_match {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Biblioteca '{}': accesos directos OneDrive (ocultos={}) verificados en {} vista(s)",
                                    library_title, hide_shortcut_button, views.len()
                                ),
                                Lang::En => format!(
                                    "Library '{}': OneDrive shortcuts (hidden={}) verified across {} view(s)",
                                    library_title, hide_shortcut_button, views.len()
                                ),
                            })
                        } else {
                            fail(match lang {
                                Lang::Es => format!(
                                    "Biblioteca '{}': algunas vistas no reflejan hide_shortcut_button={}",
                                    library_title, hide_shortcut_button
                                ),
                                Lang::En => format!(
                                    "Library '{}': some views do not reflect hide_shortcut_button={}",
                                    library_title, hide_shortcut_button
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::SetSiteAdmin {
                site_url,
                user_identifier,
                is_site_admin,
                ..
            } => match self.spo.get_site_collection_admins(site_url).await {
                Ok(admins) => {
                    let is_present = admins
                        .iter()
                        .any(|u| user_matches_identifier(u, user_identifier));
                    if is_present == *is_site_admin {
                        ok(match (lang, *is_site_admin) {
                            (Lang::Es, true) => format!(
                                "Admin de colección '{}' confirmado en destino",
                                user_identifier
                            ),
                            (Lang::En, true) => format!(
                                "Site Collection Admin '{}' confirmed at target",
                                user_identifier
                            ),
                            (Lang::Es, false) => format!(
                                "Baja de Admin de colección '{}' confirmada en destino",
                                user_identifier
                            ),
                            (Lang::En, false) => format!(
                                "Removal of Site Collection Admin '{}' confirmed at target",
                                user_identifier
                            ),
                        })
                    } else {
                        fail(match (lang, *is_site_admin) {
                            (Lang::Es, true) => format!(
                                "'{}' no aparece como Admin de colección en destino",
                                user_identifier
                            ),
                            (Lang::En, true) => format!(
                                "'{}' is not listed as Site Collection Admin at target",
                                user_identifier
                            ),
                            (Lang::Es, false) => format!(
                                "'{}' sigue siendo Admin de colección en destino",
                                user_identifier
                            ),
                            (Lang::En, false) => format!(
                                "'{}' is still a Site Collection Admin at target",
                                user_identifier
                            ),
                        })
                    }
                }
                Err(e) => fail(e.to_string()),
            },
        }
    }
}

pub(crate) fn user_matches_identifier(user: &SpoUser, ident: &str) -> bool {
    let clean = ident.trim();
    if clean.is_empty() {
        return false;
    }
    let clean_suffix = clean.split('|').next_back().unwrap_or(clean);
    let user_login_suffix = user
        .login_name
        .split('|')
        .next_back()
        .unwrap_or(&user.login_name);
    user.clean_identifier().eq_ignore_ascii_case(clean)
        || user.email.eq_ignore_ascii_case(clean)
        || user
            .upn
            .as_deref()
            .map(|u| u.eq_ignore_ascii_case(clean))
            .unwrap_or(false)
        || user.login_name.eq_ignore_ascii_case(clean)
        || user_login_suffix.eq_ignore_ascii_case(clean_suffix)
}

pub(crate) fn role_matches(
    actual: &str,
    requested: &str,
    resolved_def_name: Option<&str>,
) -> bool {
    let a = actual.trim();
    let r = requested.trim();
    if a.eq_ignore_ascii_case(r) {
        return true;
    }
    if let Some(def_name) = resolved_def_name {
        if a.eq_ignore_ascii_case(def_name.trim()) {
            return true;
        }
    }
    match (
        SpoClient::role_name_to_kind(a),
        SpoClient::role_name_to_kind(r),
    ) {
        (Some(ka), Some(kr)) => ka == kr,
        _ => false,
    }
}

pub(crate) fn principal_matches(entry: &FolderPermissionEntry, principal_name: &str) -> bool {
    let clean = principal_name.trim();
    if clean.is_empty() {
        return false;
    }
    let clean_suffix = clean.split('|').next_back().unwrap_or(clean);
    let entry_login_suffix = entry
        .principal_login_name
        .split('|')
        .next_back()
        .unwrap_or(&entry.principal_login_name);
    entry.principal_title.eq_ignore_ascii_case(clean)
        || entry.principal_login_name.eq_ignore_ascii_case(clean)
        || entry_login_suffix.eq_ignore_ascii_case(clean_suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_staging_queue_neutralization() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AddUserToGroup {
            site_url: site.to_string(),
            group_id: 7,
            group_title: "Owners".to_string(),
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.user_group_staging_state(site, 7, "ana@contoso.com"), Some(true));

        // Now push the opposite operation (Remove) for the same user & group -> should neutralize
        q.push(StagingOp::RemoveUserFromGroup {
            site_url: site.to_string(),
            group_id: 7,
            group_title: "Owners".to_string(),
            user_id: None,
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert!(q.is_empty());
        assert_eq!(q.user_group_staging_state(site, 7, "ana@contoso.com"), None);
    }

    #[test]
    fn test_staging_queue_unresolved_group_neutralization_uses_group_title() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AddUserToGroup {
            site_url: site.to_string(),
            group_id: 0,
            group_title: "01-RO".to_string(),
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });

        // Different unresolved group (group_id: 0, different title) must NOT neutralize
        q.push(StagingOp::RemoveUserFromGroup {
            site_url: site.to_string(),
            group_id: 0,
            group_title: "01-RW".to_string(),
            user_id: None,
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert_eq!(q.len(), 2);

        // Matching unresolved group (case-insensitive group_title) DOES neutralize
        q.push(StagingOp::RemoveUserFromGroup {
            site_url: site.to_string(),
            group_id: 0,
            group_title: "01-ro".to_string(),
            user_id: None,
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn test_staging_queue_offline_sync_neutralization() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";
        let lib_id = "11111111-2222-3333-4444-555555555555";

        q.push(StagingOp::SetSiteOfflineSync {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            exclude_from_offline_client: true,
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.site_sync_staging_state(site), Some(true));

        // Duplicate toggle in same direction (even with trailing slash / different title) should not duplicate
        q.push(StagingOp::SetSiteOfflineSync {
            site_url: format!("{}/", site),
            site_title: "Test Site".to_string(),
            exclude_from_offline_client: true,
        });
        assert_eq!(q.len(), 1);

        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        assert_eq!(q.len(), 2);
        assert_eq!(q.library_sync_staging_state(site, lib_id), Some(true));
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), None);
        assert!(q.build_summary().contains("2 cambio(s) sync SharePoint"));

        // OneDrive shortcut op on the same library is tracked independently
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            hide_shortcut_button: true,
        });
        assert_eq!(q.len(), 3);
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), Some(true));
        assert!(q.build_summary().contains("1 cambio(s) accesos OneDrive"));

        // Opposite site toggle neutralizes the pending site op
        q.push(StagingOp::SetSiteOfflineSync {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            exclude_from_offline_client: false,
        });
        assert_eq!(q.len(), 2);
        assert_eq!(q.site_sync_staging_state(site), None);

        // Opposite library sync toggle neutralizes only the sync op, leaving the shortcut op
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            exclude_from_offline_client: false,
            apply_view_formatting: false,
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.library_sync_staging_state(site, lib_id), None);
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), Some(true));

        // Opposite shortcut toggle neutralizes the shortcut op
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            hide_shortcut_button: false,
        });
        assert!(q.is_empty());
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), None);
    }

    #[test]
    fn test_staging_queue_members_can_share_neutralization_and_serde() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        let op_disable = StagingOp::SetSiteMembersCanShare {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            members_can_share: false,
        };
        q.push(op_disable.clone());
        assert_eq!(q.len(), 1);
        assert_eq!(q.site_sharing_staging_state(site), Some(false));
        assert!(q.build_summary().contains("1 cambio(s) compartir"));

        // Duplicate toggle with trailing slash does not duplicate
        q.push(StagingOp::SetSiteMembersCanShare {
            site_url: format!("{}/", site),
            site_title: "Test Site".to_string(),
            members_can_share: false,
        });
        assert_eq!(q.len(), 1);

        // Opposite toggle neutralizes the pending op
        q.push(StagingOp::SetSiteMembersCanShare {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            members_can_share: true,
        });
        assert_eq!(q.len(), 0);
        assert_eq!(q.site_sharing_staging_state(site), None);

        // Serde roundtrip for StagingOp & ReversePayload
        let op_json = serde_json::to_string(&op_disable).unwrap();
        let op_back: StagingOp = serde_json::from_str(&op_json).unwrap();
        assert_eq!(op_back, op_disable);

        let rev = ReversePayload::RestoreSiteMembersCanShare {
            site_url: site.to_string(),
            previous_members_can_share: true,
        };
        let rev_json = serde_json::to_string(&rev).unwrap();
        let rev_back: ReversePayload = serde_json::from_str(&rev_json).unwrap();
        match rev_back {
            ReversePayload::RestoreSiteMembersCanShare {
                site_url,
                previous_members_can_share,
            } => {
                assert_eq!(site_url, site);
                assert!(previous_members_can_share);
            }
            other => panic!("unexpected variant: {:?}", other),
        }
    }

    #[test]
    fn test_staging_queue_library_sync_and_shortcuts_with_empty_library_id() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Destino";

        // Two newly created libraries with empty library_id must stay separate by library_title
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Planos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Contratos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Planos".to_string(),
            hide_shortcut_button: true,
        });
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Contratos".to_string(),
            hide_shortcut_button: true,
        });
        assert_eq!(q.len(), 4);

        // Opposing toggle for "Planos" (case-insensitive) neutralizes only "Planos"
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "planos".to_string(),
            exclude_from_offline_client: false,
            apply_view_formatting: false,
        });
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "PLANOS".to_string(),
            hide_shortcut_button: false,
        });
        assert_eq!(q.len(), 2);
        assert!(q.ops.iter().all(|op| matches!(
            op,
            StagingOp::SetLibraryOfflineSync { library_title, .. }
            | StagingOp::SetLibraryOneDriveShortcuts { library_title, .. }
            if library_title == "Contratos"
        )));
    }

    #[test]
    fn test_staging_queue_destructive_ops_counting_and_summary() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Destino";
        assert!(!q.has_destructive_ops());
        assert_eq!(q.destructive_ops_count(), 0);

        q.push(StagingOp::DeleteLibrary {
            site_url: site.to_string(),
            library_id: "1111".to_string(),
            library_title: "Planos".to_string(),
        });
        q.push(StagingOp::DeleteFolder {
            site_url: site.to_string(),
            folder_server_relative_url: "/sites/Destino/Shared Documents/Vieja".to_string(),
        });
        q.push(StagingOp::DeleteFile {
            site_url: site.to_string(),
            file_server_relative_url: "/sites/Destino/Shared Documents/old.docx".to_string(),
        });
        q.push(StagingOp::DeleteGroup {
            site_url: site.to_string(),
            group_id: 42,
            group_title: "GrupoViejo".to_string(),
        });
        q.push(StagingOp::CreateLibrary {
            site_url: site.to_string(),
            library_title: "Nueva".to_string(),
            description: String::new(),
        });

        assert!(q.has_destructive_ops());
        assert_eq!(q.destructive_ops_count(), 4);
        assert!(q
            .build_summary()
            .contains("-4 eliminación(es) DESTRUCTIVA(S)"));
    }

    #[test]
    fn test_staging_queue_folder_role_neutralization_and_summary() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AssignFolderRole {
            site_url: site.to_string(),
            library_title: "Documents".to_string(),
            relative_folder_path: "01_Dir/Sub".to_string(),
            principal_name: "Site Members".to_string(),
            principal_type: "SharePointGroup".to_string(),
            role_name: "Read".to_string(),
            create_group_if_missing: false,
        });
        assert_eq!(q.len(), 1);

        // Opposite RemoveFolderRole cancels out the pending AssignFolderRole
        q.push(StagingOp::RemoveFolderRole {
            site_url: site.to_string(),
            library_title: "Documents".to_string(),
            relative_folder_path: "/01_Dir/Sub/".to_string(),
            principal_name: "site members".to_string(),
            principal_type: "SharePointGroup".to_string(),
            role_name: "read".to_string(),
        });
        assert!(q.is_empty());

        // ResetFolderInheritance counts under permissions in summary
        q.push(StagingOp::ResetFolderInheritance {
            site_url: site.to_string(),
            library_title: "Documents".to_string(),
            relative_folder_path: "01_Dir/Sub".to_string(),
        });
        assert_eq!(q.len(), 1);
        assert!(q.build_summary().contains("1 permiso(s)"));
    }

    #[test]
    fn test_staging_queue_site_role_neutralization() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AssignSiteRole {
            site_url: site.to_string(),
            group_title: "Custom Group".to_string(),
            role_name: "Editar".to_string(),
        });
        assert_eq!(
            q.site_role_staging_state(site, "custom group", "editar"),
            Some(true)
        );
        assert_eq!(q.count_site_role_ops_for_group(site, "Custom Group"), 1);
        assert!(q.build_summary().contains("1 permiso(s)"));

        // Opposite RemoveSiteRole cancels out AssignSiteRole
        q.push(StagingOp::RemoveSiteRole {
            site_url: format!("{}/", site),
            group_title: "custom group".to_string(),
            role_name: "editar".to_string(),
        });
        assert!(q.is_empty());
        assert_eq!(q.site_role_staging_state(site, "Custom Group", "Editar"), None);
        assert_eq!(q.count_site_role_ops_for_group(site, "Custom Group"), 0);

        // Queueing RemoveSiteRole alone sets state to Some(false) and is cancelled by AssignSiteRole
        q.push(StagingOp::RemoveSiteRole {
            site_url: site.to_string(),
            group_title: "Custom Group".to_string(),
            role_name: "Leer".to_string(),
        });
        assert_eq!(
            q.site_role_staging_state(site, "Custom Group", "Leer"),
            Some(false)
        );
        assert_eq!(q.count_site_role_ops_for_group(site, "Custom Group"), 1);
        assert!(q.build_summary_for(crate::i18n::Lang::En).contains("1 permission(s)"));

        q.push(StagingOp::AssignSiteRole {
            site_url: site.to_string(),
            group_title: "Custom Group".to_string(),
            role_name: "Leer".to_string(),
        });
        assert!(q.is_empty());
    }

    #[test]
    fn test_verification_matching_helpers() {
        let user = SpoUser {
            id: 11,
            title: "Ana Perez".to_string(),
            email: "ana.perez@contoso.com".to_string(),
            login_name: "i:0#.f|membership|ana.perez@contoso.com".to_string(),
            upn: Some("ana.perez@contoso.com".to_string()),
            is_site_admin: false,
            principal_type: 1,
        };
        assert!(user_matches_identifier(&user, "ana.perez@contoso.com"));
        assert!(user_matches_identifier(
            &user,
            "i:0#.f|membership|ANA.PEREZ@contoso.com"
        ));
        assert!(!user_matches_identifier(&user, "otro@contoso.com"));

        assert!(role_matches("Lectura", "Read", Some("Lectura")));
        assert!(role_matches("Editar", "Edit", None));
        assert!(role_matches("Control total", "Full Control", None));
        assert!(!role_matches("Lectura", "Edit", None));

        let entry = FolderPermissionEntry {
            principal_id: 9,
            principal_title: "Equipo Obra".to_string(),
            principal_login_name: "c:0o.c|federateddirectoryclaimprovider|abc".to_string(),
            principal_type: "SharePointGroup".to_string(),
            roles: vec!["Lectura".to_string()],
        };
        assert!(principal_matches(&entry, "equipo obra"));
        assert!(principal_matches(&entry, "abc"));
        assert!(!principal_matches(&entry, "Otro Grupo"));
    }

    #[test]
    fn test_library_permission_ops_summary_and_reverse_roundtrip() {
        let mut q = StagingQueue::new();
        q.push(StagingOp::ResetLibraryInheritance {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
        });
        q.push(StagingOp::BreakLibraryInheritance {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
            copy_parent_roles: false,
            clear_subscopes: true,
        });
        q.push(StagingOp::AssignLibraryRole {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
            principal_name: "Propietarios TGT".to_string(),
            principal_type: "SharePointGroup".to_string(),
            role_name: "Full Control".to_string(),
            create_group_if_missing: true,
        });
        q.push(StagingOp::RemoveLibraryRole {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
            principal_name: "admin@contoso.com".to_string(),
            principal_type: "User".to_string(),
            role_name: "Full Control".to_string(),
        });
        let summary = q.build_summary_for(Lang::En);
        assert!(summary.contains("4 perm"), "unexpected summary: {summary}");

        let rev = ReversePayload::RestoreLibraryUniqueRoles {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_id: "12345678-1234-1234-1234-1234567890ab".to_string(),
            had_unique_roles_before: true,
            previous_assignments: vec![],
        };
        let json = serde_json::to_string(&rev).unwrap();
        let back: ReversePayload = serde_json::from_str(&json).unwrap();
        assert!(matches!(back, ReversePayload::RestoreLibraryUniqueRoles { .. }));
    }

    #[test]
    fn test_tx_lookup_cache_invalidation() {
        let mut cache = TxLookupCache::default();
        let site = "https://contoso.sharepoint.com/sites/Tgt/";
        let sk = TxLookupCache::site_key(site);
        assert_eq!(sk, "https://contoso.sharepoint.com/sites/tgt");

        let lib = SpoLibrary {
            id: "lib-1".to_string(),
            title: "Documentos".to_string(),
            server_relative_url: "/sites/tgt/Shared Documents".to_string(),
            item_count: 0,
            is_default_documents: true,
            exclude_from_offline_client: false,
            views_total: 1,
            views_hiding_shortcut: 0,
            views_hiding_sync: 0,
            shortcut_button_hidden: false,
        };
        cache.insert_library(site, "Documentos", &lib);
        assert!(cache.libraries.contains_key(&(sk.clone(), "documentos".to_string())));

        cache.confirmed_folders.insert(
            (sk.clone(), "documentos".to_string(), "01. a".to_string()),
            "/sites/tgt/Shared Documents/01. A".to_string(),
        );
        cache.confirmed_folders.insert(
            (sk.clone(), "documentos".to_string(), "01. a/sub".to_string()),
            "/sites/tgt/Shared Documents/01. A/Sub".to_string(),
        );
        cache.confirmed_folders.insert(
            (sk.clone(), "documentos".to_string(), "02. b".to_string()),
            "/sites/tgt/Shared Documents/02. B".to_string(),
        );

        // Deleting folder 01. A removes it and its child, keeping sibling 02. B
        cache.invalidate_folder_tree(site, "/sites/tgt/Shared Documents/01. A");
        assert_eq!(cache.confirmed_folders.len(), 1);
        assert!(cache
            .confirmed_folders
            .contains_key(&(sk.clone(), "documentos".to_string(), "02. b".to_string())));

        // Deleting library clears both library entry and remaining confirmed_folders
        cache.invalidate_library(site, "Documentos");
        assert!(!cache.libraries.contains_key(&(sk.clone(), "documentos".to_string())));
        assert!(cache.confirmed_folders.is_empty());

        let grp = SpoGroup {
            id: 42,
            title: "Equipo".to_string(),
            description: String::new(),
            owner_title: "Owner".to_string(),
            kind: crate::models::GroupKind::Custom,
            permission_levels: vec![],
        };
        cache.insert_group(site, &grp);
        assert!(cache.groups.contains_key(&(sk.clone(), "equipo".to_string())));
        cache.invalidate_group(site, "Equipo");
        assert!(cache.groups.is_empty());

        cache.role_defs.insert(
            (sk.clone(), "read".to_string()),
            SpoRoleDefinition {
                id: 1,
                name: "Read".to_string(),
                description: String::new(),
                order: 0,
                role_type_kind: 2,
                hidden: false,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
        );
        cache.invalidate_role_defs_for_site(site);
        assert!(cache.role_defs.is_empty());
    }

    #[test]
    fn test_set_site_admin_staging_neutralization() {
        let mut q = StagingQueue::new();
        q.push(StagingOp::SetSiteAdmin {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        // Duplicate is ignored
        q.push(StagingOp::SetSiteAdmin {
            site_url: "https://contoso.sharepoint.com/sites/Tgt/".to_string(),
            user_identifier: "ALICE@CONTOSO.COM".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        assert_eq!(q.len(), 1);

        // Opposite neutralizes
        q.push(StagingOp::SetSiteAdmin {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: false,
        });
        assert!(q.is_empty());
    }

    #[test]
    fn test_sca_staging_visual_feedback_helpers() {
        let site = "https://contoso.sharepoint.com/sites/Tgt";
        let mut q = StagingQueue::new();
        q.push(StagingOp::SetSiteAdmin {
            site_url: format!("{}/", site),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        q.push(StagingOp::SetSiteAdmin {
            site_url: site.to_string(),
            user_identifier: "bob@contoso.com".to_string(),
            user_display_name: "Bob".to_string(),
            is_site_admin: false,
        });

        // Additions & states appear for SITE_COLLECTION_ADMINS_GROUP_ID
        let adds = q.pending_additions_for_group(site, SITE_COLLECTION_ADMINS_GROUP_ID);
        assert_eq!(adds, vec![("Alice".to_string(), "alice@contoso.com".to_string())]);
        assert_eq!(
            q.user_group_staging_state(site, SITE_COLLECTION_ADMINS_GROUP_ID, "ALICE@contoso.com"),
            Some(true)
        );
        assert_eq!(
            q.user_group_staging_state(site, SITE_COLLECTION_ADMINS_GROUP_ID, "bob@contoso.com"),
            Some(false)
        );
        assert_eq!(q.count_for_group(site, SITE_COLLECTION_ADMINS_GROUP_ID), 2);

        // Must not leak into regular group IDs or i64::MIN
        assert!(q.pending_additions_for_group(site, 5).is_empty());
        assert!(q.pending_additions_for_group(site, i64::MIN).is_empty());
        assert_eq!(q.user_group_staging_state(site, 5, "alice@contoso.com"), None);
        assert_eq!(q.count_for_group(site, 5), 0);
        assert_eq!(q.count_for_group(site, i64::MIN), 0);
    }

    #[test]
    fn test_preflight_permission_requirements_and_evaluation() {
        let site_url = "https://contoso.sharepoint.com/sites/Tgt";
        let actor = "op@contoso.com";

        let owner_only = SpoSite {
            title: "Tgt".to_string(),
            url: site_url.to_string(),
            description: None,
            role: crate::models::SiteRole::Owner,
            is_site_admin: false,
        };
        let site_admin = SpoSite {
            title: "Tgt".to_string(),
            url: site_url.to_string(),
            description: None,
            role: crate::models::SiteRole::SiteAdmin,
            is_site_admin: true,
        };

        // 1. Member-only queue requires neither
        let mut q_members = StagingQueue::new();
        q_members.push(StagingOp::AddUserToGroup {
            site_url: site_url.to_string(),
            group_id: 5,
            group_title: "Members".to_string(),
            user_identifier: "u@contoso.com".to_string(),
            user_display_name: "U".to_string(),
        });
        let reqs_m = queue_permission_requirements(&q_members);
        assert!(!reqs_m.requires_site_admin);
        assert!(!reqs_m.requires_manage_permissions);
        assert!(evaluate_preflight_access(reqs_m, None, site_url, actor, Lang::Es).is_ok());

        // 2. Destructive / group / library queue requires manage_permissions only
        let mut q_admin_ops = StagingQueue::new();
        q_admin_ops.push(StagingOp::DeleteGroup {
            site_url: site_url.to_string(),
            group_id: 10,
            group_title: "Custom".to_string(),
        });
        let reqs_a = queue_permission_requirements(&q_admin_ops);
        assert!(!reqs_a.requires_site_admin);
        assert!(reqs_a.requires_manage_permissions);
        assert!(evaluate_preflight_access(reqs_a, None, site_url, actor, Lang::Es).is_err());
        let reqs_a2 = queue_permission_requirements(&q_admin_ops);
        assert!(evaluate_preflight_access(reqs_a2, Some(&owner_only), site_url, actor, Lang::Es).is_ok());

        // 3. Queue with SetSiteAdmin requires IsSiteAdmin=true
        let mut q_sca = StagingQueue::new();
        q_sca.push(StagingOp::SetSiteAdmin {
            site_url: site_url.to_string(),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        let reqs_s = queue_permission_requirements(&q_sca);
        assert!(reqs_s.requires_site_admin);
        assert!(reqs_s.requires_manage_permissions);
        assert!(evaluate_preflight_access(reqs_s, None, site_url, actor, Lang::Es).is_err());
        let reqs_s2 = queue_permission_requirements(&q_sca);
        assert!(evaluate_preflight_access(reqs_s2, Some(&owner_only), site_url, actor, Lang::En).is_err());
        let reqs_s3 = queue_permission_requirements(&q_sca);
        assert!(evaluate_preflight_access(reqs_s3, Some(&site_admin), site_url, actor, Lang::Es).is_ok());
    }
}
