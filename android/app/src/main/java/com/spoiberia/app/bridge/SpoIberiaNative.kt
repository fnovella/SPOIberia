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
    external fun siteStorageMetrics(siteUrl: String): String

    external fun checkUserPermissions(
        siteUrl: String,
        user: String,
        library: String,
        relativePath: String,
        includeFolders: Boolean,
        includeInherited: Boolean,
        maxDepth: Int,
    ): String

    external fun exportUserPermissions(
        siteUrl: String,
        user: String,
        library: String,
        relativePath: String,
        includeFolders: Boolean,
        includeInherited: Boolean,
        maxDepth: Int,
        format: String,
    ): String

    external fun sendAccessEmail(
        siteUrl: String,
        user: String,
        library: String,
        relativePath: String,
        includeFolders: Boolean,
        includeInherited: Boolean,
        maxDepth: Int,
        langCode: String,
        toOverride: String,
        ccCsv: String,
        subjectOverride: String,
    ): String

    external fun listGroups(siteUrl: String): String
    external fun listGroupMembers(siteUrl: String, groupId: Long): String
    external fun searchUsers(siteUrl: String, query: String): String
    external fun addGroupMember(siteUrl: String, groupId: Long, loginName: String): String
    external fun removeGroupMember(siteUrl: String, groupId: Long, userId: Long): String
    external fun createGroup(siteUrl: String, title: String, description: String): String
    external fun deleteGroup(siteUrl: String, groupId: Long): String
    external fun setGroupSiteRole(
        siteUrl: String,
        groupId: Long,
        roleDefId: Long,
        grant: Boolean,
    ): String
    external fun addSiteAdmin(siteUrl: String, userIdentifier: String): String
    external fun removeSiteAdmin(siteUrl: String, userId: Long): String
    external fun exportGroupMembers(siteUrl: String, groupId: Long, format: String): String

    external fun listLibraries(siteUrl: String): String
    external fun createLibrary(siteUrl: String, title: String, description: String): String
    external fun deleteLibrary(siteUrl: String, libraryId: String, libraryTitle: String): String
    external fun listFolders(siteUrl: String, library: String, relativePath: String): String
    external fun createFolder(
        siteUrl: String,
        library: String,
        relativePath: String,
        folderName: String,
    ): String
    external fun getFolderPermissions(
        siteUrl: String,
        library: String,
        relativePath: String,
    ): String
    external fun listRoles(siteUrl: String): String
    external fun listPermissionBits(): String
    external fun createRoleDefinition(
        siteUrl: String,
        name: String,
        description: String,
        order: Int,
        high: Long,
        low: Long,
    ): String
    external fun updateRoleDefinition(
        siteUrl: String,
        roleDefId: Long,
        name: String,
        description: String,
        order: Int,
        high: Long,
        low: Long,
    ): String
    external fun deleteRoleDefinition(siteUrl: String, roleDefId: Long): String
    external fun exportRoleDefinitions(siteUrl: String, includeBuiltin: Boolean): String
    external fun importRoleDefinitions(
        siteUrl: String,
        jsonContent: String,
        updateExisting: Boolean,
    ): String

    external fun grantFolderPermission(
        siteUrl: String,
        library: String,
        relativePath: String,
        groupId: Long,
        roleDefId: Long,
        copyParentRoles: Boolean,
    ): String
    external fun revokeFolderPermission(
        siteUrl: String,
        library: String,
        relativePath: String,
        principalId: Long,
        roleName: String,
    ): String
    external fun resetFolderInheritance(
        siteUrl: String,
        library: String,
        relativePath: String,
    ): String
    external fun breakFolderInheritance(
        siteUrl: String,
        library: String,
        relativePath: String,
        copyRoleAssignments: Boolean,
        clearSubscopes: Boolean,
    ): String

    external fun getSitePolicies(siteUrl: String): String
    external fun setSiteOfflineSync(siteUrl: String, exclude: Boolean): String
    external fun setLibraryOfflineSync(siteUrl: String, libraryId: String, exclude: Boolean): String
    external fun setLibraryOneDriveShortcuts(
        siteUrl: String,
        libraryId: String,
        hideShortcut: Boolean,
    ): String
    external fun setMembersCanShare(siteUrl: String, allow: Boolean): String
    external fun setMembersLibraryRestriction(siteUrl: String, restrict: Boolean): String

    external fun listRecycleBin(siteUrl: String): String
    external fun restoreRecycleBinItems(siteUrl: String, itemIdsJson: String): String

    external fun exportLibraryMatrix(siteUrl: String, library: String, format: String): String
    external fun previewMatrixImport(content: String, format: String): String
    external fun applyMatrixImport(siteUrl: String, content: String, format: String): String
    external fun stageMatrixImport(siteUrl: String, content: String, format: String): String

    external fun listTransactions(siteUrl: String, limit: Int): String
    external fun getTransactionOps(txId: Long): String
    external fun revertTransaction(txId: Long): String
    external fun revertOperation(txId: Long, opId: Long): String

    external fun stagingList(langCode: String): String
    external fun stagingRemove(index: Int): String
    external fun stagingClear(): String
    external fun stagingApply(siteUrl: String, note: String): String
}
