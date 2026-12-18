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
)
