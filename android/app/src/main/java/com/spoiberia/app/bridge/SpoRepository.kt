package com.spoiberia.app.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement

class SpoRepository {
    val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    private inline fun <reified T> decode(raw: String): T {
        val envelope = json.decodeFromString<NativeEnvelope<T>>(raw)
        if (!envelope.ok) {
            throw IllegalStateException(envelope.error ?: "Unknown error in SPOIberia")
        }
        return envelope.data ?: throw IllegalStateException("Empty response from SPOIberia")
    }

    suspend fun init(dataDir: String): Boolean = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.init(dataDir))
        true
    }

    suspend fun authStatus(): AuthStatus = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.authStatus())
    }

    suspend fun startPkceLogin(tenantOrEmail: String = "", clientId: String = ""): PkceStartResult =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.startPkceLogin(tenantOrEmail, clientId))
        }

    suspend fun awaitPkceLogin(): AuthStatus = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.awaitPkceLogin())
    }

    suspend fun cancelPkceLogin() = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.cancelPkceLogin())
    }

    suspend fun logout() = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.logout())
    }

    suspend fun listSites(query: String = ""): List<SiteItem> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.listSites(query))
    }

    suspend fun checkSite(siteUrl: String): SiteItem = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.checkSite(siteUrl))
    }

    suspend fun siteAdmins(siteUrl: String): SiteAdminsReport = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.siteAdmins(siteUrl))
    }

    suspend fun checkUserPermissions(
        siteUrl: String,
        user: String,
        library: String = "",
        relativePath: String = "",
        includeFolders: Boolean = true,
        includeInherited: Boolean = false,
        maxDepth: Int = 2,
    ): UserPermissionsReport = withContext(Dispatchers.IO) {
        decode(
            SpoIberiaNative.checkUserPermissions(
                siteUrl,
                user,
                library,
                relativePath,
                includeFolders,
                includeInherited,
                maxDepth,
            )
        )
    }

    suspend fun exportUserPermissions(
        siteUrl: String,
        user: String,
        library: String = "",
        relativePath: String = "",
        includeFolders: Boolean = true,
        includeInherited: Boolean = false,
        maxDepth: Int = 2,
        format: String = "csv",
    ): ExportedFileResult = withContext(Dispatchers.IO) {
        decode(
            SpoIberiaNative.exportUserPermissions(
                siteUrl,
                user,
                library,
                relativePath,
                includeFolders,
                includeInherited,
                maxDepth,
                format,
            )
        )
    }

    suspend fun sendAccessEmail(
        siteUrl: String,
        user: String,
        library: String = "",
        relativePath: String = "",
        includeFolders: Boolean = true,
        includeInherited: Boolean = false,
        maxDepth: Int = 2,
        langCode: String = "es",
        toOverride: String = "",
        ccCsv: String = "",
        subjectOverride: String = "",
    ): AccessEmailResult = withContext(Dispatchers.IO) {
        decode(
            SpoIberiaNative.sendAccessEmail(
                siteUrl,
                user,
                library,
                relativePath,
                includeFolders,
                includeInherited,
                maxDepth,
                langCode,
                toOverride,
                ccCsv,
                subjectOverride,
            )
        )
    }

    suspend fun listGroups(siteUrl: String): List<SpoGroup> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.listGroups(siteUrl))
    }

    suspend fun listGroupMembers(siteUrl: String, groupId: Long): List<SpoUser> =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.listGroupMembers(siteUrl, groupId))
        }

    suspend fun searchUsers(siteUrl: String, query: String): List<DirectoryUser> =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.searchUsers(siteUrl, query))
        }

    suspend fun addGroupMember(siteUrl: String, groupId: Long, loginName: String): SpoUser =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.addGroupMember(siteUrl, groupId, loginName))
        }

    suspend fun removeGroupMember(siteUrl: String, groupId: Long, userId: Long) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.removeGroupMember(siteUrl, groupId, userId))
        }

    suspend fun listLibraries(siteUrl: String): List<SpoLibrary> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.listLibraries(siteUrl))
    }

    suspend fun listFolders(
        siteUrl: String,
        library: String,
        relativePath: String = "",
    ): List<SpoFolder> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.listFolders(siteUrl, library, relativePath))
    }

    suspend fun getFolderPermissions(
        siteUrl: String,
        library: String,
        relativePath: String = "",
    ): ScopePermissions = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.getFolderPermissions(siteUrl, library, relativePath))
    }

    suspend fun listRoles(siteUrl: String): List<RoleDefinition> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.listRoles(siteUrl))
    }

    suspend fun grantFolderPermission(
        siteUrl: String,
        library: String,
        relativePath: String,
        groupId: Long,
        roleDefId: Long,
        copyParentRoles: Boolean,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.grantFolderPermission(
                siteUrl,
                library,
                relativePath,
                groupId,
                roleDefId,
                copyParentRoles,
            )
        )
    }

    suspend fun siteStorageMetrics(siteUrl: String): SiteStorageMetrics =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.siteStorageMetrics(siteUrl))
        }

    suspend fun createGroup(siteUrl: String, title: String, description: String): SpoGroup =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.createGroup(siteUrl, title, description))
        }

    suspend fun deleteGroup(siteUrl: String, groupId: Long) = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.deleteGroup(siteUrl, groupId))
    }

    suspend fun setGroupSiteRole(
        siteUrl: String,
        groupId: Long,
        roleDefId: Long,
        grant: Boolean,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.setGroupSiteRole(siteUrl, groupId, roleDefId, grant))
    }

    suspend fun addSiteAdmin(siteUrl: String, userIdentifier: String) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.addSiteAdmin(siteUrl, userIdentifier))
        }

    suspend fun removeSiteAdmin(siteUrl: String, userId: Long) = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.removeSiteAdmin(siteUrl, userId))
    }

    suspend fun createLibrary(siteUrl: String, title: String, description: String): SpoLibrary =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.createLibrary(siteUrl, title, description))
        }

    suspend fun deleteLibrary(siteUrl: String, libraryId: String, libraryTitle: String) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.deleteLibrary(siteUrl, libraryId, libraryTitle))
        }

    suspend fun createFolder(
        siteUrl: String,
        library: String,
        relativePath: String,
        folderName: String,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.createFolder(siteUrl, library, relativePath, folderName)
        )
    }

    suspend fun revokeFolderPermission(
        siteUrl: String,
        library: String,
        relativePath: String,
        principalId: Long,
        roleName: String = "",
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.revokeFolderPermission(
                siteUrl,
                library,
                relativePath,
                principalId,
                roleName,
            )
        )
    }

    suspend fun resetFolderInheritance(
        siteUrl: String,
        library: String,
        relativePath: String,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.resetFolderInheritance(siteUrl, library, relativePath)
        )
    }

    suspend fun breakFolderInheritance(
        siteUrl: String,
        library: String,
        relativePath: String,
        copyRoleAssignments: Boolean,
        clearSubscopes: Boolean,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.breakFolderInheritance(
                siteUrl,
                library,
                relativePath,
                copyRoleAssignments,
                clearSubscopes,
            )
        )
    }

    suspend fun getSitePolicies(siteUrl: String): SitePoliciesReport =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.getSitePolicies(siteUrl))
        }

    suspend fun setSiteOfflineSync(siteUrl: String, exclude: Boolean) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.setSiteOfflineSync(siteUrl, exclude))
        }

    suspend fun setLibraryOfflineSync(siteUrl: String, libraryId: String, exclude: Boolean) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.setLibraryOfflineSync(siteUrl, libraryId, exclude))
        }

    suspend fun setLibraryOneDriveShortcuts(
        siteUrl: String,
        libraryId: String,
        hideShortcut: Boolean,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.setLibraryOneDriveShortcuts(siteUrl, libraryId, hideShortcut)
        )
    }

    suspend fun setMembersCanShare(siteUrl: String, allow: Boolean) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.setMembersCanShare(siteUrl, allow))
        }

    suspend fun setMembersLibraryRestriction(siteUrl: String, restrict: Boolean) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.setMembersLibraryRestriction(siteUrl, restrict))
        }

    suspend fun exportGroupMembers(
        siteUrl: String,
        groupId: Long,
        format: String,
    ): ExportedFileResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.exportGroupMembers(siteUrl, groupId, format))
    }

    suspend fun listRecycleBin(siteUrl: String): RecycleBinReport =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.listRecycleBin(siteUrl))
        }

    suspend fun restoreRecycleBinItems(siteUrl: String, itemIds: List<String>): RestoreResult =
        withContext(Dispatchers.IO) {
            val idsJson = json.encodeToString(
                kotlinx.serialization.builtins.ListSerializer(
                    kotlinx.serialization.serializer<String>()
                ),
                itemIds,
            )
            decode(SpoIberiaNative.restoreRecycleBinItems(siteUrl, idsJson))
        }

    suspend fun listPermissionBits(): List<PermissionBitInfo> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.listPermissionBits())
    }

    suspend fun createRoleDefinition(
        siteUrl: String,
        name: String,
        description: String,
        order: Int,
        high: Long,
        low: Long,
    ): RoleDefinition = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.createRoleDefinition(siteUrl, name, description, order, high, low))
    }

    suspend fun updateRoleDefinition(
        siteUrl: String,
        roleDefId: Long,
        name: String,
        description: String,
        order: Int,
        high: Long,
        low: Long,
    ) = withContext(Dispatchers.IO) {
        decode<JsonElement>(
            SpoIberiaNative.updateRoleDefinition(
                siteUrl,
                roleDefId,
                name,
                description,
                order,
                high,
                low,
            )
        )
    }

    suspend fun deleteRoleDefinition(siteUrl: String, roleDefId: Long) =
        withContext(Dispatchers.IO) {
            decode<JsonElement>(SpoIberiaNative.deleteRoleDefinition(siteUrl, roleDefId))
        }

    suspend fun exportRoleDefinitions(
        siteUrl: String,
        includeBuiltin: Boolean = false,
    ): ExportedFileResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.exportRoleDefinitions(siteUrl, includeBuiltin))
    }

    suspend fun importRoleDefinitions(
        siteUrl: String,
        jsonContent: String,
        updateExisting: Boolean = true,
    ): RoleImportResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.importRoleDefinitions(siteUrl, jsonContent, updateExisting))
    }

    suspend fun exportLibraryMatrix(
        siteUrl: String,
        library: String,
        format: String,
    ): ExportedFileResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.exportLibraryMatrix(siteUrl, library, format))
    }

    suspend fun previewMatrixImport(content: String, format: String): MatrixPreview =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.previewMatrixImport(content, format))
        }

    suspend fun applyMatrixImport(
        siteUrl: String,
        content: String,
        format: String,
    ): MatrixApplyResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.applyMatrixImport(siteUrl, content, format))
    }

    suspend fun stageMatrixImport(
        siteUrl: String,
        content: String,
        format: String,
    ): StageMatrixResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.stageMatrixImport(siteUrl, content, format))
    }

    suspend fun listTransactions(siteUrl: String = "", limit: Int = 50): List<TransactionRecord> =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.listTransactions(siteUrl, limit))
        }

    suspend fun getTransactionOps(txId: Long): List<TransactionOpRecord> =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.getTransactionOps(txId))
        }

    suspend fun revertTransaction(txId: Long): RollbackResult = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.revertTransaction(txId))
    }

    suspend fun revertOperation(txId: Long, opId: Long): RollbackResult =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.revertOperation(txId, opId))
        }

    suspend fun stagingList(langCode: String): List<StagingItem> = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.stagingList(langCode))
    }

    suspend fun stagingRemove(index: Int) = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.stagingRemove(index))
    }

    suspend fun stagingClear() = withContext(Dispatchers.IO) {
        decode<JsonElement>(SpoIberiaNative.stagingClear())
    }

    suspend fun stagingApply(siteUrl: String, note: String = ""): StagingApplyResult =
        withContext(Dispatchers.IO) {
            decode(SpoIberiaNative.stagingApply(siteUrl, note))
        }
}
