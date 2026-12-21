package com.spoiberia.app.bridge

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class NativeEnvelope<T>(
    val ok: Boolean,
    val data: T? = null,
    val error: String? = null,
)

@Serializable
data class AuthStatus(
    val authenticated: Boolean = false,
    @SerialName("tenant_id") val tenantId: String? = null,
    @SerialName("client_id") val clientId: String? = null,
    @SerialName("user_upn") val userUpn: String? = null,
    @SerialName("user_display_name") val userDisplayName: String? = null,
    @SerialName("root_site_url") val rootSiteUrl: String? = null,
)

@Serializable
data class PkceStartResult(
    @SerialName("auth_url") val authUrl: String,
    val port: Int,
)

@Serializable
data class SiteItem(
    val title: String,
    val url: String,
    val description: String? = null,
    val role: String = "Member",
    @SerialName("is_site_admin") val isSiteAdmin: Boolean = false,
)

@Serializable
data class SpoUser(
    val id: Long,
    val title: String,
    val email: String = "",
    @SerialName("login_name") val loginName: String = "",
    val upn: String? = null,
    @SerialName("is_site_admin") val isSiteAdmin: Boolean = false,
    @SerialName("principal_type") val principalType: Int = 1,
) {
    fun bestIdentifier(): String =
        email.ifBlank { upn.orEmpty().ifBlank { loginName } }
}

@Serializable
data class DirectoryUser(
    @SerialName("display_name") val displayName: String = "",
    val email: String = "",
    val upn: String = "",
    @SerialName("login_name") val loginName: String = "",
    @SerialName("job_title") val jobTitle: String? = null,
    val department: String? = null,
) {
    fun identifier(): String =
        upn.ifBlank { email.ifBlank { loginName } }
}

@Serializable
data class SiteAdminsReport(
    @SerialName("site_url") val siteUrl: String,
    @SerialName("site_collection_admins") val siteCollectionAdmins: List<SpoUser> = emptyList(),
    @SerialName("associated_owner_group_title") val associatedOwnerGroupTitle: String? = null,
    @SerialName("associated_owner_members") val associatedOwnerMembers: List<SpoUser> = emptyList(),
    @SerialName("m365_group_id") val m365GroupId: String? = null,
    @SerialName("m365_group_owners") val m365GroupOwners: List<DirectoryUser> = emptyList(),
)

@Serializable
data class PermissionSource(
    @SerialName("source_type") val sourceType: String,
    @SerialName("source_name") val sourceName: String,
    val roles: List<String> = emptyList(),
)

@Serializable
data class UserFolderAccessEntry(
    val library: String,
    @SerialName("relative_path") val relativePath: String = "",
    @SerialName("web_url") val webUrl: String = "",
    @SerialName("scope_kind") val scopeKind: String = "",
    @SerialName("has_unique_permissions") val hasUniquePermissions: Boolean = false,
    @SerialName("has_access") val hasAccess: Boolean = false,
    @SerialName("effective_level") val effectiveLevel: String = "",
    @SerialName("granted_via") val grantedVia: List<String> = emptyList(),
)

@Serializable
data class UserPermissionsReport(
    @SerialName("site_url") val siteUrl: String,
    @SerialName("user_title") val userTitle: String = "",
    @SerialName("user_email") val userEmail: String = "",
    @SerialName("user_login_name") val userLoginName: String = "",
    @SerialName("is_site_admin") val isSiteAdmin: Boolean = false,
    @SerialName("has_any_access") val hasAnyAccess: Boolean = false,
    @SerialName("effective_level_summary") val effectiveLevelSummary: String = "",
    @SerialName("effective_permissions") val effectivePermissions: List<String> = emptyList(),
    val sources: List<PermissionSource> = emptyList(),
    val notes: List<String> = emptyList(),
    @SerialName("accessible_folders") val accessibleFolders: List<UserFolderAccessEntry> = emptyList(),
)

@Serializable
data class SpoGroup(
    val id: Long,
    val title: String,
    val description: String = "",
    @SerialName("owner_title") val ownerTitle: String = "",
    val kind: String = "Custom",
    @SerialName("permission_levels") val permissionLevels: List<String> = emptyList(),
)

@Serializable
data class SpoLibrary(
    val id: String,
    val title: String,
    @SerialName("server_relative_url") val serverRelativeUrl: String,
    @SerialName("item_count") val itemCount: Long = 0,
    @SerialName("is_default_documents") val isDefaultDocuments: Boolean = false,
)

@Serializable
data class RoleAssignment(
    @SerialName("principal_id") val principalId: Long,
    @SerialName("principal_title") val principalTitle: String,
    @SerialName("principal_login_name") val principalLoginName: String = "",
    @SerialName("principal_type") val principalType: String = "",
    val roles: List<String> = emptyList(),
)

@Serializable
data class SpoFolder(
    val name: String,
    @SerialName("server_relative_url") val serverRelativeUrl: String,
    @SerialName("relative_path") val relativePath: String = "",
    @SerialName("item_count") val itemCount: Long = 0,
    @SerialName("has_unique_role_assignments") val hasUniqueRoleAssignments: Boolean = false,
    @SerialName("role_assignments") val roleAssignments: List<RoleAssignment> = emptyList(),
)

