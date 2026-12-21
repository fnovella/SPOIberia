package com.spoiberia.app.ui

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
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.bridge.StagingItem
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@Composable
internal fun StagingScreen(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    val langCode = if (res.configuration.locales[0]?.language == "es") "es" else "en"
    var items by remember { mutableStateOf<List<StagingItem>>(emptyList()) }
    var note by remember { mutableStateOf("") }
    var loading by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var showApplyConfirm by remember { mutableStateOf(false) }

    fun load() {
        scope.launch {
            loading = true
            try {
                items = repo.stagingList(langCode)
            } catch (e: Exception) {
                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(langCode) { load() }

    if (loading) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
    } else {
        StagingContent(
            items = items,
            note = note,
            busy = busy,
            onNoteChange = { note = it },
            onReload = ::load,
            onRemoveItem = { index ->
                scope.launch {
                    runCatching { repo.stagingRemove(index) }
                    load()
                }
            },
            onClear = {
                scope.launch {
                    runCatching { repo.stagingClear() }
                    onMessage(res.getString(R.string.staging_cleared))
                    load()
                }
            },
            onApplyClick = { showApplyConfirm = true },
        )
    }

    if (showApplyConfirm && items.isNotEmpty()) {
        AlertDialog(
            onDismissRequest = { showApplyConfirm = false },
            title = { Text(str(R.string.staging_apply_title)) },
            text = { Text(str(R.string.staging_apply_message, items.size)) },
            confirmButton = {
                TextButton(onClick = {
                    showApplyConfirm = false
                    scope.launch {
                        busy = true
                        try {
                            val result = repo.stagingApply(site.url, note.trim())
                            onMessage(
                                res.getString(
                                    R.string.staging_applied_ok,
                                    result.succeeded,
                                    result.transactionId ?: 0L,
                                )
                            )
                            note = ""
                            load()
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                            load()
                        } finally {
                            busy = false
                        }
                    }
                }) {
                    Text(str(R.string.action_apply))
                }
            },
            dismissButton = {
                TextButton(onClick = { showApplyConfirm = false }) {
                    Text(str(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
fun StagingContent(
    items: List<StagingItem>,
    note: String,
    busy: Boolean,
    onNoteChange: (String) -> Unit,
    onReload: () -> Unit,
    onRemoveItem: (Int) -> Unit,
    onClear: () -> Unit,
    onApplyClick: () -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = str(R.string.staging_count, items.size),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Row {
                IconButton(onClick = onReload, enabled = !busy) {
                    Icon(Icons.Default.Refresh, contentDescription = str(R.string.action_reload))
                }
                if (items.isNotEmpty()) {
                    OutlinedButton(onClick = onClear, enabled = !busy) {
                        Icon(Icons.Default.DeleteSweep, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text(str(R.string.staging_clear_button))
                    }
                }
            }
        }

        if (items.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(str(R.string.staging_empty))
            }
        } else {
            OutlinedTextField(
                value = note,
                onValueChange = onNoteChange,
                label = { Text(str(R.string.staging_note_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(8.dp))
            Button(
                onClick = onApplyClick,
                enabled = !busy,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(Icons.Default.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(str(R.string.staging_apply_button, items.size))
            }
            Spacer(Modifier.height(8.dp))
            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                items(items, key = { "${it.index}-${it.opType}-${it.label}" }) { item ->
                    Card(Modifier.fillMaxWidth()) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text(item.opType, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.SemiBold)
                                Text(item.label, style = MaterialTheme.typography.bodyMedium)
                            }
                            IconButton(onClick = { onRemoveItem(item.index) }, enabled = !busy) {
                                Icon(
                                    Icons.Default.Delete,
                                    contentDescription = str(R.string.action_remove),
                                    tint = MaterialTheme.colorScheme.error,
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
