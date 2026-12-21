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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Upload
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import com.spoiberia.app.bridge.PermissionBitInfo
import com.spoiberia.app.bridge.RoleDefinition
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@Composable
internal fun RolesScreen(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var roles by remember { mutableStateOf<List<RoleDefinition>>(emptyList()) }
    var permBits by remember { mutableStateOf<List<PermissionBitInfo>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    var editingRole by remember { mutableStateOf<RoleDefinition?>(null) }
    var showCreateDialog by remember { mutableStateOf(false) }
    var roleToDelete by remember { mutableStateOf<RoleDefinition?>(null) }
    var pendingExportContent by remember { mutableStateOf<String?>(null) }

    val exportLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/json")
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

    val importLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            scope.launch {
                try {
                    val raw = readTextFromUri(context, uri)
                    val imported = repo.importRoleDefinitions(site.url, raw, true)
                    onMessage(res.getString(R.string.roles_imported_ok, imported.appliedOps))
                    roles = repo.listRoles(site.url).filter { !it.hidden }
                } catch (e: Exception) {
                    onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                }
            }
        }
    }

    fun load() {
        scope.launch {
            loading = true
            error = null
            try {
                roles = repo.listRoles(site.url).filter { !it.hidden }
                if (permBits.isEmpty()) {
                    permBits = repo.listPermissionBits()
                }
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.roles_error_loading)
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(site.url) { load() }

    when {
        loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
        error != null -> Text(error ?: "", color = MaterialTheme.colorScheme.error)
        else -> {
            RolesContent(
                roles = roles,
                onNewRole = { showCreateDialog = true },
                onExportJson = {
                    scope.launch {
                        try {
                            val exported = repo.exportRoleDefinitions(site.url, includeBuiltin = false)
                            pendingExportContent = exported.content
                            exportLauncher.launch(exported.filename)
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                },
                onImportJson = {
                    importLauncher.launch(arrayOf("application/json", "text/plain", "*/*"))
                },
                onEditRole = { editingRole = it },
                onDeleteRole = { roleToDelete = it },
            )
        }
    }

    if (showCreateDialog) {
        RoleEditorDialog(
            initial = null,
            permBits = permBits,
            onDismiss = { showCreateDialog = false },
            onSave = { name, desc, order, high, low ->
                showCreateDialog = false
                scope.launch {
                    try {
                        repo.createRoleDefinition(site.url, name, desc, order, high, low)
                        onMessage(res.getString(R.string.roles_created_ok, name))
                        load()
                    } catch (e: Exception) {
                        onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                    }
                }
            },
        )
    }

    editingRole?.let { target ->
        RoleEditorDialog(
            initial = target,
            permBits = permBits,
            onDismiss = { editingRole = null },
            onSave = { name, desc, order, high, low ->
                editingRole = null
                scope.launch {
                    try {
                        repo.updateRoleDefinition(site.url, target.id, name, desc, order, high, low)
                        onMessage(res.getString(R.string.roles_updated_ok, name))
                        load()
                    } catch (e: Exception) {
                        onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                    }
                }
            },
        )
    }

    roleToDelete?.let { target ->
        AlertDialog(
            onDismissRequest = { roleToDelete = null },
            title = { Text(str(R.string.roles_delete_title)) },
            text = { Text(str(R.string.roles_delete_message, target.name)) },
            confirmButton = {
                TextButton(onClick = {
                    roleToDelete = null
                    scope.launch {
                        try {
                            repo.deleteRoleDefinition(site.url, target.id)
                            onMessage(res.getString(R.string.roles_deleted_ok, target.name))
                            load()
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        }
                    }
                }) {
                    Text(str(R.string.action_remove), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { roleToDelete = null }) { Text(str(R.string.action_cancel)) }
            },
        )
    }
}

@Composable
fun RolesContent(
    roles: List<RoleDefinition>,
    onNewRole: () -> Unit,
    onExportJson: () -> Unit,
    onImportJson: () -> Unit,
    onEditRole: (RoleDefinition) -> Unit,
    onDeleteRole: (RoleDefinition) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(onClick = onNewRole) {
                Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(str(R.string.roles_new_button))
            }
            OutlinedButton(onClick = onExportJson) {
                Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(str(R.string.action_export))
            }
            OutlinedButton(onClick = onImportJson) {
                Icon(Icons.Default.Upload, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(str(R.string.action_import))
            }
        }
        Spacer(Modifier.height(10.dp))

        LazyColumn(
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            items(roles, key = { it.id }) { role ->
                val isCustom = role.roleTypeKind == 0
                Card(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(enabled = isCustom) { onEditRole(role) },
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(role.name, fontWeight = FontWeight.SemiBold)
                                AssistChip(
                                    onClick = { if (isCustom) onEditRole(role) },
                                    label = {
                                        Text(
                                            if (isCustom) {
                                                str(R.string.roles_badge_custom)
                                            } else {
                                                str(R.string.roles_badge_builtin)
                                            },
                                            style = MaterialTheme.typography.labelSmall,
                                        )
                                    },
                                )
                            }
                            if (role.description.isNotBlank()) {
                                Text(
                                    role.description,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        if (isCustom) {
                            IconButton(onClick = { onDeleteRole(role) }) {
                                Icon(
                                    Icons.Default.Delete,
                                    contentDescription = str(R.string.roles_delete_title),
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

@Composable
private fun RoleEditorDialog(
    initial: RoleDefinition?,
    permBits: List<PermissionBitInfo>,
    onDismiss: () -> Unit,
    onSave: (name: String, description: String, order: Int, high: Long, low: Long) -> Unit,
) {
    val isEs = LocalAppResources.current.configuration.locales[0]?.language == "es"
    var name by remember { mutableStateOf(initial?.name ?: "") }
    var description by remember { mutableStateOf(initial?.description ?: "") }
    var highMask by remember { mutableStateOf(initial?.basePermissionsHigh ?: 0L) }
    var lowMask by remember { mutableStateOf(initial?.basePermissionsLow ?: 0L) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                if (initial == null) {
                    str(R.string.roles_create_dialog_title)
                } else {
                    str(R.string.roles_edit_dialog_title, initial.name)
                }
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(str(R.string.roles_name_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = description,
                    onValueChange = { description = it },
                    label = { Text(str(R.string.groups_description_label)) },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    str(R.string.roles_permissions_label),
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                )
                LazyColumn(modifier = Modifier.heightIn(max = 260.dp)) {
                    items(permBits, key = { it.name }) { bit ->
                        val mask = 1L shl bit.bit
                        val checked = if (bit.isHigh) (highMask and mask) != 0L else (lowMask and mask) != 0L
                        val label = if (isEs) bit.labelEs.ifBlank { bit.name } else bit.labelEn.ifBlank { bit.name }
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    if (bit.isHigh) {
                                        highMask = if (checked) highMask and mask.inv() else highMask or mask
                                    } else {
                                        lowMask = if (checked) lowMask and mask.inv() else lowMask or mask
                                    }
                                },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = checked,
                                onCheckedChange = { isChecked ->
                                    if (bit.isHigh) {
                                        highMask = if (isChecked) highMask or mask else highMask and mask.inv()
                                    } else {
                                        lowMask = if (isChecked) lowMask or mask else lowMask and mask.inv()
                                    }
                                },
                            )
                            Text(label, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = name.trim().isNotBlank(),
                onClick = { onSave(name.trim(), description.trim(), initial?.order ?: 1000, highMask, lowMask) },
            ) {
                Text(str(R.string.action_apply))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(str(R.string.action_cancel)) }
        },
    )
}
