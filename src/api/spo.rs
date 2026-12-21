use crate::api::graph::GraphClient;
use crate::api::{check_json_response, send_with_retry};
use crate::auth::AuthManager;
use crate::models::{
    DirectoryUser, GroupKind, GroupMemberRestrictionEntry, LibraryMemberRestrictionEntry,
    LibrarySyncStatus, SiteMembersLibraryRestrictionStatus, SiteRole, SiteSharingStatus,
    SiteSyncStatus, SpoGroup, SpoRoleDefinition, SpoSite, SpoUser, StagingOp,
};
use anyhow::{anyhow, Result};
use futures::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;

pub(crate) const SPO_JSON_ACCEPT: &str = "application/json;odata=nometadata";
pub(crate) const SPO_JSON_CONTENT: &str = "application/json;odata=nometadata";
pub(crate) const SPO_JSON_VERBOSE: &str = "application/json;odata=verbose";

#[derive(Clone)]
pub struct SpoClient {
    pub(crate) http: reqwest::Client,
    pub(crate) auth: AuthManager,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SpoValueList<T> {
    pub(crate) value: Vec<T>,
    #[serde(rename = "odata.nextLink", alias = "@odata.nextLink", default)]
    pub(crate) next_link: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WebRoleCheckResponse {
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "Url")]
    url: String,
    #[serde(rename = "Description")]
    description: Option<String>,
    #[serde(rename = "CurrentUser")]
    current_user: Option<WebCurrentUser>,
    #[serde(rename = "EffectiveBasePermissions")]
    effective_base_permissions: Option<BasePermissionsMask>,
    #[serde(rename = "AssociatedOwnerGroup")]
    associated_owner_group: Option<IdOnly>,
}

#[derive(Debug, Deserialize)]
struct WebCurrentUser {
    #[serde(rename = "Id")]
    id: Option<i64>,
    #[serde(rename = "IsSiteAdmin", default)]
    is_site_admin: bool,
}

#[derive(Debug, Deserialize)]
pub struct BasePermissionsMask {
    #[serde(rename = "High")]
    pub high: serde_json::Value,
    #[serde(rename = "Low")]
    pub low: serde_json::Value,
}

impl BasePermissionsMask {
    pub fn high_u64(&self) -> u64 {
        crate::api::json_val_to_u64(Some(&self.high))
    }

    pub fn low_u64(&self) -> u64 {
        crate::api::json_val_to_u64(Some(&self.low))
    }

    pub fn has_any(&self) -> bool {
        self.low_u64() != 0 || self.high_u64() != 0
    }

    /// SharePoint Site Collection Administrators have all high permission bits set (`0x7FFF_FFFF`).
    pub fn is_full_site_admin(&self) -> bool {
        let high_u64 = self.high_u64();
        (high_u64 & 0x7FFF_FFFF) == 0x7FFF_FFFF
    }

    /// Check SharePoint site ownership/permission management bits:
    /// `CreateGroups` (bit 25 -> `1 << 24`), `ManagePermissions` (bit 26 -> `1 << 25`),
    /// `ManageWeb` (bit 31 -> `1 << 30`), or `EnumeratePermissions` (`High` `1 << 30`).
    pub fn has_manage_permissions(&self) -> bool {
        let low_u64 = self.low_u64();
        let high_u64 = self.high_u64();
        let create_groups_bit: u64 = 1 << 24;      // PermissionKind.CreateGroups = 25
        let manage_permissions_bit: u64 = 1 << 25; // PermissionKind.ManagePermissions = 26
        let manage_web_bit: u64 = 1 << 30;         // PermissionKind.ManageWeb = 31
        let enumerate_perms_high: u64 = 1 << 30;   // PermissionKind.EnumeratePermissions = 63

        (low_u64 & manage_permissions_bit) != 0
            || (low_u64 & manage_web_bit) != 0
            || (low_u64 & create_groups_bit) != 0
            || (high_u64 & enumerate_perms_high) != 0
    }

    /// Decode key SharePoint `SP.PermissionKind` bits into human-readable permission names.
    pub fn decode_permissions(&self) -> Vec<String> {
        let low_u64 = self.low_u64();
        let high_u64 = self.high_u64();
        let mut perms = Vec::new();

        if self.is_full_site_admin() && (low_u64 & 0xFFFF_FFFF) == 0xFFFF_FFFF {
            perms.push("FullMask".to_string());
        }

        const LOW_BITS: &[(u32, &str)] = &[
            (0, "ViewListItems"),
            (1, "AddListItems"),
            (2, "EditListItems"),
            (3, "DeleteListItems"),
            (4, "ApproveItems"),
            (5, "OpenItems"),
            (6, "ViewVersions"),
            (7, "DeleteVersions"),
            (11, "ManageLists"),
            (12, "ViewFormPages"),
            (16, "Open"),
            (17, "ViewPages"),
            (18, "AddAndCustomizePages"),
            (22, "BrowseDirectories"),
            (24, "CreateGroups"),
            (25, "ManagePermissions"),
            (27, "BrowseUserInfo"),
            (30, "ManageWeb"),
        ];

        for &(bit, name) in LOW_BITS {
            if (low_u64 & (1u64 << bit)) != 0 {
                perms.push(name.to_string());
            }
        }

        if (high_u64 & (1u64 << 30)) != 0 {
            perms.push("EnumeratePermissions".to_string());
        }

        perms
    }

    /// Summarize the effective permission mask into a standard SharePoint access level label.
    pub fn summary_level(&self, is_site_admin: bool) -> String {
        if is_site_admin {
            return "Full Control (Site Collection Admin)".to_string();
        }
        let low_u64 = self.low_u64();
        let has_bit = |bit: u32| (low_u64 & (1u64 << bit)) != 0;

        if self.is_full_site_admin() || has_bit(30) || has_bit(25) {
            "Full Control".to_string()
        } else if has_bit(11) && has_bit(2) {
            "Edit".to_string()
        } else if has_bit(1) && has_bit(2) {
            "Contribute".to_string()
        } else if has_bit(0) {
            "Read".to_string()
        } else if self.has_any() {
            "Limited Access".to_string()
        } else {
            "None".to_string()
        }
    }
}

#[derive(Debug, Deserialize)]
struct WebAssociatedGroupsResponse {
    #[serde(rename = "AssociatedOwnerGroup")]
    associated_owner_group: Option<IdOnly>,
    #[serde(rename = "AssociatedMemberGroup")]
    associated_member_group: Option<IdOnly>,
    #[serde(rename = "AssociatedVisitorGroup")]
    associated_visitor_group: Option<IdOnly>,
}

