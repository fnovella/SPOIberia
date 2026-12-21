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
import androidx.compose.material.icons.automirrored.filled.InsertDriveFile
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import com.spoiberia.app.bridge.RecycleBinReport
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@Composable
internal fun RecycleBinScreen(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var report by remember { mutableStateOf<RecycleBinReport?>(null) }
    var loading by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var query by remember { mutableStateOf("") }
    var stageFilter by remember { mutableIntStateOf(0) } // 0=all, 1=first, 2=second
    var typeFilter by remember { mutableIntStateOf(0) } // 0=all, 1=files, 2=folders
    var selectedIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    var showConfirm by remember { mutableStateOf(false) }

    fun load() {
        scope.launch {
            loading = true
            error = null
            try {
                report = repo.listRecycleBin(site.url)
                selectedIds = emptySet()
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.recycle_error_loading)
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
        report != null -> {
            RecycleBinContent(
                report = report!!,
                query = query,
                stageFilter = stageFilter,
                typeFilter = typeFilter,
                selectedIds = selectedIds,
                busy = busy,
                onQueryChange = { query = it },
                onStageFilterChange = { stageFilter = it },
                onTypeFilterChange = { typeFilter = it },
                onToggleSelect = { id ->
                    selectedIds = if (selectedIds.contains(id)) selectedIds - id else selectedIds + id
                },
                onReload = ::load,
                onRestoreClick = { showConfirm = true },
            )
        }
    }

    if (showConfirm && selectedIds.isNotEmpty()) {
        AlertDialog(
            onDismissRequest = { showConfirm = false },
            title = { Text(str(R.string.recycle_restore_dialog_title)) },
            text = { Text(str(R.string.recycle_restore_dialog_message, selectedIds.size)) },
            confirmButton = {
                TextButton(onClick = {
                    val toRestore = selectedIds.toList()
                    showConfirm = false
                    scope.launch {
                        busy = true
                        try {
                            val result = repo.restoreRecycleBinItems(site.url, toRestore)
                            if (result.failed.isEmpty()) {
                                onMessage(res.getString(R.string.recycle_restored_ok, result.restored))
                            } else {
                                onMessage(
                                    res.getString(
                                        R.string.recycle_restored_partial,
                                        result.restored,
                                        result.failed.size,
                                    )
                                )
                            }
                            load()
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        } finally {
                            busy = false
                        }
                    }
                }) {
                    Text(str(R.string.recycle_restore_action))
                }
            },
            dismissButton = {
                TextButton(onClick = { showConfirm = false }) {
                    Text(str(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
fun RecycleBinContent(
    report: RecycleBinReport,
    query: String,
    stageFilter: Int,
    typeFilter: Int,
    selectedIds: Set<String>,
    busy: Boolean,
    onQueryChange: (String) -> Unit,
    onStageFilterChange: (Int) -> Unit,
    onTypeFilterChange: (Int) -> Unit,
    onToggleSelect: (String) -> Unit,
    onReload: () -> Unit,
    onRestoreClick: () -> Unit,
) {
    val filtered = remember(report.items, query, stageFilter, typeFilter) {
        val q = query.trim().lowercase()
        report.items.filter { item ->
            val matchText = q.isEmpty() ||
                item.title.lowercase().contains(q) ||
                item.leafName.lowercase().contains(q) ||
                item.dirName.lowercase().contains(q)
            val matchStage = stageFilter == 0 || item.itemState == stageFilter
            val matchType = when (typeFilter) {
                1 -> !item.isFolder
                2 -> item.isFolder
                else -> true
            }
            matchText && matchStage && matchType
        }
    }

    Column(Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = str(R.string.recycle_summary, report.totalItems, formatStorageBytes(report.totalSizeBytes)),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            IconButton(onClick = onReload, enabled = !busy) {
                Icon(Icons.Default.Refresh, contentDescription = str(R.string.action_reload))
            }
        }

        OutlinedTextField(
            value = query,
            onValueChange = onQueryChange,
            label = { Text(str(R.string.recycle_search_label)) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(6.dp))

        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterChip(
                selected = stageFilter == 0,
                onClick = { onStageFilterChange(0) },
                label = { Text(str(R.string.recycle_filter_all)) },
            )
            FilterChip(
                selected = stageFilter == 1,
                onClick = { onStageFilterChange(1) },
                label = { Text(str(R.string.recycle_stage_1)) },
            )
            FilterChip(
                selected = stageFilter == 2,
                onClick = { onStageFilterChange(2) },
                label = { Text(str(R.string.recycle_stage_2)) },
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterChip(
                selected = typeFilter == 0,
                onClick = { onTypeFilterChange(0) },
                label = { Text(str(R.string.recycle_filter_all)) },
            )
            FilterChip(
                selected = typeFilter == 1,
                onClick = { onTypeFilterChange(1) },
                label = { Text(str(R.string.recycle_type_files)) },
            )
            FilterChip(
                selected = typeFilter == 2,
                onClick = { onTypeFilterChange(2) },
                label = { Text(str(R.string.recycle_type_folders)) },
            )
        }

        if (selectedIds.isNotEmpty()) {
            Spacer(Modifier.height(6.dp))
            Button(
                onClick = onRestoreClick,
                enabled = !busy,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(Icons.Default.Restore, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(str(R.string.recycle_restore_selected, selectedIds.size))
            }
        }

        Spacer(Modifier.height(8.dp))

        if (filtered.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(str(R.string.recycle_empty))
            }
        } else {
            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                items(filtered, key = { it.id }) { item ->
                    val checked = selectedIds.contains(item.id)
                    Card(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onToggleSelect(item.id) },
                    ) {
                        Row(
                            modifier = Modifier.padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = checked,
                                onCheckedChange = { onToggleSelect(item.id) },
                            )
                            Icon(
                                imageVector = if (item.isFolder) Icons.Default.Folder else Icons.AutoMirrored.Filled.InsertDriveFile,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(20.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                            Column(Modifier.weight(1f)) {
                                Text(
                                    text = item.leafName.ifBlank { item.title },
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                val stageLabel = if (item.itemState == 2) {
                                    str(R.string.recycle_stage_2)
                                } else {
                                    str(R.string.recycle_stage_1)
                                }
                                Text(
                                    text = "$stageLabel • ${formatStorageBytes(item.sizeBytes)} • ${item.deletedDate.take(10)}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                if (item.dirName.isNotBlank()) {
                                    Text(
                                        text = item.dirName,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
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
}
