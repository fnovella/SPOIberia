package com.spoiberia.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.HelpOutline
import androidx.compose.material.icons.automirrored.filled.LibraryBooks
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.CreateNewFolder
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.LinkOff
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.Storage
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.bridge.DirectoryUser
import com.spoiberia.app.bridge.RoleAssignment
import com.spoiberia.app.bridge.RoleDefinition
import com.spoiberia.app.bridge.ScopePermissions
import com.spoiberia.app.bridge.SiteAdminsReport
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SiteStorageMetrics
import com.spoiberia.app.bridge.SpoFolder
import com.spoiberia.app.bridge.SpoGroup
import com.spoiberia.app.bridge.SpoLibrary
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.bridge.SpoUser
import com.spoiberia.app.bridge.UserPermissionsReport
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch
import java.util.Locale

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun LibrariesFoldersTab(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var libraries by remember { mutableStateOf<List<SpoLibrary>>(emptyList()) }
    var selectedLib by remember { mutableStateOf<SpoLibrary?>(null) }
    var currentPath by remember { mutableStateOf("") }
    var folders by remember { mutableStateOf<List<SpoFolder>>(emptyList()) }
    var scopePerms by remember { mutableStateOf<ScopePermissions?>(null) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    var showGrantDialog by remember { mutableStateOf(false) }
    var showCreateLibraryDialog by remember { mutableStateOf(false) }
    var showCreateFolderDialog by remember { mutableStateOf(false) }
    var showBreakDialog by remember { mutableStateOf(false) }
    var showResetDialog by remember { mutableStateOf(false) }
    var assignmentToRevoke by remember { mutableStateOf<RoleAssignment?>(null) }
    var libraryToDelete by remember { mutableStateOf<SpoLibrary?>(null) }

    fun loadLibraries() {
        scope.launch {
            loading = true
            error = null
            try {
                libraries = repo.listLibraries(site.url)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.folders_error_loading_libraries)
            } finally {
                loading = false
            }
        }
    }

    fun loadPath(lib: SpoLibrary, path: String) {
        selectedLib = lib
        currentPath = path
        scope.launch {
            loading = true
            error = null
            try {
                folders = repo.listFolders(site.url, lib.title, path)
                scopePerms = repo.getFolderPermissions(site.url, lib.title, path)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.folders_error_loading_folders)
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(site.url) { loadLibraries() }

    BackHandler(enabled = selectedLib != null) {
        val lib = selectedLib!!
        if (currentPath.isEmpty()) {
            selectedLib = null
        } else {
            val parent = currentPath.substringBeforeLast('/', "")
            loadPath(lib, parent)
        }
    }

    if (selectedLib == null) {
        when {
            loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            error != null -> Text(error ?: "", color = MaterialTheme.colorScheme.error)
            else -> {
                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    item {
                        Spacer(Modifier.height(6.dp))
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.End,
                        ) {
                            Button(onClick = { showCreateLibraryDialog = true }) {
                                Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(4.dp))
                                Text(str(R.string.folders_new_library))
                            }
                        }
                    }
                    items(libraries, key = { it.id }) { lib ->
                        Card(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { loadPath(lib, "") },
                        ) {
                            Row(
                                modifier = Modifier.padding(14.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(Icons.AutoMirrored.Filled.LibraryBooks, contentDescription = null)
                                Spacer(Modifier.width(12.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(lib.title, fontWeight = FontWeight.SemiBold)
                                    Text(
                                        str(R.string.folders_item_count, lib.itemCount),
                                        style = MaterialTheme.typography.bodySmall,
                                    )
                                }
                                if (!lib.isDefaultDocuments) {
                                    IconButton(onClick = { libraryToDelete = lib }) {
                                        Icon(
                                            Icons.Default.Delete,
                                            contentDescription = str(R.string.folders_delete_library_action),
                                            tint = MaterialTheme.colorScheme.error,
                                        )
                                    }
                                }
                            }
                        }
                    }
                    item { Spacer(Modifier.height(16.dp)) }
                }
            }
        }

        if (showCreateLibraryDialog) {
            CreateNamedItemDialog(
                dialogTitle = str(R.string.folders_create_library_title),
                nameLabel = str(R.string.folders_library_title_label),
                descriptionLabel = str(R.string.groups_description_label),
                onDismiss = { showCreateLibraryDialog = false },
                onConfirm = { title, desc ->
                    showCreateLibraryDialog = false
                    scope.launch {
                        try {
                            repo.createLibrary(site.url, title, desc)
                            onMessage(res.getString(R.string.folders_library_created, title))
                            loadLibraries()
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
            )
        }

        libraryToDelete?.let { target ->
            AlertDialog(
                onDismissRequest = { libraryToDelete = null },
                title = { Text(str(R.string.folders_delete_library_title)) },
                text = { Text(str(R.string.folders_delete_library_message, target.title, target.itemCount)) },
                confirmButton = {
                    TextButton(onClick = {
                        libraryToDelete = null
                        scope.launch {
                            try {
                                repo.deleteLibrary(site.url, target.id, target.title)
                                onMessage(res.getString(R.string.folders_library_deleted, target.title))
                                loadLibraries()
                            } catch (e: Exception) {
                                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                            }
                        }
                    }) {
                        Text(str(R.string.folders_delete_library_action), color = MaterialTheme.colorScheme.error)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { libraryToDelete = null }) {
                        Text(str(R.string.action_cancel))
                    }
                },
            )
        }
    } else {
        val lib = selectedLib!!
        val targetLabel = if (currentPath.isEmpty()) lib.title else "${lib.title}/$currentPath"
        Column(Modifier.fillMaxSize()) {
            Spacer(Modifier.height(6.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                TextButton(onClick = {
                    if (currentPath.isEmpty()) {
                        selectedLib = null
                    } else {
                        val parent = currentPath.substringBeforeLast('/', "")
                        loadPath(lib, parent)
                    }
                }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = null)
                    Spacer(Modifier.width(4.dp))
                    Text(
                        if (currentPath.isEmpty()) {
                            str(R.string.folders_back_libraries)
                        } else {
                            str(R.string.folders_back_up)
                        }
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = { showCreateFolderDialog = true }) {
                        Icon(
                            Icons.Default.CreateNewFolder,
                            contentDescription = str(R.string.folders_new_folder),
                        )
                    }
                    Button(onClick = { showGrantDialog = true }) {
                        Text(str(R.string.folders_grant_permission))
                    }
                }
            }

            Text(
                text = targetLabel,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
            )

            scopePerms?.let { sp ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = if (sp.hasUniquePermissions) {
                            str(R.string.folders_unique_permissions)
                        } else {
                            str(R.string.folders_inherits_permissions)
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                    if (sp.hasUniquePermissions) {
                        TextButton(onClick = { showResetDialog = true }) {
                            Icon(Icons.Default.Restore, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text(str(R.string.folders_reset_inheritance))
                        }
                    } else {
                        TextButton(onClick = { showBreakDialog = true }) {
                            Icon(Icons.Default.LinkOff, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text(str(R.string.folders_break_inheritance))
                        }
                    }
                }
            }

            Spacer(Modifier.height(8.dp))

            if (loading) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            } else if (error != null) {
                Text(error ?: "", color = MaterialTheme.colorScheme.error)
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    scopePerms?.let { sp ->
                        if (sp.assignments.isNotEmpty()) {
                            item {
                                Text(
                                    str(R.string.folders_current_permissions, sp.assignments.size),
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                            items(sp.assignments) { a ->
                                Card(
                                    colors = CardDefaults.cardColors(
                                        containerColor = MaterialTheme.colorScheme.surfaceVariant
                                    ),
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(10.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                    ) {
                                        Column(Modifier.weight(1f)) {
                                            Text(a.principalTitle, fontWeight = FontWeight.Medium)
                                            Text(
                                                a.roles.joinToString(", "),
                                                style = MaterialTheme.typography.bodySmall,
                                            )
                                        }
                                        if (sp.hasUniquePermissions) {
                                            IconButton(onClick = { assignmentToRevoke = a }) {
                                                Icon(
                                                    Icons.Default.Delete,
                                                    contentDescription = str(R.string.folders_revoke_title),
                                                    tint = MaterialTheme.colorScheme.error,
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    item {
                        Text(
                            str(R.string.folders_subfolders_header, folders.size),
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                    items(folders, key = { it.serverRelativeUrl }) { f ->
                        Card(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { loadPath(lib, f.relativePath) },
                        ) {
                            Row(
                                modifier = Modifier.padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(Icons.Default.Folder, contentDescription = null)
                                Spacer(Modifier.width(10.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(f.name, fontWeight = FontWeight.Medium)
                                    Text(
                                        if (f.hasUniqueRoleAssignments) {
                                            str(R.string.folders_unique_permissions)
                                        } else {
                                            str(R.string.folders_inherited)
                                        },
                                        style = MaterialTheme.typography.bodySmall,
                                    )
                                }
                            }
                        }
                    }
                    item { Spacer(Modifier.height(16.dp)) }
                }
            }
        }

        if (showCreateFolderDialog) {
            CreateNamedItemDialog(
                dialogTitle = str(R.string.folders_create_folder_title),
                nameLabel = str(R.string.folders_folder_name_label),
                descriptionLabel = null,
                onDismiss = { showCreateFolderDialog = false },
                onConfirm = { name, _ ->
                    showCreateFolderDialog = false
                    scope.launch {
                        try {
                            repo.createFolder(site.url, lib.title, currentPath, name)
                            onMessage(res.getString(R.string.folders_folder_created, name))
                            loadPath(lib, currentPath)
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
            )
        }

        if (showBreakDialog) {
            BreakInheritanceDialog(
                onDismiss = { showBreakDialog = false },
                onConfirm = { copyRoles, clearSubscopes ->
                    showBreakDialog = false
                    scope.launch {
                        try {
                            repo.breakFolderInheritance(
                                site.url,
                                lib.title,
                                currentPath,
                                copyRoles,
                                clearSubscopes,
                            )
                            onMessage(res.getString(R.string.folders_inheritance_broken))
                            loadPath(lib, currentPath)
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
            )
        }

        if (showResetDialog) {
            AlertDialog(
                onDismissRequest = { showResetDialog = false },
                title = { Text(str(R.string.folders_reset_dialog_title)) },
                text = { Text(str(R.string.folders_reset_dialog_message, targetLabel)) },
                confirmButton = {
                    TextButton(onClick = {
                        showResetDialog = false
                        scope.launch {
                            try {
                                repo.resetFolderInheritance(site.url, lib.title, currentPath)
                                onMessage(res.getString(R.string.folders_inheritance_reset))
                                loadPath(lib, currentPath)
                            } catch (e: Exception) {
                                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                            }
                        }
                    }) {
                        Text(str(R.string.folders_reset_inheritance))
                    }
                },
                dismissButton = {
                    TextButton(onClick = { showResetDialog = false }) {
                        Text(str(R.string.action_cancel))
                    }
                },
            )
        }

        assignmentToRevoke?.let { target ->
            AlertDialog(
                onDismissRequest = { assignmentToRevoke = null },
                title = { Text(str(R.string.folders_revoke_title)) },
                text = { Text(str(R.string.folders_revoke_message, target.principalTitle)) },
                confirmButton = {
                    TextButton(onClick = {
                        assignmentToRevoke = null
                        scope.launch {
                            try {
                                repo.revokeFolderPermission(
                                    site.url,
                                    lib.title,
                                    currentPath,
                                    target.principalId,
                                    "",
                                )
                                onMessage(res.getString(R.string.folders_permission_revoked))
                                loadPath(lib, currentPath)
                            } catch (e: Exception) {
                                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                            }
                        }
                    }) {
                        Text(str(R.string.action_remove), color = MaterialTheme.colorScheme.error)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { assignmentToRevoke = null }) {
                        Text(str(R.string.action_cancel))
                    }
                },
            )
        }

        if (showGrantDialog) {
            GrantPermissionDialog(
                repo = repo,
                siteUrl = site.url,
                targetLabel = targetLabel,
                onDismiss = { showGrantDialog = false },
                onConfirm = { groupId, roleDefId, copyParent ->
                    showGrantDialog = false
                    scope.launch {
                        try {
                            repo.grantFolderPermission(
                                site.url,
                                lib.title,
                                currentPath,
                                groupId,
                                roleDefId,
                                copyParent,
                            )
                            onMessage(res.getString(R.string.folders_permission_granted))
                            loadPath(lib, currentPath)
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
            )
        }
    }
}

@Composable
private fun BreakInheritanceDialog(
    onDismiss: () -> Unit,
    onConfirm: (copyRoleAssignments: Boolean, clearSubscopes: Boolean) -> Unit,
) {
    var copyRoles by remember { mutableStateOf(true) }
    var clearSubscopes by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.folders_break_dialog_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = copyRoles, onCheckedChange = { copyRoles = it })
                    Text(
                        str(R.string.folders_copy_parent_roles),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = clearSubscopes, onCheckedChange = { clearSubscopes = it })
                    Text(
                        str(R.string.folders_clear_subscopes),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onConfirm(copyRoles, clearSubscopes) }) {
                Text(str(R.string.action_apply))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(str(R.string.action_cancel)) }
        },
    )
}

@Composable
private fun GrantPermissionDialog(
    repo: SpoRepository,
    siteUrl: String,
    targetLabel: String,
    onDismiss: () -> Unit,
    onConfirm: (groupId: Long, roleDefId: Long, copyParentRoles: Boolean) -> Unit,
) {
    var groups by remember { mutableStateOf<List<SpoGroup>>(emptyList()) }
    var roles by remember { mutableStateOf<List<RoleDefinition>>(emptyList()) }
    var selectedGroup by remember { mutableStateOf<SpoGroup?>(null) }
    var selectedRole by remember { mutableStateOf<RoleDefinition?>(null) }
    var copyParentRoles by remember { mutableStateOf(true) }
    var expandGroups by remember { mutableStateOf(false) }
    var expandRoles by remember { mutableStateOf(false) }

    LaunchedEffect(siteUrl) {
        runCatching {
            groups = repo.listGroups(siteUrl)
            roles = repo.listRoles(siteUrl).filter { !it.hidden }
            selectedGroup = groups.firstOrNull()
            selectedRole = roles.firstOrNull()
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.folders_grant_dialog_title, targetLabel)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Box {
                    OutlinedButton(
                        onClick = { expandGroups = true },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(selectedGroup?.title ?: str(R.string.folders_select_group))
                    }
                    DropdownMenu(expanded = expandGroups, onDismissRequest = { expandGroups = false }) {
                        groups.forEach { g ->
                            DropdownMenuItem(
                                text = { Text(g.title) },
                                onClick = {
                                    selectedGroup = g
                                    expandGroups = false
                                },
                            )
                        }
                    }
                }

                Box {
                    OutlinedButton(
                        onClick = { expandRoles = true },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(selectedRole?.name ?: str(R.string.folders_select_role))
                    }
                    DropdownMenu(expanded = expandRoles, onDismissRequest = { expandRoles = false }) {
                        roles.forEach { r ->
                            DropdownMenuItem(
                                text = { Text(r.name) },
                                onClick = {
                                    selectedRole = r
                                    expandRoles = false
                                },
                            )
                        }
                    }
                }

                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = copyParentRoles, onCheckedChange = { copyParentRoles = it })
                    Text(
                        str(R.string.folders_copy_parent_roles),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = selectedGroup != null && selectedRole != null,
                onClick = {
                    onConfirm(selectedGroup!!.id, selectedRole!!.id, copyParentRoles)
                },
            ) {
                Text(str(R.string.action_apply))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(str(R.string.action_cancel)) }
        },
    )
}