#[derive(Debug, Deserialize)]
struct RawSiteGroupId {
    #[serde(rename = "GroupId")]
    group_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IdOnly {
    #[serde(rename = "Id")]
    id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct RawSpoGroup {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "Description")]
    description: Option<String>,
    #[serde(rename = "OwnerTitle")]
    owner_title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawRoleAssignment {
    #[serde(rename = "PrincipalId")]
    principal_id: i64,
    #[serde(rename = "RoleDefinitionBindings", default)]
    role_definition_bindings: Vec<RawRoleDefBinding>,
}

#[derive(Debug, Deserialize)]
struct RawRoleDefBinding {
    #[serde(rename = "Name")]
    name: String,
}

#[derive(Debug, Deserialize)]
struct RawSpoUser {
    #[serde(rename = "Id")]
    id: i64,
    #[serde(rename = "Title")]
    title: Option<String>,
    #[serde(rename = "Email")]
    email: Option<String>,
    #[serde(rename = "LoginName")]
    login_name: String,
    #[serde(rename = "UserPrincipalName")]
    upn: Option<String>,
    #[serde(rename = "IsSiteAdmin", default)]
    is_site_admin: bool,
    #[serde(rename = "PrincipalType", default)]
    principal_type: i32,
}

impl From<RawSpoUser> for SpoUser {
    fn from(u: RawSpoUser) -> Self {
        Self {
            id: u.id,
            title: u.title.unwrap_or_else(|| u.login_name.clone()),
            email: u.email.unwrap_or_default(),
            login_name: u.login_name,
            upn: u.upn,
            is_site_admin: u.is_site_admin,
            principal_type: u.principal_type,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawWebOfflineSync {
    #[serde(rename = "Title")]
    title: Option<String>,
    #[serde(rename = "ExcludeFromOfflineClient", default)]
    exclude_from_offline_client: bool,
    #[serde(rename = "MembersCanShare", default)]
    members_can_share: bool,
}

#[derive(Debug, Deserialize)]
struct RawSubWeb {
    #[serde(rename = "Url")]
    url: String,
    #[serde(rename = "Title")]
    title: Option<String>,
}

impl SpoClient {
    pub fn new(auth: AuthManager) -> Result<Self> {
        let http = crate::api::build_safe_http_client()?;
        Ok(Self { http, auth })
    }

    pub(crate) async fn token(&self, site_url: &str) -> Result<String> {
        self.auth.get_spo_token_for_url(site_url).await
    }

    /// Search SharePoint sites via `/_api/search/query`.
    pub async fn search_sites(
        &self,
        root_site_url: &str,
        keyword_filter: Option<&str>,
    ) -> Result<Vec<(String, String, Option<String>)>> {
        self.search_sites_for_user(root_site_url, keyword_filter, None)
            .await
    }

    async fn search_sites_with_query(
        &self,
        root_site_url: &str,
        kql: &str,
        start_row: usize,
        row_limit: usize,
        sort_list: Option<&str>,
    ) -> Result<Vec<(String, String, Option<String>)>> {
        let base = root_site_url.trim_end_matches('/');
        let token = self.token(base).await?;

        let mut url = format!(
            "{}/_api/search/query?querytext='{}'&selectproperties='Title,Path,Description'&startrow={}&rowlimit={}&trimduplicates=true",
            base,
            urlencoding::encode(kql),
            start_row,
            row_limit
        );
        if let Some(sort) = sort_list {
            url.push_str(&format!("&sortlist='{}'", urlencoding::encode(sort)));
        }

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(Vec::new());
        }

        let val: serde_json::Value = resp.json().await?;
        Ok(Self::extract_search_rows(&val))
    }

    /// Search SharePoint sites via `/_api/search/query` combining default, recent, and user-related queries.
    pub async fn search_sites_for_user(
        &self,
        root_site_url: &str,
        keyword_filter: Option<&str>,
        user_upn: Option<&str>,
    ) -> Result<Vec<(String, String, Option<String>)>> {
        if let Some(kw) = keyword_filter.map(str::trim).filter(|s| !s.is_empty()) {
            let clean = kw.replace(['\'', '"', '(', ')', ':', '*', '\\'], "");
            let kql = format!("contentclass:STS_Site AND ({}* OR Path:*{})", clean, clean);
            return self
                .search_sites_with_query(root_site_url, &kql, 0, 500, None)
                .await;
        }

        let user_kql = user_upn
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|upn| {
                let clean_upn = upn.replace(['\'', '"'], "");
                let mut terms = vec![format!("\"{}\"", clean_upn)];
                if let Some(local) = clean_upn.split('@').next() {
                    let mut tokens: Vec<&str> = local
                        .split(['.', '_', '-'])
                        .filter(|t| t.len() >= 4)
                        .collect();
                    tokens.sort_by_key(|t| std::cmp::Reverse(t.len()));
                    for tok in tokens.into_iter().take(3) {
                        let quoted = format!("\"{}\"", tok);
                        if !terms.contains(&quoted) {
                            terms.push(quoted);
                        }
                    }
                }
                format!("contentclass:STS_Site AND ({})", terms.join(" OR "))
            });

        let (res_default, res_recent, res_user) = tokio::join!(
            self.search_sites_with_query(root_site_url, "contentclass:STS_Site", 0, 500, None),
            self.search_sites_with_query(
                root_site_url,
                "contentclass:STS_Site",
                0,
                500,
                Some("LastModifiedTime:descending"),
            ),
            async {
                match user_kql {
                    Some(ref kql) => {
                        self.search_sites_with_query(root_site_url, kql, 0, 500, None)
                            .await
                    }
                    None => Ok(Vec::new()),
                }
            }
        );

        let mut dedup: HashMap<String, (String, String, Option<String>)> = HashMap::new();
        for rows in [res_default, res_recent, res_user].into_iter().flatten() {
            for (title, path, desc) in rows {
                dedup.entry(path.to_lowercase()).or_insert((title, path, desc));
            }
        }
        Ok(dedup.into_values().collect())
    }

    pub(crate) fn extract_search_rows(
        val: &serde_json::Value,
    ) -> Vec<(String, String, Option<String>)> {
        let mut results = Vec::new();
        let rows = val
            .pointer("/PrimaryQueryResult/RelevantResults/Table/Rows")
            .and_then(|v| v.as_array());

        if let Some(rows_arr) = rows {
            for row in rows_arr {
                if let Some(cells) = row.get("Cells").and_then(|c| c.as_array()) {
                    let mut title = String::new();
                    let mut path = String::new();
                    let mut desc: Option<String> = None;

                    for cell in cells {
                        let key = cell.get("Key").and_then(|k| k.as_str()).unwrap_or("");
                        let value = cell
                            .get("Value")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        match key {
                            "Title" => title = value,
                            "Path" => path = value.trim_end_matches('/').to_string(),
                            "Description" if !value.is_empty() => desc = Some(value),
                            _ => {}
                        }
                    }
                    if !path.is_empty()
                        && !path.contains("-my.sharepoint.com")
                        && !path.contains("/portals/personal/")
                        && !path.contains("/personal/")
                    {
                        if title.is_empty() {
                            title = path.clone();
                        }
                        results.push((title, path, desc));
                    }
                }
            }
        }
        results
    }

    /// Check if the current user is Site Collection Admin or Owner (`ManagePermissions`) on a given site URL.
    pub async fn check_user_site_role(&self, site_url: &str) -> Result<Option<SpoSite>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web?$select=Title,Url,Description,CurrentUser/Id,CurrentUser/IsSiteAdmin,EffectiveBasePermissions,AssociatedOwnerGroup/Id&$expand=CurrentUser,AssociatedOwnerGroup",
            base
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(None);
        }

        let info: WebRoleCheckResponse = resp.json().await?;
        let is_admin = info
            .current_user
            .as_ref()
            .map(|u| u.is_site_admin)
            .unwrap_or(false)
            || info
                .effective_base_permissions
                .as_ref()
                .map(|p| p.is_full_site_admin())
                .unwrap_or(false);
        let has_manage_perms = info
            .effective_base_permissions
            .as_ref()
            .map(|p| p.has_manage_permissions())
            .unwrap_or(false);

        if !is_admin && !has_manage_perms {
            return Ok(None);
        }

        let role = if is_admin {
            let mut in_owner_group = false;
            if let (Some(uid), Some(_owner_grp_id)) = (
                info.current_user.as_ref().and_then(|u| u.id),
                info.associated_owner_group.as_ref().and_then(|g| g.id),
            ) {
                let owners_url = format!("{}/_api/web/AssociatedOwnerGroup/Users?$select=Id", base);
                if let Ok(owners_resp) = send_with_retry(|| {
                    self.http
                        .get(&owners_url)
                        .bearer_auth(&token)
                        .header("Accept", SPO_JSON_ACCEPT)
                })
                .await
                {
                    if owners_resp.status().is_success() {
                        if let Ok(users) = owners_resp.json::<SpoValueList<IdOnly>>().await {
                            in_owner_group = users.value.iter().any(|u| u.id == Some(uid));
                        }
                    }
                }
            }
            if in_owner_group {
                SiteRole::AdminAndOwner
            } else {
                SiteRole::SiteAdmin
            }
        } else {
            SiteRole::Owner
        };

        Ok(Some(SpoSite {
            title: info.title,
            url: info.url.trim_end_matches('/').to_string(),
            description: info.description.filter(|s| !s.is_empty()),
            role,
            is_site_admin: is_admin,
        }))
    }