@Serializable
data class ScopePermissions(
    @SerialName("has_unique_permissions") val hasUniquePermissions: Boolean = false,
    val assignments: List<RoleAssignment> = emptyList(),
)

@Serializable
data class RoleDefinition(
    val id: Long,
    val name: String,
    val description: String = "",
    @SerialName("role_type_kind") val roleTypeKind: Int = 0,
    val hidden: Boolean = false,
    val order: Int = 0,
    @SerialName("base_permissions_high") val basePermissionsHigh: Long = 0,
    @SerialName("base_permissions_low") val basePermissionsLow: Long = 0,
)

@Serializable
data class StorageMetricEntry(
    val name: String = "",
    @SerialName("server_relative_url") val serverRelativeUrl: String = "",
    @SerialName("relative_path") val relativePath: String = "",
    @SerialName("is_library") val isLibrary: Boolean = false,
    @SerialName("total_size_bytes") val totalSizeBytes: Long = 0,
    @SerialName("file_stream_size_bytes") val fileStreamSizeBytes: Long = 0,
    @SerialName("version_overhead_bytes") val versionOverheadBytes: Long = 0,
    @SerialName("total_file_count") val totalFileCount: Long = 0,
    @SerialName("percent_of_parent") val percentOfParent: Double = 0.0,
    @SerialName("last_modified") val lastModified: String? = null,
)

@Serializable
data class SiteStorageMetrics(
    @SerialName("site_url") val siteUrl: String = "",
    @SerialName("scope_label") val scopeLabel: String = "",
    @SerialName("storage_used_bytes") val storageUsedBytes: Long? = null,
    @SerialName("storage_quota_bytes") val storageQuotaBytes: Long? = null,
    @SerialName("storage_percentage_used") val storagePercentageUsed: Double? = null,
    @SerialName("recycle_bin_bytes") val recycleBinBytes: Long? = null,
    @SerialName("recycle_bin_item_count") val recycleBinItemCount: Int? = null,
    @SerialName("current_scope_total_bytes") val currentScopeTotalBytes: Long = 0,
    val entries: List<StorageMetricEntry> = emptyList(),
    val warnings: List<String> = emptyList(),
)

@Serializable
data class LibrarySyncStatus(
    val id: String,
    val title: String,
    @SerialName("server_relative_url") val serverRelativeUrl: String = "",
    @SerialName("is_default_documents") val isDefaultDocuments: Boolean = false,
    @SerialName("exclude_from_offline_client") val excludeFromOfflineClient: Boolean = false,
    @SerialName("sync_enabled") val syncEnabled: Boolean = true,
    @SerialName("views_total") val viewsTotal: Int = 0,
    @SerialName("views_hiding_shortcut") val viewsHidingShortcut: Int = 0,
    @SerialName("views_hiding_sync") val viewsHidingSync: Int = 0,
    @SerialName("shortcut_button_hidden") val shortcutButtonHidden: Boolean = false,
)

@Serializable
data class SiteSyncStatus(
    @SerialName("site_url") val siteUrl: String = "",
    @SerialName("site_title") val siteTitle: String = "",
    @SerialName("exclude_from_offline_client") val excludeFromOfflineClient: Boolean = false,
    @SerialName("sync_enabled") val syncEnabled: Boolean = true,
    @SerialName("members_can_share") val membersCanShare: Boolean = false,
    val libraries: List<LibrarySyncStatus> = emptyList(),
)

@Serializable
data class LibraryMemberRestrictionEntry(
    @SerialName("library_id") val libraryId: String = "",
    @SerialName("library_title") val libraryTitle: String = "",
    @SerialName("principal_name") val principalName: String = "",
    @SerialName("has_unique_permissions") val hasUniquePermissions: Boolean = false,
    @SerialName("member_roles") val memberRoles: List<String> = emptyList(),
    @SerialName("manage_lists_roles") val manageListsRoles: List<String> = emptyList(),
    @SerialName("can_manage_lists") val canManageLists: Boolean = false,
)

@Serializable
data class GroupMemberRestrictionEntry(
    @SerialName("group_id") val groupId: Long = 0,
    @SerialName("group_title") val groupTitle: String = "",
    val kind: String = "",
    val roles: List<String> = emptyList(),
    @SerialName("manage_lists_roles") val manageListsRoles: List<String> = emptyList(),
)

@Serializable
data class SiteMembersLibraryRestrictionStatus(
    @SerialName("site_url") val siteUrl: String = "",
    @SerialName("site_title") val siteTitle: String = "",
    @SerialName("member_group_title") val memberGroupTitle: String? = null,
    @SerialName("site_member_roles") val siteMemberRoles: List<String> = emptyList(),
    @SerialName("site_manage_lists_roles") val siteManageListsRoles: List<String> = emptyList(),
    @SerialName("site_can_manage_lists") val siteCanManageLists: Boolean = false,
    @SerialName("unrestricted_custom_groups") val unrestrictedCustomGroups: List<GroupMemberRestrictionEntry> = emptyList(),
    @SerialName("full_control_custom_groups") val fullControlCustomGroups: List<String> = emptyList(),
    @SerialName("unrestricted_unique_libraries") val unrestrictedUniqueLibraries: List<LibraryMemberRestrictionEntry> = emptyList(),
    val restricted: Boolean = false,
)

