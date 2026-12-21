package com.spoiberia.app.ui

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
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Email
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.bridge.DirectoryUser
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.bridge.UserPermissionsReport
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@Composable
internal fun UserPermissionsTab(repo: SpoRepository, site: SiteItem) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    val snackbarHostState = remember { SnackbarHostState() }

    var userInput by remember { mutableStateOf("") }
    var libraryFilter by remember { mutableStateOf("") }
    var folderFilter by remember { mutableStateOf("") }
    var includeFolders by remember { mutableStateOf(true) }
    var includeInherited by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(false) }
    var busyAction by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var report by remember { mutableStateOf<UserPermissionsReport?>(null) }
    var suggestions by remember { mutableStateOf<List<DirectoryUser>>(emptyList()) }
    var showEmailDialog by remember { mutableStateOf(false) }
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
                    snackbarHostState.showSnackbar(res.getString(R.string.export_saved_ok))
                } catch (e: Exception) {
                    snackbarHostState.showSnackbar(res.getString(R.string.error_prefix, e.message ?: ""))
                }
            }
        }
    }

    fun check() {
        val target = userInput.trim()
        if (target.isBlank()) return
        suggestions = emptyList()
        scope.launch {
            loading = true
            error = null
            try {
                report = repo.checkUserPermissions(
                    siteUrl = site.url,
                    user = target,
                    library = libraryFilter.trim(),
                    relativePath = folderFilter.trim(),
                    includeFolders = includeFolders,
                    includeInherited = includeInherited,
                    maxDepth = 2,
                )
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.perms_error_checking)
            } finally {
                loading = false
            }
        }
    }

    fun export(format: String) {
        val target = userInput.trim()
        if (target.isBlank()) return
        scope.launch {
            busyAction = true
            try {
                val exported = repo.exportUserPermissions(
                    siteUrl = site.url,
                    user = target,
                    library = libraryFilter.trim(),
                    relativePath = folderFilter.trim(),
                    includeFolders = includeFolders,
                    includeInherited = includeInherited,
                    maxDepth = 2,
                    format = format,
                )
                pendingExportContent = exported.content
                exportLauncher.launch(exported.filename)
            } catch (e: Exception) {
                snackbarHostState.showSnackbar(res.getString(R.string.error_prefix, e.message ?: ""))
            } finally {
                busyAction = false
            }
        }
    }

    Scaffold(snackbarHost = { SnackbarHost(snackbarHostState) }) { innerPadding ->
        LazyColumn(
            verticalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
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
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        value = libraryFilter,
                        onValueChange = { libraryFilter = it },
                        label = { Text(str(R.string.perms_library_scope_label)) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    OutlinedTextField(
                        value = folderFilter,
                        onValueChange = { folderFilter = it },
                        label = { Text(str(R.string.perms_folder_scope_label)) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                }
                Spacer(Modifier.height(6.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(str(R.string.perms_include_folders))
                    Switch(checked = includeFolders, onCheckedChange = { includeFolders = it })
                }
                if (includeFolders) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(str(R.string.perms_include_inherited))
                        Switch(checked = includeInherited, onCheckedChange = { includeInherited = it })
                    }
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
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedButton(
                            onClick = { export("csv") },
                            enabled = !busyAction,
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("CSV")
                        }
                        OutlinedButton(
                            onClick = { export("json") },
                            enabled = !busyAction,
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("JSON")
                        }
                        OutlinedButton(
                            onClick = { showEmailDialog = true },
                            enabled = !busyAction,
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(Icons.Default.Email, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text(str(R.string.perms_email_button))
                        }
                    }
                }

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

    if (showEmailDialog && report != null) {
        SendAccessEmailDialog(
            defaultTo = report!!.userEmail,
            onDismiss = { showEmailDialog = false },
            onSend = { to, cc, subject, langCode ->
                showEmailDialog = false
                scope.launch {
                    busyAction = true
                    try {
                        val sent = repo.sendAccessEmail(
                            siteUrl = site.url,
                            user = userInput.trim(),
                            library = libraryFilter.trim(),
                            relativePath = folderFilter.trim(),
                            includeFolders = includeFolders,
                            includeInherited = includeInherited,
                            maxDepth = 2,
                            langCode = langCode,
                            toOverride = to,
                            ccCsv = cc,
                            subjectOverride = subject,
                        )
                        snackbarHostState.showSnackbar(
                            res.getString(R.string.perms_email_sent, sent.methodUsed)
                        )
                    } catch (e: Exception) {
                        snackbarHostState.showSnackbar(
                            res.getString(R.string.error_prefix, e.message ?: "")
                        )
                    } finally {
                        busyAction = false
                    }
                }
            },
        )
    }
}

@Composable
private fun SendAccessEmailDialog(
    defaultTo: String,
    onDismiss: () -> Unit,
    onSend: (to: String, cc: String, subject: String, langCode: String) -> Unit,
) {
    val defaultLang = if (LocalAppResources.current.configuration.locales[0]?.language == "es") "es" else "en"
    var to by remember { mutableStateOf(defaultTo) }
    var cc by remember { mutableStateOf("") }
    var subject by remember { mutableStateOf("") }
    var langCode by remember { mutableStateOf(defaultLang) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.perms_email_dialog_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = to,
                    onValueChange = { to = it },
                    label = { Text(str(R.string.perms_email_to_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = cc,
                    onValueChange = { cc = it },
                    label = { Text(str(R.string.perms_email_cc_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = subject,
                    onValueChange = { subject = it },
                    label = { Text(str(R.string.perms_email_subject_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = langCode == "es",
                        onClick = { langCode = "es" },
                        label = { Text("Español") },
                    )
                    FilterChip(
                        selected = langCode == "en",
                        onClick = { langCode = "en" },
                        label = { Text("English") },
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = to.trim().isNotBlank(),
                onClick = { onSend(to.trim(), cc.trim(), subject.trim(), langCode) },
            ) {
                Text(str(R.string.perms_email_send_action))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(str(R.string.action_cancel)) }
        },
    )
}