    /// Hybrid discovery of all SharePoint sites where the user is Administrator or Owner.
    pub async fn discover_admin_and_owner_sites(
        &self,
        graph: &GraphClient,
        keyword_filter: Option<&str>,
    ) -> Result<Vec<SpoSite>> {
        let (me, root_site) = graph.get_me_and_root_site().await?;
        let user_upn = me.user_principal_name.as_deref().or(me.mail.as_deref());

        let (m365_owned_res, m365_member_res, followed_res, search_candidates_res) = tokio::join!(
            graph.get_owned_m365_group_sites(),
            graph.get_member_m365_group_sites(),
            graph.get_followed_sites(),
            self.search_sites_for_user(&root_site.web_url, keyword_filter, user_upn)
        );

        let kw_low = keyword_filter
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(|k| k.to_lowercase());
        let matches_kw = |title: &str, url: &str| -> bool {
            match &kw_low {
                Some(kw) => title.to_lowercase().contains(kw) || url.to_lowercase().contains(kw),
                None => true,
            }
        };

        let mut by_url: HashMap<String, SpoSite> = HashMap::new();
        let mut candidate_urls: HashMap<String, String> = HashMap::new();

        if let Ok(m365_sites) = m365_owned_res {
            for s in m365_sites {
                if !matches_kw(&s.title, &s.url) {
                    continue;
                }
                let key = s.url.to_lowercase();
                candidate_urls
                    .entry(key.clone())
                    .or_insert_with(|| s.url.clone());
                by_url.insert(key, s);
            }
        }

        if let Ok(member_sites) = m365_member_res {
            for s in member_sites {
                if !matches_kw(&s.title, &s.url) {
                    continue;
                }
                candidate_urls.entry(s.url.to_lowercase()).or_insert(s.url);
            }
        }

        if let Ok(followed_sites) = followed_res {
            for s in followed_sites {
                if !matches_kw(&s.title, &s.url) {
                    continue;
                }
                candidate_urls.entry(s.url.to_lowercase()).or_insert(s.url);
            }
        }

        if let Ok(search_rows) = search_candidates_res {
            for (_title, path, _desc) in search_rows {
                candidate_urls.entry(path.to_lowercase()).or_insert(path);
            }
        }

        let root_url = root_site.web_url.trim_end_matches('/').to_string();
        let root_title = root_site.display_name.as_deref().unwrap_or(&root_url);
        if !root_url.is_empty() && matches_kw(root_title, &root_url) {
            candidate_urls
                .entry(root_url.to_lowercase())
                .or_insert(root_url);
        }

        let spo_clone = self.clone();
        let urls_to_check: Vec<String> = candidate_urls.into_values().collect();
        let verified: Vec<SpoSite> = stream::iter(urls_to_check)
            .map(|path| {
                let c = spo_clone.clone();
                async move { c.check_user_site_role(&path).await.ok().flatten() }
            })
            .buffer_unordered(12)
            .filter_map(|x| async move { x })
            .collect()
            .await;

        for site in verified {
            let key = site.url.to_lowercase();
            if let Some(existing) = by_url.get_mut(&key) {
                if site.is_site_admin {
                    existing.is_site_admin = true;
                    existing.role = SiteRole::AdminAndOwner;
                }
            } else {
                by_url.insert(key, site);
            }
        }

        let mut all_sites: Vec<SpoSite> = by_url.into_values().collect();
        all_sites.sort_by_key(|a| a.title.to_lowercase());
        Ok(all_sites)
    }

    /// Fetch the SharePoint web `Title` (`GET /_api/web?$select=Title`).
    pub async fn get_web_title(&self, site_url: &str) -> Result<String> {
        #[derive(Debug, Deserialize)]
        struct RawWebTitle {
            #[serde(rename = "Title")]
            title: Option<String>,
        }
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web?$select=Title", base);

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(String::new());
        }

