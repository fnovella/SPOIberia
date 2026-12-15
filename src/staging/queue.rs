use super::*;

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
            StagingOp::CreateRoleDefinition {
                site_url,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                self.ops.retain(|existing| {
                    !matches!(
                        existing,
                        StagingOp::CreateRoleDefinition {
                            site_url: s,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && r.trim().eq_ignore_ascii_case(role_name.trim())
                    )
                });
            }
            StagingOp::UpdateRoleDefinition {
                site_url,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                self.ops.retain(|existing| {
                    !matches!(
                        existing,
                        StagingOp::UpdateRoleDefinition {
                            site_url: s,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && r.trim().eq_ignore_ascii_case(role_name.trim())
                    )
                });
            }
            StagingOp::DeleteRoleDefinition {
                site_url,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::CreateRoleDefinition {
                            site_url: s,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && r.trim().eq_ignore_ascii_case(role_name.trim())
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
                self.ops.retain(|existing| {
                    !matches!(
                        existing,
                        StagingOp::DeleteRoleDefinition {
                            site_url: s,
                            role_name: r,
                            ..
                        } | StagingOp::UpdateRoleDefinition {
                            site_url: s,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && r.trim().eq_ignore_ascii_case(role_name.trim())
                    )
                });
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
            StagingOp::CopyHomePage {
                target_site_url, ..
            } => {
                let target_site = target_site_url.trim_end_matches('/');
                self.ops.retain(|existing| {
                    !matches!(
                        existing,
                        StagingOp::CopyHomePage {
                            target_site_url: t,
                            ..
                        } if t.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                    )
                });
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
            StagingOp::AssignLibraryRole {
                site_url,
                library_title,
                principal_name,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::RemoveLibraryRole {
                            site_url: s,
                            library_title: l,
                            principal_name: pr,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && l.eq_ignore_ascii_case(library_title)
                            && pr.eq_ignore_ascii_case(principal_name)
                            && r.eq_ignore_ascii_case(role_name)
                    )
                }) {
                    self.ops.remove(pos);
                    return;
                }
            }
            StagingOp::RemoveLibraryRole {
                site_url,
                library_title,
                principal_name,
                role_name,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if let Some(pos) = self.ops.iter().position(|existing| {
                    matches!(
                        existing,
                        StagingOp::AssignLibraryRole {
                            site_url: s,
                            library_title: l,
                            principal_name: pr,
                            role_name: r,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site)
                            && l.eq_ignore_ascii_case(library_title)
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
                            && crate::api::spo_folders::role_names_equivalent(r, role_name)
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
                            && crate::api::spo_folders::role_names_equivalent(r, role_name)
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
            StagingOp::DeleteGroup {
                site_url,
                group_id,
                ..
            } => {
                let target_site = site_url.trim_end_matches('/');
                if self.ops.iter().any(|existing| {
                    matches!(
                        existing,
                        StagingOp::DeleteGroup {
                            site_url: s,
                            group_id: g,
                            ..
                        } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site) && *g == *group_id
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

    /// Return `true` if a `StagingOp::DeleteGroup` is queued for `(site_url, group_id)`.
    pub fn has_pending_group_delete(&self, site_url: &str, group_id: i64) -> bool {
        let target_site = site_url.trim_end_matches('/');
        self.ops.iter().any(|op| {
            matches!(
                op,
                StagingOp::DeleteGroup {
                    site_url: s,
                    group_id: g,
                    ..
                } if s.trim_end_matches('/').eq_ignore_ascii_case(target_site) && *g == group_id
            )
        })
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
                | StagingOp::CreateRoleDefinition { .. }
                | StagingOp::UpdateRoleDefinition { .. } => perms += 1,
                StagingOp::ServerSideCopy { .. } | StagingOp::CopyHomePage { .. } => copies += 1,
                StagingOp::SetSiteOfflineSync { .. } | StagingOp::SetLibraryOfflineSync { .. } => {
                    sync_changes += 1
                }
                StagingOp::SetLibraryOneDriveShortcuts { .. } => shortcut_changes += 1,
                StagingOp::SetSiteMembersCanShare { .. } => sharing_changes += 1,
                StagingOp::DeleteLibrary { .. }
                | StagingOp::DeleteFolder { .. }
                | StagingOp::DeleteFile { .. }
                | StagingOp::DeleteGroup { .. }
                | StagingOp::DeleteRoleDefinition { .. } => deletes += 1,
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
