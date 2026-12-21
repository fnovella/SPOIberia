package com.spoiberia.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Upload
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.bridge.MatrixPreview
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoLibrary
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@Composable
internal fun MatrixScreen(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var libraries by remember { mutableStateOf<List<SpoLibrary>>(emptyList()) }
    var selectedLib by remember { mutableStateOf<SpoLibrary?>(null) }
    var expandLibs by remember { mutableStateOf(false) }
    var exportFormat by remember { mutableStateOf("csv") }
    var busy by remember { mutableStateOf(false) }

    var pendingExportContent by remember { mutableStateOf<String?>(null) }
    var importContent by remember { mutableStateOf<String?>(null) }
    var importFormat by remember { mutableStateOf("csv") }
    var preview by remember { mutableStateOf<MatrixPreview?>(null) }
    var showApplyConfirm by remember { mutableStateOf(false) }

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

    val importLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            scope.launch {
                busy = true
                try {
                    val raw = readTextFromUri(context, uri)
                    val fmt = detectFormatFromName(uri.lastPathSegment)
                    val p = repo.previewMatrixImport(raw, fmt)
                    importContent = raw
                    importFormat = fmt
                    preview = p
                } catch (e: Exception) {
                    onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                } finally {
                    busy = false
                }
            }
        }
    }

    LaunchedEffect(site.url) {
        runCatching {
            libraries = repo.listLibraries(site.url)
            selectedLib = libraries.firstOrNull()
        }
    }

    LazyColumn(
        verticalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item {
            Card(Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        str(R.string.matrix_export_title),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Box {
                        OutlinedButton(
                            onClick = { expandLibs = true },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(selectedLib?.title ?: str(R.string.matrix_select_library))
                        }
                        DropdownMenu(expanded = expandLibs, onDismissRequest = { expandLibs = false }) {
                            libraries.forEach { lib ->
                                DropdownMenuItem(
                                    text = { Text(lib.title) },
                                    onClick = {
                                        selectedLib = lib
                                        expandLibs = false
                                    },
                                )
                            }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(
                            selected = exportFormat == "csv",
                            onClick = { exportFormat = "csv" },
                            label = { Text("CSV") },
                        )
                        FilterChip(
                            selected = exportFormat == "json",
                            onClick = { exportFormat = "json" },
                            label = { Text("JSON") },
                        )
                    }
                    Button(
                        enabled = !busy && selectedLib != null,
                        onClick = {
                            val lib = selectedLib ?: return@Button
                            scope.launch {
                                busy = true
                                try {
                                    val exported = repo.exportLibraryMatrix(site.url, lib.title, exportFormat)
                                    pendingExportContent = exported.content
                                    exportLauncher.launch(exported.filename)
                                } catch (e: Exception) {
                                    onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                                } finally {
                                    busy = false
                                }
                            }
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(str(R.string.matrix_export_button))
                    }
                }
            }
        }

        item {
            Card(Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        str(R.string.matrix_import_title),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    OutlinedButton(
                        enabled = !busy,
                        onClick = {
                            importLauncher.launch(arrayOf("text/*", "application/json", "*/*"))
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Default.Upload, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(str(R.string.matrix_select_file))
                    }

                    if (busy) {
                        CircularProgressIndicator(modifier = Modifier.size(24.dp))
                    }

                    preview?.let { p ->
                        Text(
                            str(R.string.matrix_preview_summary, p.specsCount, p.grantsCount),
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                        )
                        if (p.libraries.isNotEmpty()) {
                            Text(
                                str(R.string.matrix_preview_libraries, p.libraries.joinToString(", ")),
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                        p.previewPaths.forEach { path ->
                            Text("• $path", style = MaterialTheme.typography.bodySmall)
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            OutlinedButton(
                                enabled = !busy && p.specsCount > 0 && importContent != null,
                                onClick = {
                                    val raw = importContent ?: return@OutlinedButton
                                    val fmt = importFormat
                                    scope.launch {
                                        busy = true
                                        try {
                                            val resStage = repo.stageMatrixImport(site.url, raw, fmt)
                                            onMessage(
                                                res.getString(
                                                    R.string.matrix_staged_ok,
                                                    resStage.stagedOps,
                                                    resStage.totalQueued,
                                                )
                                            )
                                            preview = null
                                            importContent = null
                                        } catch (e: Exception) {
                                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                                        } finally {
                                            busy = false
                                        }
                                    }
                                },
                                modifier = Modifier.weight(1f),
                            ) {
                                Text(str(R.string.matrix_stage_button))
                            }
                            Button(
                                enabled = !busy && p.specsCount > 0,
                                onClick = { showApplyConfirm = true },
                                modifier = Modifier.weight(1f),
                            ) {
                                Text(str(R.string.matrix_apply_button))
                            }
                        }
                    }
                }
            }
        }
        item { Spacer(Modifier.height(16.dp)) }
    }

    if (showApplyConfirm && preview != null && importContent != null) {
        AlertDialog(
            onDismissRequest = { showApplyConfirm = false },
            title = { Text(str(R.string.matrix_apply_dialog_title)) },
            text = {
                Text(
                    str(
                        R.string.matrix_apply_dialog_message,
                        preview!!.specsCount,
                        preview!!.grantsCount,
                    )
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    val raw = importContent!!
                    val fmt = importFormat
                    showApplyConfirm = false
                    scope.launch {
                        busy = true
                        try {
                            val result = repo.applyMatrixImport(site.url, raw, fmt)
                            onMessage(res.getString(R.string.matrix_applied_ok, result.appliedOps))
                            preview = null
                            importContent = null
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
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