        let raw: RawWebTitle = match resp.json().await {
            Ok(v) => v,
            Err(_) => return Ok(String::new()),
        };
        Ok(raw.title.unwrap_or_default().trim().to_string())
    }

    /// Fetch the associated Microsoft 365 Group GUID (`SPSite.GroupId`) if this is a Group-connected site.
    pub async fn get_site_m365_group_id(&self, site_url: &str) -> Result<Option<String>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/site?$select=GroupId", base);

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(None);
        }

        let raw: RawSiteGroupId = match resp.json().await {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        let clean = raw
            .group_id
            .as_deref()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| c == '{' || c == '}')
            .to_string();
        if clean.is_empty() || clean == "00000000-0000-0000-0000-000000000000" {
            Ok(None)
        } else {
            Ok(Some(clean))
        }
    }

    /// List all SharePoint groups in a site, enriched with their associated role (Owner/Member/Visitor/Custom)
    /// and site-level permission bindings.
    pub async fn get_site_groups(&self, site_url: &str) -> Result<Vec<SpoGroup>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;

        let assoc_url = format!(
            "{}/_api/web?$select=AssociatedOwnerGroup/Id,AssociatedMemberGroup/Id,AssociatedVisitorGroup/Id&$expand=AssociatedOwnerGroup,AssociatedMemberGroup,AssociatedVisitorGroup",
            base
        );
        let groups_url = format!(
            "{}/_api/web/sitegroups?$select=Id,Title,Description,OwnerTitle&$top=5000",
            base
        );
        let roles_url = format!(
            "{}/_api/web/roleassignments?$select=PrincipalId,RoleDefinitionBindings/Name&$expand=RoleDefinitionBindings&$top=5000",
            base
        );

        let (assoc_resp, groups_resp, roles_resp) = tokio::try_join!(
            send_with_retry(|| {
                self.http
                    .get(&assoc_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            }),
            send_with_retry(|| {
                self.http
                    .get(&groups_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            }),
            send_with_retry(|| {
                self.http
                    .get(&roles_url)
                    .bearer_auth(&token)
                    .header("Accept", SPO_JSON_ACCEPT)
            })
        )?;

        let assoc: WebAssociatedGroupsResponse = check_json_response(
            assoc_resp,
            "Error obteniendo grupos asociados del sitio",
        )
        .await?;
        let owner_id = assoc.associated_owner_group.and_then(|g| g.id);
        let member_id = assoc.associated_member_group.and_then(|g| g.id);
        let visitor_id = assoc.associated_visitor_group.and_then(|g| g.id);

        let raw_groups: SpoValueList<RawSpoGroup> =
            check_json_response(groups_resp, "Error listando grupos del sitio").await?;

        let mut perms_by_principal: HashMap<i64, Vec<String>> = HashMap::new();
        if roles_resp.status().is_success() {
            if let Ok(ra_list) = roles_resp.json::<SpoValueList<RawRoleAssignment>>().await {
                for ra in ra_list.value {
                    let roles: Vec<String> = ra
                        .role_definition_bindings
                        .into_iter()
                        .map(|r| r.name)
                        .filter(|n| n != "Limited Access" && n != "Acceso limitado")
                        .collect();
                    if !roles.is_empty() {
                        perms_by_principal.insert(ra.principal_id, roles);
                    }
                }
            }
        }

        let mut out: Vec<SpoGroup> = raw_groups
            .value
            .into_iter()
            .filter(|g| {
                !g.title.starts_with("SharingLinks.")
                    && !g.title.starts_with("Limited Access System Group")
            })
            .map(|g| {
                let kind = if Some(g.id) == owner_id {
                    GroupKind::AssociatedOwner
                } else if Some(g.id) == member_id {
                    GroupKind::AssociatedMember
                } else if Some(g.id) == visitor_id {
                    GroupKind::AssociatedVisitor
                } else {
                    GroupKind::Custom
                };
                let permission_levels = perms_by_principal.remove(&g.id).unwrap_or_default();
                SpoGroup {
                    id: g.id,
                    title: g.title,
                    description: g.description.unwrap_or_default(),
                    owner_title: g.owner_title.unwrap_or_default(),
                    kind,
                    permission_levels,
                }
            })
            .collect();

        out.sort_by(|a, b| {
            a.kind
                .sort_rank()
                .cmp(&b.kind.sort_rank())
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });

        Ok(out)
    }

    /// Resolve a group by numeric ID or exact/case-insensitive title.
    pub async fn resolve_group(&self, site_url: &str, id_or_name: &str) -> Result<SpoGroup> {
        let groups = self.get_site_groups(site_url).await?;
        if let Ok(id) = id_or_name.trim().parse::<i64>() {
            if let Some(g) = groups.iter().find(|g| g.id == id) {
                return Ok(g.clone());
            }
        }
        let target = id_or_name.trim().to_lowercase();
        groups
            .into_iter()
            .find(|g| g.title.to_lowercase() == target)
            .ok_or_else(|| {
                anyhow!(
                    "No se encontró el grupo '{}' en el sitio '{}'",
                    id_or_name,
                    site_url
                )
            })
    }

    /// List members of a SharePoint group.
    pub async fn get_group_members(&self, site_url: &str, group_id: i64) -> Result<Vec<SpoUser>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/sitegroups({})/users?$select=Id,Title,Email,LoginName,UserPrincipalName,IsSiteAdmin,PrincipalType&$top=5000",
            base, group_id
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: SpoValueList<RawSpoUser> =
            check_json_response(resp, "Error obteniendo miembros del grupo").await?;

        let mut users: Vec<SpoUser> = raw
            .value
            .into_iter()
            .filter(|u| !u.login_name.to_lowercase().contains("sharepoint\\system"))
            .map(SpoUser::from)
            .collect();

        users.sort_by_key(|a| a.title.to_lowercase());
        Ok(users)
    }

    /// Search users via SharePoint People Picker (`ClientPeoplePickerSearchUser`).
    pub async fn search_people_picker(
        &self,
        site_url: &str,
        query: &str,
    ) -> Result<Vec<DirectoryUser>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/SP.UI.ApplicationPages.ClientPeoplePickerWebServiceInterface.clientPeoplePickerSearchUser",
            base
        );

        let body = json!({
            "queryParams": {
                "AllowEmailAddresses": true,
                "AllowMultipleEntities": false,
                "AllUrlZones": false,
                "MaximumEntitySuggestions": 20,
                "PrincipalSource": 15,
                "PrincipalType": 1,
                "QueryString": q
            }
        });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;

        if !resp.status().is_success() {
            return Ok(Vec::new());
        }

        let outer: serde_json::Value = resp.json().await?;
        let inner_str = outer
            .get("value")
            .and_then(|v| v.as_str())
            .unwrap_or("[]");
        let entities: Vec<serde_json::Value> = serde_json::from_str(inner_str).unwrap_or_default();

        let mut out = Vec::new();
        for ent in entities {
            let key = ent
                .get("Key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let disp = ent
                .get("DisplayText")
                .and_then(|v| v.as_str())
                .unwrap_or(&key)
                .to_string();
            let email = ent
                .pointer("/EntityData/Email")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let dept = ent
                .pointer("/EntityData/Department")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(String::from);
            let title = ent
                .pointer("/EntityData/Title")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(String::from);

            if !key.is_empty() {
                let upn = key.split('|').next_back().unwrap_or(&key).to_string();
                out.push(DirectoryUser {
                    display_name: disp,
                    email: if email.is_empty() { upn.clone() } else { email },
                    upn,
                    login_name: key,
                    job_title: title,
                    department: dept,
                });
            }
        }
        Ok(out)
    }

    /// Fetch the currently authenticated SharePoint user in the given site (`GET /_api/web/currentuser`).
    pub async fn get_current_user(&self, site_url: &str) -> Result<SpoUser> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/currentuser?$select=Id,Title,Email,LoginName,UserPrincipalName,IsSiteAdmin,PrincipalType",
            base
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: RawSpoUser = check_json_response(
            resp,
            "Error obteniendo el usuario actual del sitio",
        )
        .await?;

        Ok(SpoUser::from(raw))
    }

    /// Ensure a user exists in the SharePoint site's User Information List and return their `SpoUser` (with `Id` and canonical `LoginName`).
    pub async fn ensure_user(&self, site_url: &str, logon_name: &str) -> Result<SpoUser> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/ensureuser", base);
        let body = json!({ "logonName": logon_name });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;

        let raw: RawSpoUser = check_json_response(
            resp,
            &format!("Error asegurando usuario '{}' en el sitio", logon_name),
        )
        .await?;

        Ok(SpoUser::from(raw))
    }

    /// Retrieve all Site Collection Administrators (`IsSiteAdmin eq true`) for `site_url`.
    pub async fn get_site_collection_admins(&self, site_url: &str) -> Result<Vec<SpoUser>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web/siteusers?$filter=IsSiteAdmin%20eq%20true",
            base
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: SpoValueList<RawSpoUser> = check_json_response(
            resp,
            "Error obteniendo administradores de colección de sitios",
        )
        .await?;

        let mut admins: Vec<SpoUser> = raw
            .value
            .into_iter()
            .filter(|u| !u.login_name.to_lowercase().contains("sharepoint\\system"))
            .map(SpoUser::from)
            .collect();
        admins.sort_by_key(|a| a.title.to_lowercase());
        Ok(admins)
    }

    /// Set or clear `IsSiteAdmin` on a SharePoint user by numeric `user_id` (`getuserbyid`).
    pub async fn set_site_collection_admin_by_id(
        &self,
        site_url: &str,
        user_id: i64,
        is_site_admin: bool,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/getuserbyid({})", base, user_id);
        let body = json!({
            "__metadata": { "type": "SP.User" },
            "IsSiteAdmin": is_site_admin
        });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", "application/json;odata=verbose")
                .header("Content-Type", "application/json;odata=verbose")
                .header("X-HTTP-Method", "MERGE")
                .header("If-Match", "*")
                .json(&body)
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error actualizando IsSiteAdmin={} para usuario {} (HTTP {}): {}",
                is_site_admin,
                user_id,
                status,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Ensure `user_identifier` exists in the site and set `IsSiteAdmin`.
    /// Returns `(user_id, previous_is_site_admin)`.
    pub async fn set_site_collection_admin(
        &self,
        site_url: &str,
        user_identifier: &str,
        is_site_admin: bool,
    ) -> Result<(i64, bool)> {
        let ensured = self.ensure_user(site_url, user_identifier).await?;
        let prev = ensured.is_site_admin;
        if prev != is_site_admin {
            self.set_site_collection_admin_by_id(site_url, ensured.id, is_site_admin)
                .await?;
        }
        Ok((ensured.id, prev))
    }

    /// Add a user to a SharePoint group by ensuring the user first, then posting their canonical `LoginName`.
    pub async fn add_user_to_group(
        &self,
        site_url: &str,
        group_id: i64,
        user_identifier: &str,
    ) -> Result<SpoUser> {
        let ensured = self.ensure_user(site_url, user_identifier).await?;
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/sitegroups({})/users", base, group_id);
        let body = json!({ "LoginName": ensured.login_name });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error añadiendo '{}' al grupo {} (HTTP {}): {}",
                user_identifier,
                group_id,
                status,
                err_txt
            ));
        }

        Ok(ensured)
    }

    /// Remove a user from a SharePoint group by `user_id` or `login_name`/`upn`.
    pub async fn remove_user_from_group(
        &self,
        site_url: &str,
        group_id: i64,
        user_id: Option<i64>,
        user_identifier: &str,
    ) -> Result<String> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;

        let (resolved_id, canonical_login) = if let Some(uid) = user_id {
            (uid, user_identifier.to_string())
        } else {
            let ensured = self.ensure_user(site_url, user_identifier).await?;
            (ensured.id, ensured.login_name)
        };

        let url = format!(
            "{}/_api/web/sitegroups({})/users/removebyid({})",
            base, group_id, resolved_id
        );

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error removiendo '{}' (Id {}) del grupo {} (HTTP {}): {}",
                user_identifier,
                resolved_id,
                group_id,
                status,
                err_txt
            ));
        }

        Ok(canonical_login)
    }

    /// Create a custom SharePoint group in the site (`POST /_api/web/sitegroups`).
    pub async fn create_group(
        &self,
        site_url: &str,
        title: &str,
        description: &str,
    ) -> Result<SpoGroup> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/sitegroups", base);
        let body = json!({
            "Title": title,
            "Description": description
        });

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Type", SPO_JSON_CONTENT)
                .json(&body)
        })
        .await?;

        let raw: RawSpoGroup =
            check_json_response(resp, &format!("Error creando grupo '{}'", title)).await?;

        Ok(SpoGroup {
            id: raw.id,
            title: raw.title,
            description: raw.description.unwrap_or_default(),
            owner_title: raw.owner_title.unwrap_or_default(),
            kind: GroupKind::Custom,
            permission_levels: Vec::new(),
        })
    }

    /// Delete a SharePoint group by ID (`POST /_api/web/sitegroups/removebyid({id})`).
    pub async fn delete_group(&self, site_url: &str, group_id: i64) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/sitegroups/removebyid({})", base, group_id);

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
                .header("Content-Length", "0")
        })
        .await?;

        if !resp.status().is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error eliminando grupo Id {} en '{}': {}",
                group_id,
                site_url,
                crate::api::truncate_error_body(&err_txt)
            ));
        }
        Ok(())
    }

    /// Read site title and `ExcludeFromOfflineClient` flag (`GET /_api/web?$select=Title,ExcludeFromOfflineClient`).
    pub async fn get_web_offline_sync(&self, site_url: &str) -> Result<(String, bool)> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web?$select=Title,ExcludeFromOfflineClient", base);

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: RawWebOfflineSync = check_json_response(
            resp,
            &format!("Error leyendo ExcludeFromOfflineClient de '{}'", base),
        )
        .await?;
        let title = raw
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| base.to_string());
        Ok((title, raw.exclude_from_offline_client))
    }

    /// Enable (`exclude=false`) or disable (`exclude=true`) offline sync / OneDrive shortcuts at the SharePoint site (`SP.Web`) level.
    pub async fn set_web_offline_sync(&self, site_url: &str, exclude: bool) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web", base);
        let payload = serde_json::to_string(&json!({
            "__metadata": { "type": "SP.Web" },
            "ExcludeFromOfflineClient": exclude
        }))?;

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_VERBOSE)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .header("X-HTTP-Method", "MERGE")
                .header("If-Match", "*")
                .body(payload.clone())
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error actualizando ExcludeFromOfflineClient={} en el sitio '{}' (HTTP {}): {}",
                exclude,
                base,
                status,
                err_txt
            ));
        }
        Ok(())
    }

    /// Read site title and `MembersCanShare` flag (`GET /_api/web?$select=Title,MembersCanShare`).
    pub async fn get_web_members_can_share(&self, site_url: &str) -> Result<(String, bool)> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web?$select=Title,MembersCanShare", base);

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: RawWebOfflineSync = check_json_response(
            resp,
            &format!("Error leyendo MembersCanShare de '{}'", base),
        )
        .await?;
        let title = raw
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| base.to_string());
        Ok((title, raw.members_can_share))
    }

    /// Read site title, `ExcludeFromOfflineClient`, and `MembersCanShare` flags in a single request.
    pub async fn get_web_sync_and_sharing(&self, site_url: &str) -> Result<(String, bool, bool)> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!(
            "{}/_api/web?$select=Title,ExcludeFromOfflineClient,MembersCanShare",
            base
        );

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: RawWebOfflineSync = check_json_response(
            resp,
            &format!("Error leyendo ExcludeFromOfflineClient/MembersCanShare de '{}'", base),
        )
        .await?;
        let title = raw
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| base.to_string());
        Ok((title, raw.exclude_from_offline_client, raw.members_can_share))
    }

    /// Enable (`members_can_share=true`) or disable (`members_can_share=false`) member sharing on the SharePoint site (`SP.Web`).
    pub async fn set_web_members_can_share(
        &self,
        site_url: &str,
        members_can_share: bool,
    ) -> Result<()> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web", base);
        let payload = serde_json::to_string(&json!({
            "__metadata": { "type": "SP.Web" },
            "MembersCanShare": members_can_share
        }))?;

        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_VERBOSE)
                .header("Content-Type", SPO_JSON_VERBOSE)
                .header("X-HTTP-Method", "MERGE")
                .header("If-Match", "*")
                .body(payload.clone())
        })
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Error actualizando MembersCanShare={} en el sitio '{}' (HTTP {}): {}",
                members_can_share,
                base,
                status,
                err_txt
            ));
        }
        Ok(())
    }

    /// List direct subsites (`/_api/web/webs?$select=Url,Title`) of a SharePoint site.
    pub async fn get_subwebs(&self, site_url: &str) -> Result<Vec<(String, String)>> {
        let base = site_url.trim_end_matches('/');
        let token = self.token(base).await?;
        let url = format!("{}/_api/web/webs?$select=Url,Title", base);

        let resp = send_with_retry(|| {
            self.http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", SPO_JSON_ACCEPT)
        })
        .await?;

        let raw: SpoValueList<RawSubWeb> =
            check_json_response(resp, &format!("Error listando subsitios de '{}'", base)).await?;

        Ok(raw
            .value
            .into_iter()
            .map(|w| {
                let clean_url = w.url.trim_end_matches('/').to_string();
                let title = w.title.unwrap_or_else(|| clean_url.clone());
                (clean_url, title)
            })
            .collect())
    }

    /// Populate OneDrive shortcut button view formatting status (`views_total`, `views_hiding_shortcut`,
    /// `shortcut_button_hidden`) for a list of libraries in parallel.
    pub async fn populate_libraries_shortcut_status(
        &self,
        site_url: &str,
        libs: Vec<crate::models::SpoLibrary>,
    ) -> Vec<crate::models::SpoLibrary> {
        let base = site_url.trim_end_matches('/');
        futures::future::join_all(libs.into_iter().map(|mut l| async move {
            let views = self
                .get_library_views(base, &l.id)
                .await
                .unwrap_or_default();
            let views_total = views.len();
            let views_hiding_shortcut = views
                .iter()
                .filter(|v| Self::view_formatter_hides_shortcut(v.custom_formatter.as_deref()))
                .count();
            let views_hiding_sync = views
                .iter()
                .filter(|v| Self::view_formatter_hides_sync(v.custom_formatter.as_deref()))
                .count();
            l.views_total = views_total;
            l.views_hiding_shortcut = views_hiding_shortcut;
            l.views_hiding_sync = views_hiding_sync;
            l.shortcut_button_hidden = views_total > 0 && views_hiding_shortcut == views_total;
            l
        }))
        .await
    }

    /// Inspect offline sync status (`ExcludeFromOfflineClient`) for a site, its document libraries, and optionally its subsites.
    pub async fn get_site_sync_status(
        &self,
        site_url: &str,
        include_subsites: bool,
    ) -> Result<SiteSyncStatus> {
        let mut visited = HashSet::new();
        self.collect_site_sync_status_recursive(
            site_url.trim_end_matches('/').to_string(),
            include_subsites,
            &mut visited,
        )
        .await
    }

    fn collect_site_sync_status_recursive<'a>(
        &'a self,
        site_url: String,
        include_subsites: bool,
        visited: &'a mut HashSet<String>,
    ) -> Pin<Box<dyn Future<Output = Result<SiteSyncStatus>> + Send + 'a>> {
        Box::pin(async move {
            let base = site_url.trim_end_matches('/').to_string();
            visited.insert(base.to_lowercase());

            let ((site_title, web_exclude, members_can_share), libs) = tokio::try_join!(
                self.get_web_sync_and_sharing(&base),
                self.get_document_libraries(&base)
            )?;

            let populated = self.populate_libraries_shortcut_status(&base, libs).await;
            let libraries = populated
                .into_iter()
                .map(|l| LibrarySyncStatus {
                    id: l.id,
                    title: l.title,
                    server_relative_url: l.server_relative_url,
                    is_default_documents: l.is_default_documents,
                    exclude_from_offline_client: l.exclude_from_offline_client,
                    sync_enabled: !l.exclude_from_offline_client,
                    views_total: l.views_total,
                    views_hiding_shortcut: l.views_hiding_shortcut,
                    views_hiding_sync: l.views_hiding_sync,
                    shortcut_button_hidden: l.shortcut_button_hidden,
                })
                .collect();

            let mut subsites = Vec::new();
            if include_subsites {
                for (sub_url, _) in self.get_subwebs(&base).await.unwrap_or_default() {
                    let clean_sub = sub_url.trim_end_matches('/').to_string();
                    if clean_sub.is_empty() || visited.contains(&clean_sub.to_lowercase()) {
                        continue;
                    }
                    if let Ok(sub_status) = self
                        .collect_site_sync_status_recursive(clean_sub, true, visited)
                        .await
                    {
                        subsites.push(sub_status);
                    }
                }
            }

            Ok(SiteSyncStatus {
                site_url: base,
                site_title,
                exclude_from_offline_client: web_exclude,
                sync_enabled: !web_exclude,
                members_can_share,
                libraries,
                subsites,
            })
        })
    }

    /// Inspect member sharing status (`SP.Web.MembersCanShare`) for a site and optionally its subsites.
    pub async fn get_site_sharing_status(
        &self,
        site_url: &str,
        include_subsites: bool,
    ) -> Result<SiteSharingStatus> {
        let mut visited = HashSet::new();
        self.collect_site_sharing_status_recursive(
            site_url.trim_end_matches('/').to_string(),
            include_subsites,
            &mut visited,
        )
        .await
    }

    fn collect_site_sharing_status_recursive<'a>(
        &'a self,
        site_url: String,
        include_subsites: bool,
        visited: &'a mut HashSet<String>,
    ) -> Pin<Box<dyn Future<Output = Result<SiteSharingStatus>> + Send + 'a>> {
        Box::pin(async move {
            let base = site_url.trim_end_matches('/').to_string();
            visited.insert(base.to_lowercase());

            let (site_title, members_can_share) = self.get_web_members_can_share(&base).await?;

            let mut subsites = Vec::new();
            if include_subsites {
                for (sub_url, _) in self.get_subwebs(&base).await.unwrap_or_default() {
                    let clean_sub = sub_url.trim_end_matches('/').to_string();
                    if clean_sub.is_empty() || visited.contains(&clean_sub.to_lowercase()) {
                        continue;
                    }
                    if let Ok(sub_status) = self
                        .collect_site_sharing_status_recursive(clean_sub, true, visited)
                        .await
                    {
                        subsites.push(sub_status);
                    }
                }
            }

            Ok(SiteSharingStatus {
                site_url: base,
                site_title,
                members_can_share,
                subsites,
            })
        })
    }

    /// Inspect whether `AssociatedMember` and non-owner custom groups can create/manage libraries (`ManageLists`, bit 11) on site, unique libraries, and subsites.
    pub async fn get_site_members_library_restriction_status(
        &self,
        site_url: &str,
        include_subsites: bool,
        check_libraries: bool,
        include_custom_groups: bool,
    ) -> Result<SiteMembersLibraryRestrictionStatus> {
        let mut visited = HashSet::new();
        self.collect_members_library_restriction_recursive(
            site_url.trim_end_matches('/').to_string(),
            include_subsites,
            check_libraries,
            include_custom_groups,
            &mut visited,
        )
        .await
    }

    fn collect_members_library_restriction_recursive<'a>(
        &'a self,
        site_url: String,
        include_subsites: bool,
        check_libraries: bool,
        include_custom_groups: bool,
        visited: &'a mut HashSet<String>,
    ) -> Pin<Box<dyn Future<Output = Result<SiteMembersLibraryRestrictionStatus>> + Send + 'a>>
    {
        Box::pin(async move {
            let base = site_url.trim_end_matches('/').to_string();
            visited.insert(base.to_lowercase());

            let (groups, role_defs, site_title) = tokio::try_join!(
                self.get_site_groups(&base),
                self.get_role_definitions(&base),
                self.get_web_title(&base),
            )?;

            let member_group = groups.iter().find(|g| g.kind == GroupKind::AssociatedMember);
            let member_group_title = member_group.map(|g| g.title.clone());
            let site_member_roles = member_group
                .map(|g| g.permission_levels.clone())
                .unwrap_or_default();
            let site_manage_lists_roles: Vec<String> = site_member_roles
                .iter()
                .filter(|r| role_is_downgradeable_manage_lists(r, &role_defs))
                .cloned()
                .collect();
            let site_can_manage_lists = !site_manage_lists_roles.is_empty();

            let mut unrestricted_custom_groups = Vec::new();
            let mut full_control_custom_groups = Vec::new();
            let mut checked_principals: Vec<String> = Vec::new();
            if let Some(ref grp_title) = member_group_title {
                checked_principals.push(grp_title.clone());
            }

            for grp in &groups {
                if matches!(
                    grp.kind,
                    GroupKind::AssociatedOwner
                        | GroupKind::SiteCollectionAdmin
                        | GroupKind::AssociatedMember
                ) {
                    continue;
                }
                let has_full_control = grp
                    .permission_levels
                    .iter()
                    .any(|r| role_is_full_control(r, &role_defs));
                if has_full_control {
                    full_control_custom_groups.push(grp.title.clone());
                    continue;
                }
                if include_custom_groups
                    && !checked_principals
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(&grp.title))
                {
                    checked_principals.push(grp.title.clone());
                }
                let manage_lists_roles: Vec<String> = grp
                    .permission_levels
                    .iter()
                    .filter(|r| role_is_downgradeable_manage_lists(r, &role_defs))
                    .cloned()
                    .collect();
                if !manage_lists_roles.is_empty() {
                    unrestricted_custom_groups.push(GroupMemberRestrictionEntry {
                        group_id: grp.id,
                        group_title: grp.title.clone(),
                        kind: grp.kind.clone(),
                        roles: grp.permission_levels.clone(),
                        manage_lists_roles,
                    });
                }
            }

            let mut unrestricted_unique_libraries = Vec::new();
            if check_libraries && !checked_principals.is_empty() {
                let libs = self.get_document_libraries(&base).await.unwrap_or_default();
                for lib in libs {
                    let has_unique = self
                        .library_has_unique_roles(&base, &lib.id)
                        .await
                        .unwrap_or(false);
                    if !has_unique {
                        continue;
                    }
                    let assignments = self
                        .get_library_role_assignments(&base, &lib.id)
                        .await
                        .unwrap_or_default();
                    for principal_title in &checked_principals {
                        let member_roles: Vec<String> = assignments
                            .iter()
                            .filter(|a| a.principal_title.eq_ignore_ascii_case(principal_title))
                            .flat_map(|a| a.roles.iter().cloned())
                            .collect();
                        let manage_lists_roles: Vec<String> = member_roles
                            .iter()
                            .filter(|r| role_is_downgradeable_manage_lists(r, &role_defs))
                            .cloned()
                            .collect();
                        if !manage_lists_roles.is_empty() {
                            unrestricted_unique_libraries.push(LibraryMemberRestrictionEntry {
                                library_id: lib.id.clone(),
                                library_title: lib.title.clone(),
                                principal_name: principal_title.clone(),
                                has_unique_permissions: true,
                                member_roles,
                                manage_lists_roles,
                                can_manage_lists: true,
                            });
                        }
                    }
                }
            }

            let restricted = !site_can_manage_lists
                && (!include_custom_groups || unrestricted_custom_groups.is_empty())
                && unrestricted_unique_libraries.is_empty();

            let mut subsites = Vec::new();
            if include_subsites {
                for (sub_url, _) in self.get_subwebs(&base).await.unwrap_or_default() {
                    let clean_sub = sub_url.trim_end_matches('/').to_string();
                    if clean_sub.is_empty() || visited.contains(&clean_sub.to_lowercase()) {
                        continue;
                    }
                    if let Ok(sub_status) = self
                        .collect_members_library_restriction_recursive(
                            clean_sub,
                            true,
                            check_libraries,
                            include_custom_groups,
                            visited,
                        )
                        .await
                    {
                        subsites.push(sub_status);
                    }
                }
            }

            Ok(SiteMembersLibraryRestrictionStatus {
                site_url: base,
                site_title,
                member_group_title,
                site_member_roles,
                site_manage_lists_roles,
                site_can_manage_lists,
                unrestricted_custom_groups,
                full_control_custom_groups,
                unrestricted_unique_libraries,
                restricted,
                subsites,
            })
        })
    }
}

