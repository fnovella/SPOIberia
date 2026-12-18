package com.spoiberia.app.bridge

object SpoIberiaNative {
    init {
        System.loadLibrary("spoiberia")
    }

    external fun init(dataDir: String): String
    external fun authStatus(): String
    external fun startPkceLogin(tenantOrEmail: String, clientId: String): String
    external fun awaitPkceLogin(): String
    external fun cancelPkceLogin(): String
    external fun logout(): String

    external fun listSites(query: String): String
    external fun checkSite(siteUrl: String): String
    external fun siteAdmins(siteUrl: String): String

    external fun checkUserPermissions(
        siteUrl: String,
        user: String,
        includeFolders: Boolean,
        maxDepth: Int,
    ): String

    external fun listGroups(siteUrl: String): String
    external fun listGroupMembers(siteUrl: String, groupId: Long): String
    external fun searchUsers(siteUrl: String, query: String): String
    external fun addGroupMember(siteUrl: String, groupId: Long, loginName: String): String
    external fun removeGroupMember(siteUrl: String, groupId: Long, userId: Long): String

    external fun listLibraries(siteUrl: String): String
    external fun listFolders(siteUrl: String, library: String, relativePath: String): String
    external fun getFolderPermissions(
        siteUrl: String,
        library: String,
        relativePath: String,
    ): String
    external fun listRoles(siteUrl: String): String
    external fun grantFolderPermission(
        siteUrl: String,
        library: String,
        relativePath: String,
        groupId: Long,
        roleDefId: Long,
        copyParentRoles: Boolean,
    ): String
}
