package com.spoiberia.app.ui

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
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.LibraryBooks
import androidx.compose.material.icons.filled.Search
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
import com.spoiberia.app.bridge.RoleDefinition
import com.spoiberia.app.bridge.ScopePermissions
import com.spoiberia.app.bridge.SiteAdminsReport
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoFolder
import com.spoiberia.app.bridge.SpoGroup
import com.spoiberia.app.bridge.SpoLibrary
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.bridge.SpoUser
import com.spoiberia.app.bridge.UserPermissionsReport
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SiteDetailScreen(
    repo: SpoRepository,
    site: SiteItem,
    onBack: () -> Unit,
    onOpenHelp: () -> Unit,
    onOpenLanguage: () -> Unit,
) {
    var selectedTab by remember { mutableIntStateOf(0) }
    val snackbarHostState = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()

    fun showMsg(msg: String) {
        scope.launch { snackbarHostState.showSnackbar(msg) }
    }

    Scaffold(
        snackbarHost = { SnackbarHost(snackbarHostState) },
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(
                            text = site.title.ifBlank { site.url },
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = site.url,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = str(R.string.action_back),
                        )
                    }
                },
                actions = {
                    IconButton(onClick = onOpenLanguage) {
                        Icon(
                            Icons.Default.Language,
                            contentDescription = str(R.string.action_language),
                        )
                    }
                    IconButton(onClick = onOpenHelp) {
                        Icon(
                            Icons.AutoMirrored.Filled.HelpOutline,
                            contentDescription = str(R.string.action_help),
                        )
                    }
                },
            )
        },
        bottomBar = {
            NavigationBar {
                NavigationBarItem(
                    selected = selectedTab == 0,
                    onClick = { selectedTab = 0 },
                    icon = { Icon(Icons.Default.Info, contentDescription = null) },
                    label = { Text(str(R.string.tab_summary)) },
                )
                NavigationBarItem(
                    selected = selectedTab == 1,
                    onClick = { selectedTab = 1 },
                    icon = { Icon(Icons.Default.Key, contentDescription = null) },
                    label = { Text(str(R.string.tab_permissions)) },
                )
                NavigationBarItem(
                    selected = selectedTab == 2,
                    onClick = { selectedTab = 2 },
                    icon = { Icon(Icons.Default.Group, contentDescription = null) },
                    label = { Text(str(R.string.tab_groups)) },
                )
                NavigationBarItem(
                    selected = selectedTab == 3,
                    onClick = { selectedTab = 3 },
                    icon = { Icon(Icons.Default.Folder, contentDescription = null) },
                    label = { Text(str(R.string.tab_folders)) },
                )
            }
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(horizontal = 16.dp),
        ) {
            when (selectedTab) {
                0 -> SiteAdminsTab(repo, site)
                1 -> UserPermissionsTab(repo, site)
                2 -> GroupsTab(repo, site, onMessage = ::showMsg)
                3 -> LibrariesFoldersTab(repo, site, onMessage = ::showMsg)
            }
        }
    }
}