/// Return `true` if `role_name` represents Full Control (`role_type_kind == 5`).
pub fn role_is_full_control(role_name: &str, role_defs: &[SpoRoleDefinition]) -> bool {
    if let Some(rd) = role_defs.iter().find(|r| {
        r.name.eq_ignore_ascii_case(role_name.trim())
            || crate::api::spo_folders::role_names_equivalent(&r.name, role_name)
    }) {
        return rd.role_type_kind == 5
            || crate::api::spo_folders::role_names_equivalent(&rd.name, "Full Control");
    }
    crate::api::spo_folders::role_names_equivalent(role_name, "Full Control")
}

/// Return `true` if `role_name` grants `SP.PermissionKind.ManageLists` (Low bit 11).
pub fn role_grants_manage_lists(role_name: &str, role_defs: &[SpoRoleDefinition]) -> bool {
    if let Some(rd) = role_defs.iter().find(|r| {
        r.name.eq_ignore_ascii_case(role_name.trim())
            || crate::api::spo_folders::role_names_equivalent(&r.name, role_name)
    }) {
        return (rd.base_permissions_low & (1u64 << 11)) != 0;
    }
    crate::api::spo_folders::role_names_equivalent(role_name, "Edit")
        || crate::api::spo_folders::role_names_equivalent(role_name, "Full Control")
        || crate::api::spo_folders::role_names_equivalent(role_name, "Design")
}

