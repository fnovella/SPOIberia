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
            throw IllegalStateException(envelope.error ?: "Error desconocido en SPOIberia")
        }
        return envelope.data ?: throw IllegalStateException("Respuesta vacía de SPOIberia")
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
        includeFolders: Boolean,
        maxDepth: Int = 2,
    ): UserPermissionsReport = withContext(Dispatchers.IO) {
        decode(SpoIberiaNative.checkUserPermissions(siteUrl, user, includeFolders, maxDepth))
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
}