@Composable
private fun SiteAdminsTab(repo: SpoRepository, site: SiteItem) {
    val res = LocalAppResources.current
    var report by remember { mutableStateOf<SiteAdminsReport?>(null) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(site.url) {
        loading = true
        error = null
        try {
            report = repo.siteAdmins(site.url)
        } catch (e: Exception) {
            error = e.message ?: res.getString(R.string.summary_error_loading)
        } finally {
            loading = false
        }
    }

    when {
        loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
        error != null -> Text(error ?: "", color = MaterialTheme.colorScheme.error)
        report != null -> {
            val r = report!!
            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                item {
                    Spacer(Modifier.height(4.dp))
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(14.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Icon(Icons.Default.AdminPanelSettings, contentDescription = null)
                                Spacer(Modifier.width(8.dp))
                                Text(str(R.string.summary_card_title), fontWeight = FontWeight.Bold)
                            }
                            Spacer(Modifier.height(6.dp))
                            Text(str(R.string.summary_current_role, site.role))
                            if (!site.description.isNullOrBlank()) {
                                Text(
                                    site.description,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
                item {
                    Text(
                        str(R.string.summary_sca_header, r.siteCollectionAdmins.size),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                items(r.siteCollectionAdmins) { u ->
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(12.dp)) {
                            Text(u.title, fontWeight = FontWeight.Medium)
                            val idStr = u.bestIdentifier()
                            if (idStr.isNotBlank()) {
                                Text(idStr, style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
                item {
                    val ownerGroup = r.associatedOwnerGroupTitle
                        ?: str(R.string.summary_default_owner_group)
                    Text(
                        str(R.string.summary_owners_header, ownerGroup, r.associatedOwnerMembers.size),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                items(r.associatedOwnerMembers) { u ->
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(12.dp)) {
                            Text(u.title, fontWeight = FontWeight.Medium)
                            val idStr = u.bestIdentifier()
                            if (idStr.isNotBlank()) {
                                Text(idStr, style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
                if (r.m365GroupOwners.isNotEmpty()) {
                    item {
                        Text(
                            str(R.string.summary_m365_owners_header, r.m365GroupOwners.size),
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                    items(r.m365GroupOwners) { u ->
                        Card(Modifier.fillMaxWidth()) {
                            Column(Modifier.padding(12.dp)) {
                                Text(u.displayName, fontWeight = FontWeight.Medium)
                                Text(u.identifier(), style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
                item { Spacer(Modifier.height(16.dp)) }
            }
        }
    }
}

@Composable
private fun UserPermissionsTab(repo: SpoRepository, site: SiteItem) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var userInput by remember { mutableStateOf("") }
    var includeFolders by remember { mutableStateOf(true) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var report by remember { mutableStateOf<UserPermissionsReport?>(null) }
    var suggestions by remember { mutableStateOf<List<DirectoryUser>>(emptyList()) }

    fun check() {
        val target = userInput.trim()
        if (target.isBlank()) return
        suggestions = emptyList()
        scope.launch {
            loading = true
            error = null
            try {
                report = repo.checkUserPermissions(site.url, target, includeFolders, 2)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.perms_error_checking)
            } finally {
                loading = false
            }
        }
    }

    LazyColumn(
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item {
            Spacer(Modifier.height(6.dp))
            OutlinedTextField(
                value = userInput,
                onValueChange = { q ->
                    userInput = q
                    if (q.trim().length >= 3 && !q.contains('@')) {
                        scope.launch {
                            suggestions = runCatching {
                                repo.searchUsers(site.url, q.trim()).take(5)
                            }.getOrDefault(emptyList())
                        }
                    } else {
                        suggestions = emptyList()
                    }
                },
                label = { Text(str(R.string.perms_user_label)) },
                placeholder = { Text(str(R.string.perms_user_placeholder)) },
                singleLine = true,
                trailingIcon = {
                    IconButton(onClick = ::check) {
                        Icon(Icons.Default.Search, contentDescription = str(R.string.action_check))
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )
        }

        if (suggestions.isNotEmpty()) {
            items(suggestions) { s ->
                Card(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            userInput = s.identifier()
                            suggestions = emptyList()
                            check()
                        },
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.surfaceVariant
                    ),
                ) {
                    Column(Modifier.padding(10.dp)) {
                        Text(s.displayName, fontWeight = FontWeight.Medium)
                        Text(s.identifier(), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        }

        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(str(R.string.perms_include_folders))
                Switch(checked = includeFolders, onCheckedChange = { includeFolders = it })
            }
            Spacer(Modifier.height(6.dp))
            Button(
                onClick = ::check,
                enabled = !loading && userInput.isNotBlank(),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(str(R.string.perms_check_button))
            }
        }

        if (loading) {
            item {
                Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            }
        }

        if (!error.isNullOrBlank()) {
            item { Text(error!!, color = MaterialTheme.colorScheme.error) }
        }

        report?.let { r ->
            item {
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(14.dp)) {
                        Text(
                            r.userTitle.ifBlank { r.userEmail },
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(r.userEmail.ifBlank { r.userLoginName }, style = MaterialTheme.typography.bodySmall)
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            AssistChip(
                                onClick = {},
                                label = { Text(str(R.string.perms_level_chip, r.effectiveLevelSummary)) },
                            )
                            if (r.isSiteAdmin) {
                                AssistChip(
                                    onClick = {},
                                    label = { Text(str(R.string.perms_site_admin_chip)) },
                                )
                            }
                        }
                        if (r.sources.isNotEmpty()) {
                            Spacer(Modifier.height(8.dp))
                            Text(str(R.string.perms_sources_header), fontWeight = FontWeight.SemiBold)
                            r.sources.forEach { src ->
                                Text(
                                    "• ${src.sourceName}: ${src.roles.joinToString(", ")}",
                                    style = MaterialTheme.typography.bodySmall,
                                )
                            }
                        }
                    }
                }
            }

            if (r.accessibleFolders.isNotEmpty()) {
                item {
                    Text(
                        str(R.string.perms_folders_header, r.accessibleFolders.size),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                items(r.accessibleFolders) { entry ->
                    val label = if (entry.relativePath.isBlank()) {
                        entry.library
                    } else {
                        "${entry.library}/${entry.relativePath}"
                    }
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(12.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    label,
                                    fontWeight = FontWeight.Medium,
                                    modifier = Modifier.weight(1f),
                                )
                                AssistChip(onClick = {}, label = { Text(entry.effectiveLevel) })
                            }
                            if (entry.grantedVia.isNotEmpty()) {
                                Text(
                                    str(R.string.perms_granted_via, entry.grantedVia.joinToString(", ")),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
        }
        item { Spacer(Modifier.height(16.dp)) }
    }
}

@Composable
private fun GroupsTab(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var groups by remember { mutableStateOf<List<SpoGroup>>(emptyList()) }
    var selectedGroup by remember { mutableStateOf<SpoGroup?>(null) }
    var members by remember { mutableStateOf<List<SpoUser>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    var showAddDialog by remember { mutableStateOf(false) }
    var userToRemove by remember { mutableStateOf<SpoUser?>(null) }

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

    LaunchedEffect(site.url) { loadGroups() }

    if (selectedGroup != null) {
        val g = selectedGroup!!
        Column(Modifier.fillMaxSize()) {
            Spacer(Modifier.height(6.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                TextButton(onClick = { selectedGroup = null }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = null)
                    Spacer(Modifier.width(4.dp))
                    Text(str(R.string.groups_back_label))
                }
                Button(onClick = { showAddDialog = true }) {
                    Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text(str(R.string.action_add))
                }
            }
            Text(g.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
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
                groupTitle = g.title,
                onDismiss = { showAddDialog = false },
                onConfirmAdd = { identifier ->
                    showAddDialog = false
                    scope.launch {
                        try {
                            repo.addGroupMember(site.url, g.id, identifier)
                            onMessage(res.getString(R.string.groups_member_added, g.title))
                            openGroup(g)
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
            )
        }

        userToRemove?.let { victim ->
            AlertDialog(
                onDismissRequest = { userToRemove = null },
                title = { Text(str(R.string.groups_remove_dialog_title)) },
                text = { Text(str(R.string.groups_remove_dialog_message, victim.title, g.title)) },
                confirmButton = {
                    TextButton(onClick = {
                        userToRemove = null
                        scope.launch {
                            try {
                                repo.removeGroupMember(site.url, g.id, victim.id)
                                onMessage(res.getString(R.string.groups_member_removed, g.title))
                                openGroup(g)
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
                    item { Spacer(Modifier.height(6.dp)) }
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
    }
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

@Composable
private fun LibrariesFoldersTab(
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
                    item { Spacer(Modifier.height(6.dp)) }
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
                                Icon(Icons.Default.LibraryBooks, contentDescription = null)
                                Spacer(Modifier.width(12.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(lib.title, fontWeight = FontWeight.SemiBold)
                                    Text(
                                        str(R.string.folders_item_count, lib.itemCount),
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
    } else {
        val lib = selectedLib!!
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
                Button(onClick = { showGrantDialog = true }) {
                    Text(str(R.string.folders_grant_permission))
                }
            }

            Text(
                text = if (currentPath.isEmpty()) lib.title else "${lib.title}/$currentPath",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
            )

            scopePerms?.let { sp ->
                Text(
                    text = if (sp.hasUniquePermissions) {
                        str(R.string.folders_unique_permissions)
                    } else {
                        str(R.string.folders_inherits_permissions)
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.primary,
                )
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
                                    Column(Modifier.padding(10.dp)) {
                                        Text(a.principalTitle, fontWeight = FontWeight.Medium)
                                        Text(
                                            a.roles.joinToString(", "),
                                            style = MaterialTheme.typography.bodySmall,
                                        )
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

        if (showGrantDialog) {
            GrantPermissionDialog(
                repo = repo,
                siteUrl = site.url,
                targetLabel = if (currentPath.isEmpty()) lib.title else "${lib.title}/$currentPath",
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