/// Return `true` if `role_name` grants `ManageLists` and is NOT Full Control (safe to downgrade to `Contribute`).
pub fn role_is_downgradeable_manage_lists(
    role_name: &str,
    role_defs: &[SpoRoleDefinition],
) -> bool {
    role_grants_manage_lists(role_name, role_defs) && !role_is_full_control(role_name, role_defs)
}

/// Stage reversible `StagingOp`s to restrict (`Edit`/`Design` -> `Contribute`) or restore (`Contribute -> Edit`)
/// `AssociatedMember` (and optionally non-owner custom groups) across site, unique libraries, and subsites.
pub fn stage_members_library_restriction_ops(
    status: &SiteMembersLibraryRestrictionStatus,
    restrict: bool,
    include_libraries: bool,
    include_custom_groups: bool,
    queue: &mut crate::staging::StagingQueue,
) {
    if restrict {
        if let Some(ref grp) = status.member_group_title {
            if status.site_can_manage_lists {
                if !status
                    .site_member_roles
                    .iter()
                    .any(|r| crate::api::spo_folders::role_names_equivalent(r, "Contribute"))
                {
                    queue.push(StagingOp::AssignSiteRole {
                        site_url: status.site_url.clone(),
                        group_title: grp.clone(),
                        role_name: "Contribute".to_string(),
                    });
                }
                for r in &status.site_manage_lists_roles {
                    queue.push(StagingOp::RemoveSiteRole {
                        site_url: status.site_url.clone(),
                        group_title: grp.clone(),
                        role_name: r.clone(),
                    });
                }
            }
        }

        if include_custom_groups {
            for custom in &status.unrestricted_custom_groups {
                if custom.manage_lists_roles.is_empty() {
                    continue;
                }
                if !custom
                    .roles
                    .iter()
                    .any(|r| crate::api::spo_folders::role_names_equivalent(r, "Contribute"))
                {
                    queue.push(StagingOp::AssignSiteRole {
                        site_url: status.site_url.clone(),
                        group_title: custom.group_title.clone(),
                        role_name: "Contribute".to_string(),
                    });
                }
                for r in &custom.manage_lists_roles {
                    queue.push(StagingOp::RemoveSiteRole {
                        site_url: status.site_url.clone(),
                        group_title: custom.group_title.clone(),
                        role_name: r.clone(),
                    });
                }
            }
        }

        if include_libraries {
            for lib in &status.unrestricted_unique_libraries {
                if !lib.can_manage_lists {
                    continue;
                }
                let principal = if !lib.principal_name.trim().is_empty() {
                    lib.principal_name.clone()
                } else if let Some(ref grp) = status.member_group_title {
                    grp.clone()
                } else {
                    continue;
                };
                if !lib
                    .member_roles
                    .iter()
                    .any(|r| crate::api::spo_folders::role_names_equivalent(r, "Contribute"))
                {
                    queue.push(StagingOp::AssignLibraryRole {
                        site_url: status.site_url.clone(),
                        library_title: lib.library_title.clone(),
                        principal_name: principal.clone(),
                        principal_type: "SharePointGroup".to_string(),
                        role_name: "Contribute".to_string(),
                        create_group_if_missing: false,
                    });
                }
                for r in &lib.manage_lists_roles {
                    queue.push(StagingOp::RemoveLibraryRole {
                        site_url: status.site_url.clone(),
                        library_title: lib.library_title.clone(),
                        principal_name: principal.clone(),
                        principal_type: "SharePointGroup".to_string(),
                        role_name: r.clone(),
                    });
                }
            }
        }
    } else if let Some(ref grp) = status.member_group_title {
        if !status.site_can_manage_lists {
            queue.push(StagingOp::AssignSiteRole {
                site_url: status.site_url.clone(),
                group_title: grp.clone(),
                role_name: "Edit".to_string(),
            });
            for r in &status.site_member_roles {
                if crate::api::spo_folders::role_names_equivalent(r, "Contribute") {
                    queue.push(StagingOp::RemoveSiteRole {
                        site_url: status.site_url.clone(),
                        group_title: grp.clone(),
                        role_name: r.clone(),
                    });
                }
            }
        }
    }

    for sub in &status.subsites {
        stage_members_library_restriction_ops(
            sub,
            restrict,
            include_libraries,
            include_custom_groups,
            queue,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_effective_base_permissions_mask() {
        // Owner with ManagePermissions (1 << 25) and EnumeratePermissions (High 1 << 30)
        let owner_mask = BasePermissionsMask {
            high: serde_json::json!("1073742256"),
            low: serde_json::json!("1044583151"),
        };
        assert!(owner_mask.has_manage_permissions());
        assert!(!owner_mask.is_full_site_admin());

        // Edit / Member role (High = 432 has CreateAlerts + EditMyUserInfo, but NOT ManagePermissions)
        let edit_member_mask = BasePermissionsMask {
            high: serde_json::json!("432"),
            low: serde_json::json!("1011028719"),
        };
        assert!(!edit_member_mask.has_manage_permissions());
        assert!(!edit_member_mask.is_full_site_admin());

        // Site Collection Admin (High = 0x7FFF_FFFF = 2147483647)
        let admin_mask = BasePermissionsMask {
            high: serde_json::json!("2147483647"),
            low: serde_json::json!("4294967295"),
        };
        assert!(admin_mask.has_manage_permissions());
        assert!(admin_mask.is_full_site_admin());

        // Reader only (Low = 138612833, High = 48)
        let reader_mask = BasePermissionsMask {
            high: serde_json::json!("48"),
            low: serde_json::json!("138612833"),
        };
        assert!(!reader_mask.has_manage_permissions());
        assert!(!reader_mask.is_full_site_admin());

        assert_eq!(
            admin_mask.summary_level(true),
            "Full Control (Site Collection Admin)"
        );
        assert_eq!(admin_mask.summary_level(false), "Full Control");
        assert!(admin_mask.decode_permissions().contains(&"FullMask".to_string()));
        assert_eq!(owner_mask.summary_level(false), "Full Control");
        assert_eq!(edit_member_mask.summary_level(false), "Contribute");
        let true_edit_mask = BasePermissionsMask {
            high: serde_json::json!("432"),
            low: serde_json::json!((1011028719u64 | (1u64 << 11)).to_string()),
        };
        assert_eq!(true_edit_mask.summary_level(false), "Edit");
        assert_eq!(reader_mask.summary_level(false), "Read");
        assert!(reader_mask
            .decode_permissions()
            .contains(&"ViewListItems".to_string()));

        let empty_mask = BasePermissionsMask {
            high: serde_json::json!("0"),
            low: serde_json::json!("0"),
        };
        assert!(!empty_mask.has_any());
        assert_eq!(empty_mask.summary_level(false), "None");
        assert!(empty_mask.decode_permissions().is_empty());
    }

    #[test]
    fn test_extract_search_rows() {
        let sample = serde_json::json!({
            "PrimaryQueryResult": {
                "RelevantResults": {
                    "Table": {
                        "Rows": [
                            {
                                "Cells": [
                                    {"Key": "Title", "Value": "Obra Madrid Norte"},
                                    {"Key": "Path", "Value": "https://contoso.sharepoint.com/sites/ObraMadridNorte/"},
                                    {"Key": "Description", "Value": "Sitio de obra"}
                                ]
                            }
                        ]
                    }
                }
            }
        });
        let rows = SpoClient::extract_search_rows(&sample);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "Obra Madrid Norte");
        assert_eq!(
            rows[0].1,
            "https://contoso.sharepoint.com/sites/ObraMadridNorte"
        );
        assert_eq!(rows[0].2.as_deref(), Some("Sitio de obra"));
    }

    #[test]
    fn test_role_grants_manage_lists_and_staging_ops() {
        let defs = vec![
            SpoRoleDefinition {
                id: 1,
                name: "Editar".to_string(),
                description: String::new(),
                role_type_kind: 6,
                hidden: false,
                order: 1,
                base_permissions_high: 432,
                base_permissions_low: 1011028719 | (1u64 << 11),
            },
            SpoRoleDefinition {
                id: 2,
                name: "Colaborar".to_string(),
                description: String::new(),
                role_type_kind: 3,
                hidden: false,
                order: 2,
                base_permissions_high: 432,
                base_permissions_low: 1011028719 & !(1u64 << 11),
            },
            SpoRoleDefinition {
                id: 3,
                name: "CustomLibAdmin".to_string(),
                description: String::new(),
                role_type_kind: 0,
                hidden: false,
                order: 3,
                base_permissions_high: 0,
                base_permissions_low: 1u64 << 11,
            },
        ];

        assert!(role_grants_manage_lists("Edit", &defs));
        assert!(role_grants_manage_lists("Editar", &defs));
        assert!(role_grants_manage_lists("CustomLibAdmin", &defs));
        assert!(!role_grants_manage_lists("Contribute", &defs));
        assert!(!role_grants_manage_lists("Colaborar", &defs));
        assert!(role_grants_manage_lists("Full Control", &[]));
        assert!(!role_is_downgradeable_manage_lists("Full Control", &[]));
        assert!(role_is_downgradeable_manage_lists("Edit", &[]));
        assert!(!role_grants_manage_lists("Read", &[]));

        let status = SiteMembersLibraryRestrictionStatus {
            site_url: "https://contoso.sharepoint.com/sites/Obra".to_string(),
            site_title: "Obra".to_string(),
            member_group_title: Some("Integrantes de Obra".to_string()),
            site_member_roles: vec!["Editar".to_string()],
            site_manage_lists_roles: vec!["Editar".to_string()],
            site_can_manage_lists: true,
            unrestricted_custom_groups: vec![GroupMemberRestrictionEntry {
                group_id: 390,
                group_title: "01-RW".to_string(),
                kind: GroupKind::Custom,
                roles: vec!["Design".to_string()],
                manage_lists_roles: vec!["Design".to_string()],
            }],
            full_control_custom_groups: vec!["CustomAdmins".to_string()],
            unrestricted_unique_libraries: vec![LibraryMemberRestrictionEntry {
                library_id: "11111111-2222-3333-4444-555555555555".to_string(),
                library_title: "Planos".to_string(),
                principal_name: "01-RW".to_string(),
                has_unique_permissions: true,
                member_roles: vec!["Editar".to_string()],
                manage_lists_roles: vec!["Editar".to_string()],
                can_manage_lists: true,
            }],
            restricted: false,
            subsites: vec![SiteMembersLibraryRestrictionStatus {
                site_url: "https://contoso.sharepoint.com/sites/Obra/Sub1".to_string(),
                site_title: "Sub1".to_string(),
                member_group_title: Some("Integrantes de Sub1".to_string()),
                site_member_roles: vec!["Edit".to_string()],
                site_manage_lists_roles: vec!["Edit".to_string()],
                site_can_manage_lists: true,
                unrestricted_custom_groups: Vec::new(),
                full_control_custom_groups: Vec::new(),
                unrestricted_unique_libraries: Vec::new(),
                restricted: false,
                subsites: Vec::new(),
            }],
        };

        let mut q = crate::staging::StagingQueue::new();
        stage_members_library_restriction_ops(&status, true, true, true, &mut q);
        assert_eq!(q.ops.len(), 8);
        assert!(matches!(
            &q.ops[0],
            StagingOp::AssignSiteRole { group_title, role_name, .. } if group_title == "Integrantes de Obra" && role_name == "Contribute"
        ));
        assert!(matches!(
            &q.ops[1],
            StagingOp::RemoveSiteRole { group_title, role_name, .. } if group_title == "Integrantes de Obra" && role_name == "Editar"
        ));
        assert!(matches!(
            &q.ops[2],
            StagingOp::AssignSiteRole { group_title, role_name, .. } if group_title == "01-RW" && role_name == "Contribute"
        ));
        assert!(matches!(
            &q.ops[3],
            StagingOp::RemoveSiteRole { group_title, role_name, .. } if group_title == "01-RW" && role_name == "Design"
        ));
        assert!(matches!(
            &q.ops[4],
            StagingOp::AssignLibraryRole { library_title, principal_name, role_name, .. }
                if library_title == "Planos" && principal_name == "01-RW" && role_name == "Contribute"
        ));
        assert!(matches!(
            &q.ops[5],
            StagingOp::RemoveLibraryRole { library_title, principal_name, role_name, .. }
                if library_title == "Planos" && principal_name == "01-RW" && role_name == "Editar"
        ));
        assert!(matches!(
            &q.ops[6],
            StagingOp::AssignSiteRole { site_url, role_name, .. } if site_url.ends_with("/Sub1") && role_name == "Contribute"
        ));
        assert!(matches!(
            &q.ops[7],
            StagingOp::RemoveSiteRole { site_url, role_name, .. } if site_url.ends_with("/Sub1") && role_name == "Edit"
        ));

        let mut q_members_only = crate::staging::StagingQueue::new();
        stage_members_library_restriction_ops(&status, true, false, false, &mut q_members_only);
        assert_eq!(q_members_only.ops.len(), 4);

        let restricted_status = SiteMembersLibraryRestrictionStatus {
            site_url: "https://contoso.sharepoint.com/sites/Obra".to_string(),
            site_title: "Obra".to_string(),
            member_group_title: Some("Integrantes de Obra".to_string()),
            site_member_roles: vec!["Colaborar".to_string()],
            site_manage_lists_roles: Vec::new(),
            site_can_manage_lists: false,
            unrestricted_custom_groups: Vec::new(),
            full_control_custom_groups: Vec::new(),
            unrestricted_unique_libraries: Vec::new(),
            restricted: true,
            subsites: Vec::new(),
        };
        let mut q_restore = crate::staging::StagingQueue::new();
        stage_members_library_restriction_ops(&restricted_status, false, false, false, &mut q_restore);
        assert_eq!(q_restore.ops.len(), 2);
        assert!(matches!(
            &q_restore.ops[0],
            StagingOp::AssignSiteRole { role_name, .. } if role_name == "Edit"
        ));
        assert!(matches!(
            &q_restore.ops[1],
            StagingOp::RemoveSiteRole { role_name, .. } if role_name == "Colaborar"
        ));
    }
}