@Serializable
data class SitePoliciesReport(
    @SerialName("sync_status") val syncStatus: SiteSyncStatus,
    @SerialName("member_restriction") val memberRestriction: SiteMembersLibraryRestrictionStatus,
)

@Serializable
data class ExportedFileResult(
    val filename: String,
    val content: String,
    val rows: Int = 0,
)

@Serializable
data class AccessEmailResult(
    @SerialName("method_used") val methodUsed: String = "",
    @SerialName("fallback_note") val fallbackNote: String? = null,
    val to: List<String> = emptyList(),
    val cc: List<String> = emptyList(),
    val subject: String = "",
)

@Serializable
data class RecycleBinItem(
    val id: String,
    val title: String = "",
    @SerialName("leaf_name") val leafName: String = "",
    @SerialName("dir_name") val dirName: String = "",
    @SerialName("item_type") val itemType: Int = 0,
    @SerialName("item_type_label") val itemTypeLabel: String = "",
    @SerialName("is_folder") val isFolder: Boolean = false,
    @SerialName("item_state") val itemState: Int = 1,
    @SerialName("size_bytes") val sizeBytes: Long = 0,
    @SerialName("deleted_date") val deletedDate: String = "",
    @SerialName("deleted_by_name") val deletedByName: String = "",
    @SerialName("deleted_by_email") val deletedByEmail: String = "",
    @SerialName("author_name") val authorName: String = "",
)

@Serializable
data class RecycleBinReport(
    @SerialName("site_url") val siteUrl: String = "",
    val scope: String = "",
    @SerialName("total_items") val totalItems: Int = 0,
    @SerialName("total_size_bytes") val totalSizeBytes: Long = 0,
    val items: List<RecycleBinItem> = emptyList(),
)

@Serializable
data class RestoreResult(
    val restored: Int = 0,
    val failed: List<String> = emptyList(),
)

@Serializable
data class PermissionBitInfo(
    val name: String,
    @SerialName("label_es") val labelEs: String = "",
    @SerialName("label_en") val labelEn: String = "",
    @SerialName("is_high") val isHigh: Boolean = false,
    val bit: Int = 0,
)

@Serializable
data class RoleImportResult(
    @SerialName("applied_ops") val appliedOps: Int = 0,
    val warnings: List<String> = emptyList(),
)

@Serializable
data class MatrixPreview(
    @SerialName("specs_count") val specsCount: Int = 0,
    @SerialName("grants_count") val grantsCount: Int = 0,
    val libraries: List<String> = emptyList(),
    @SerialName("preview_paths") val previewPaths: List<String> = emptyList(),
)

@Serializable
data class MatrixApplyResult(
    @SerialName("applied_ops") val appliedOps: Int = 0,
)

@Serializable
data class StageMatrixResult(
    @SerialName("staged_ops") val stagedOps: Int = 0,
    @SerialName("total_queued") val totalQueued: Int = 0,
)

@Serializable
data class TransactionRecord(
    val id: Long,
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("actor_upn") val actorUpn: String = "",
    @SerialName("site_url") val siteUrl: String = "",
    @SerialName("site_title") val siteTitle: String = "",
    val source: String = "",
    val note: String? = null,
    val status: String = "",
    @SerialName("reverted_at") val revertedAt: String? = null,
    val summary: String = "",
)

@Serializable
data class TransactionOpRecord(
    val id: Long,
    @SerialName("transaction_id") val transactionId: Long,
    @SerialName("seq_order") val seqOrder: Int = 0,
    @SerialName("op_type") val opType: String = "",
    @SerialName("target_label") val targetLabel: String = "",
    val status: String = "",
    @SerialName("error_message") val errorMessage: String? = null,
)

@Serializable
data class ExecutedOpSummary(
    @SerialName("op_id") val opId: Long? = null,
    @SerialName("seq_order") val seqOrder: Int = 0,
    @SerialName("op_type") val opType: String = "",
    val target: String = "",
    val status: String = "",
    val error: String? = null,
)

@Serializable
data class RollbackResult(
    val transaction: TransactionRecord,
    @SerialName("reverted_ops") val revertedOps: List<ExecutedOpSummary> = emptyList(),
)

@Serializable
data class StagingItem(
    val index: Int = 0,
    @SerialName("op_type") val opType: String = "",
    val label: String = "",
    @SerialName("site_url") val siteUrl: String = "",
    @SerialName("is_destructive") val isDestructive: Boolean = false,
)

@Serializable
data class StagingApplyResult(
    @SerialName("transaction_id") val transactionId: Long? = null,
    val succeeded: Int = 0,
    val failed: Int = 0,
)
