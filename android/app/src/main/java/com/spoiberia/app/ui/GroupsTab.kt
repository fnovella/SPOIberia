package com.spoiberia.app.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.material.icons.filled.Download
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
import androidx.compose.ui.platform.LocalContext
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
internal fun GroupsTab(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var groups by remember { mutableStateOf<List<SpoGroup>>(emptyList()) }
    var selectedGroup by remember { mutableStateOf<SpoGroup?>(null) }
    var viewingSca by remember { mutableStateOf(false) }
    var members by remember { mutableStateOf<List<SpoUser>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    var showAddDialog by remember { mutableStateOf(false) }
    var showCreateGroupDialog by remember { mutableStateOf(false) }
    var showEditRolesDialog by remember { mutableStateOf(false) }
    var showDeleteGroupDialog by remember { mutableStateOf(false) }
    var userToRemove by remember { mutableStateOf<SpoUser?>(null) }
    var pendingExportContent by remember { mutableStateOf<String?>(null) }

    val exportLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("*/*")
    ) { uri ->
        val content = pendingExportContent
        pendingExportContent = null
        if (uri != null && content != null) {
            scope.launch {
                try {
                    writeTextToUri(context, uri, content)
                    onMessage(res.getString(R.string.export_saved_ok))
                } catch (e: Exception) {
                    onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                }
            }
        }
    }

    fun exportMembers(groupId: Long, format: String) {
        scope.launch {
            try {
                val exported = repo.exportGroupMembers(site.url, groupId, format)
                pendingExportContent = exported.content
                exportLauncher.launch(exported.filename)
            } catch (e: Exception) {
                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
            }
        }
    }

    fun loadGroups() {
        scope.launch {
            loading = true
            error = null
            try {
                groups = repo.listGroups(site.url)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.groups_error_loading)
            } finally {
                loading = false
            }
        }
    }

    fun openGroup(g: SpoGroup) {
        viewingSca = false
        selectedGroup = g
        scope.launch {
            loading = true
            error = null
            try {
                members = repo.listGroupMembers(site.url, g.id)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.groups_error_loading_members)
            } finally {
                loading = false
            }
        }
    }

    fun openSca() {
        selectedGroup = null
        viewingSca = true
        scope.launch {
            loading = true
            error = null
            try {
                members = repo.siteAdmins(site.url).siteCollectionAdmins
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.summary_error_loading)
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(site.url) { loadGroups() }

    BackHandler(enabled = viewingSca || selectedGroup != null) {
        viewingSca = false
        selectedGroup = null
        loadGroups()
    }

    if (viewingSca || selectedGroup != null) {
        val g = selectedGroup
        val headerTitle = if (viewingSca) str(R.string.groups_sca_title) else g!!.title
        Column(Modifier.fillMaxSize()) {
            Spacer(Modifier.height(6.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                TextButton(onClick = {
                    viewingSca = false
                    selectedGroup = null
                    loadGroups()
                }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = null)
                    Spacer(Modifier.width(4.dp))
                    Text(str(R.string.groups_back_label))
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (!viewingSca && g != null) {
                        OutlinedButton(onClick = { showEditRolesDialog = true }) {
                            Icon(Icons.Default.Shield, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text(str(R.string.groups_edit_roles))
                        }
                        Spacer(Modifier.width(6.dp))
                        if (g.kind.equals("Custom", ignoreCase = true)) {
                            IconButton(onClick = { showDeleteGroupDialog = true }) {
                                Icon(
                                    Icons.Default.Delete,
                                    contentDescription = str(R.string.groups_delete_action),
                                    tint = MaterialTheme.colorScheme.error,
                                )
                            }
                        }
                    }
                    Button(onClick = { showAddDialog = true }) {
                        Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(4.dp))
                        Text(str(R.string.action_add))
                    }
                }
            }
            Text(headerTitle, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            if (!viewingSca && g != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { exportMembers(g.id, "csv") }) {
                        Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("CSV")
                    }
                    OutlinedButton(onClick = { exportMembers(g.id, "json") }) {
                        Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("JSON")
                    }
                }
            }
            Spacer(Modifier.height(8.dp))

            if (loading) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(members, key = { it.id }) { m ->
                        Card(Modifier.fillMaxWidth()) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Column(Modifier.weight(1f)) {
                                    Text(m.title, fontWeight = FontWeight.Medium)
                                    val idStr = m.bestIdentifier()
                                    if (idStr.isNotBlank()) {
                                        Text(idStr, style = MaterialTheme.typography.bodySmall)
                                    }
                                }
                                IconButton(onClick = { userToRemove = m }) {
                                    Icon(
                                        Icons.Default.Delete,
                                        contentDescription = str(R.string.action_remove),
                                        tint = MaterialTheme.colorScheme.error,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        if (showAddDialog) {
            AddMemberDialog(
                repo = repo,
                siteUrl = site.url,
                groupTitle = headerTitle,
                onDismiss = { showAddDialog = false },
                onConfirmAdd = { identifier ->
                    showAddDialog = false
                    scope.launch {
                        try {
                            if (viewingSca) {
                                repo.addSiteAdmin(site.url, identifier)
                                onMessage(res.getString(R.string.groups_sca_added))
                                openSca()
                            } else if (g != null) {
                                repo.addGroupMember(site.url, g.id, identifier)
                                onMessage(res.getString(R.string.groups_member_added, g.title))
                                openGroup(g)
                            }
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
            )
        }

        if (showEditRolesDialog && g != null) {
            EditGroupRolesDialog(
                repo = repo,
                siteUrl = site.url,
                group = g,
                onDismiss = { showEditRolesDialog = false },
                onApply = { updatedRoles ->
                    showEditRolesDialog = false
                    selectedGroup = g.copy(permissionLevels = updatedRoles)
                    onMessage(res.getString(R.string.groups_roles_updated))
                },
                onError = { err ->
                    onMessage(res.getString(R.string.error_prefix, err))
                },
            )
        }

        if (showDeleteGroupDialog && g != null) {
            AlertDialog(
                onDismissRequest = { showDeleteGroupDialog = false },
                title = { Text(str(R.string.groups_delete_dialog_title)) },
                text = { Text(str(R.string.groups_delete_dialog_message, g.title)) },
                confirmButton = {
                    TextButton(onClick = {
                        showDeleteGroupDialog = false
                        scope.launch {
                            try {
                                repo.deleteGroup(site.url, g.id)
                                onMessage(res.getString(R.string.groups_deleted, g.title))
                                selectedGroup = null
                                loadGroups()
                            } catch (e: Exception) {
                                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                            }
                        }
                    }) {
                        Text(str(R.string.groups_delete_action), color = MaterialTheme.colorScheme.error)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { showDeleteGroupDialog = false }) {
                        Text(str(R.string.action_cancel))
                    }
                },
            )
        }

        userToRemove?.let { victim ->
            AlertDialog(
                onDismissRequest = { userToRemove = null },
                title = { Text(str(R.string.groups_remove_dialog_title)) },
                text = {
                    Text(
                        if (viewingSca) {
                            str(R.string.groups_sca_remove_message, victim.title)
                        } else {
                            str(R.string.groups_remove_dialog_message, victim.title, g?.title ?: "")
                        }
                    )
                },
                confirmButton = {
                    TextButton(onClick = {
                        userToRemove = null
                        scope.launch {
                            try {
                                if (viewingSca) {
                                    repo.removeSiteAdmin(site.url, victim.id)
                                    onMessage(res.getString(R.string.groups_sca_removed))
                                    openSca()
                                } else if (g != null) {
                                    repo.removeGroupMember(site.url, g.id, victim.id)
                                    onMessage(res.getString(R.string.groups_member_removed, g.title))
                                    openGroup(g)
                                }
                            } catch (e: Exception) {
                                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                            }
                        }
                    }) {
                        Text(str(R.string.action_remove), color = MaterialTheme.colorScheme.error)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { userToRemove = null }) { Text(str(R.string.action_cancel)) }
                },
            )
        }
    } else {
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
                            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                        ) {
                            OutlinedButton(onClick = { exportMembers(0L, "csv") }) {
                                Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("CSV")
                            }
                            OutlinedButton(onClick = { exportMembers(0L, "json") }) {
                                Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("JSON")
                            }
                            Button(onClick = { showCreateGroupDialog = true }) {
                                Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(4.dp))
                                Text(str(R.string.groups_new_button))
                            }
                        }
                    }
                    item {
                        Card(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { openSca() },
                            colors = CardDefaults.cardColors(
                                containerColor = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.4f)
                            ),
                        ) {
                            Row(
                                modifier = Modifier.padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(
                                    Icons.Default.AdminPanelSettings,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.primary,
                                )
                                Spacer(Modifier.width(10.dp))
                                Column {
                                    Text(str(R.string.groups_sca_title), fontWeight = FontWeight.SemiBold)
                                    Text(
                                        str(R.string.groups_sca_subtitle),
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                    items(groups, key = { it.id }) { g ->
                        Card(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { openGroup(g) },
                        ) {
                            Column(Modifier.padding(12.dp)) {
                                Text(g.title, fontWeight = FontWeight.SemiBold)
                                if (g.permissionLevels.isNotEmpty()) {
                                    Text(
                                        str(R.string.groups_site_roles, g.permissionLevels.joinToString(", ")),
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                }
                            }
                        }
                    }
                    item { Spacer(Modifier.height(16.dp)) }
                }
            }
        }

        if (showCreateGroupDialog) {
            CreateNamedItemDialog(
                dialogTitle = str(R.string.groups_create_dialog_title),
                nameLabel = str(R.string.groups_title_label),
                descriptionLabel = str(R.string.groups_description_label),
                onDismiss = { showCreateGroupDialog = false },
                onConfirm = { title, desc ->
                    showCreateGroupDialog = false
                    scope.launch {
                        try {
                            repo.createGroup(site.url, title, desc)
                            onMessage(res.getString(R.string.groups_created, title))
                            loadGroups()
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
private fun EditGroupRolesDialog(
    repo: SpoRepository,
    siteUrl: String,
    group: SpoGroup,
    onDismiss: () -> Unit,
    onApply: (List<String>) -> Unit,
    onError: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var roles by remember { mutableStateOf<List<RoleDefinition>>(emptyList()) }
    var selectedNames by remember { mutableStateOf(group.permissionLevels.toSet()) }
    var saving by remember { mutableStateOf(false) }

    LaunchedEffect(siteUrl) {
        runCatching {
            roles = repo.listRoles(siteUrl).filter { !it.hidden }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.groups_edit_roles_title, group.title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                roles.forEach { role ->
                    val checked = selectedNames.contains(role.name)
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = !saving) {
                                selectedNames = if (checked) {
                                    selectedNames - role.name
                                } else {
                                    selectedNames + role.name
                                }
                            },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(
                            checked = checked,
                            enabled = !saving,
                            onCheckedChange = { isChecked ->
                                selectedNames = if (isChecked) {
                                    selectedNames + role.name
                                } else {
                                    selectedNames - role.name
                                }
                            },
                        )
                        Text(role.name, style = MaterialTheme.typography.bodyMedium)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !saving && roles.isNotEmpty(),
                onClick = {
                    saving = true
                    scope.launch {
                        try {
                            val original = group.permissionLevels.toSet()
                            roles.forEach { r ->
                                val had = original.contains(r.name)
                                val wants = selectedNames.contains(r.name)
                                if (had != wants) {
                                    repo.setGroupSiteRole(siteUrl, group.id, r.id, wants)
                                }
                            }
                            onApply(selectedNames.toList())
                        } catch (e: Exception) {
                            onError(e.message ?: "")
                        } finally {
                            saving = false
                        }
                    }
                },
            ) {
                Text(str(R.string.action_apply))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, enabled = !saving) {
                Text(str(R.string.action_cancel))
            }
        },
    )
}

@Composable
internal fun CreateNamedItemDialog(
    dialogTitle: String,
    nameLabel: String,
    descriptionLabel: String?,
    onDismiss: () -> Unit,
    onConfirm: (name: String, description: String) -> Unit,
) {
    var name by remember { mutableStateOf("") }
    var description by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(dialogTitle) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(nameLabel) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (descriptionLabel != null) {
                    OutlinedTextField(
                        value = description,
                        onValueChange = { description = it },
                        label = { Text(descriptionLabel) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = name.trim().isNotBlank(),
                onClick = { onConfirm(name.trim(), description.trim()) },
            ) {
                Text(str(R.string.action_add))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(str(R.string.action_cancel)) }
        },
    )
}

@Composable
private fun AddMemberDialog(
    repo: SpoRepository,
    siteUrl: String,
    groupTitle: String,
    onDismiss: () -> Unit,
    onConfirmAdd: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var results by remember { mutableStateOf<List<DirectoryUser>>(emptyList()) }
    var selectedUser by remember { mutableStateOf<DirectoryUser?>(null) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.groups_add_dialog_title, groupTitle)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = query,
                    onValueChange = { q ->
                        query = q
                        selectedUser = null
                        if (q.trim().length >= 3) {
                            scope.launch {
                                results = runCatching {
                                    repo.searchUsers(siteUrl, q.trim()).take(5)
                                }.getOrDefault(emptyList())
                            }
                        } else {
                            results = emptyList()
                        }
                    },
                    label = { Text(str(R.string.groups_search_user_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                results.forEach { u ->
                    Card(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable {
                                selectedUser = u
                                query = u.identifier()
                                results = emptyList()
                            },
                    ) {
                        Column(Modifier.padding(8.dp)) {
                            Text(u.displayName, fontWeight = FontWeight.Medium)
                            Text(u.identifier(), style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = query.trim().isNotBlank(),
                onClick = { onConfirmAdd(selectedUser?.identifier() ?: query.trim()) },
            ) {
                Text(str(R.string.action_add))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(str(R.string.action_cancel)) }
        },
    )
}

