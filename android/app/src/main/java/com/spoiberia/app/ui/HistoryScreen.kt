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
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.bridge.TransactionOpRecord
import com.spoiberia.app.bridge.TransactionRecord
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@Composable
internal fun HistoryScreen(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var allSites by remember { mutableStateOf(false) }
    var transactions by remember { mutableStateOf<List<TransactionRecord>>(emptyList()) }
    var selectedTx by remember { mutableStateOf<TransactionRecord?>(null) }
    var txOps by remember { mutableStateOf<List<TransactionOpRecord>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    var showRevertTxConfirm by remember { mutableStateOf(false) }
    var opToRevert by remember { mutableStateOf<TransactionOpRecord?>(null) }

    fun loadList(showAll: Boolean = allSites) {
        scope.launch {
            loading = true
            error = null
            try {
                transactions = repo.listTransactions(if (showAll) "" else site.url, 50)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.history_error_loading)
            } finally {
                loading = false
            }
        }
    }

    fun openTx(tx: TransactionRecord) {
        selectedTx = tx
        scope.launch {
            loading = true
            error = null
            try {
                txOps = repo.getTransactionOps(tx.id)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.history_error_loading)
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(site.url, allSites) {
        if (selectedTx == null) {
            loadList(allSites)
        }
    }

    BackHandler(enabled = selectedTx != null) {
        selectedTx = null
        loadList(allSites)
    }

    when {
        loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
        error != null -> Text(error ?: "", color = MaterialTheme.colorScheme.error)
        selectedTx != null -> {
            HistoryDetailContent(
                tx = selectedTx!!,
                ops = txOps,
                busy = busy,
                onBack = {
                    selectedTx = null
                    loadList(allSites)
                },
                onRevertTx = { showRevertTxConfirm = true },
                onRevertOp = { opToRevert = it },
            )
        }
        else -> {
            HistoryListContent(
                transactions = transactions,
                allSites = allSites,
                onFilterChange = { allSites = it },
                onReload = { loadList(allSites) },
                onSelectTx = ::openTx,
            )
        }
    }

    if (showRevertTxConfirm && selectedTx != null) {
        val tx = selectedTx!!
        AlertDialog(
            onDismissRequest = { showRevertTxConfirm = false },
            title = { Text(str(R.string.history_revert_tx_title)) },
            text = { Text(str(R.string.history_revert_tx_message, tx.id)) },
            confirmButton = {
                TextButton(onClick = {
                    showRevertTxConfirm = false
                    scope.launch {
                        busy = true
                        try {
                            val result = repo.revertTransaction(tx.id)
                            selectedTx = result.transaction
                            txOps = repo.getTransactionOps(tx.id)
                            onMessage(res.getString(R.string.history_reverted_ok, tx.id))
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        } finally {
                            busy = false
                        }
                    }
                }) {
                    Text(str(R.string.history_revert_action), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { showRevertTxConfirm = false }) {
                    Text(str(R.string.action_cancel))
                }
            },
        )
    }

    opToRevert?.let { op ->
        AlertDialog(
            onDismissRequest = { opToRevert = null },
            title = { Text(str(R.string.history_revert_op_title)) },
            text = { Text(str(R.string.history_revert_op_message, op.seqOrder, op.targetLabel)) },
            confirmButton = {
                TextButton(onClick = {
                    val txId = op.transactionId
                    val opId = op.id
                    opToRevert = null
                    scope.launch {
                        busy = true
                        try {
                            val result = repo.revertOperation(txId, opId)
                            selectedTx = result.transaction
                            txOps = repo.getTransactionOps(txId)
                            onMessage(res.getString(R.string.history_op_reverted_ok))
                        } catch (e: Exception) {
                            onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
                        } finally {
                            busy = false
                        }
                    }
                }) {
                    Text(str(R.string.history_revert_action), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { opToRevert = null }) {
                    Text(str(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
fun HistoryListContent(
    transactions: List<TransactionRecord>,
    allSites: Boolean,
    onFilterChange: (Boolean) -> Unit,
    onReload: () -> Unit,
    onSelectTx: (TransactionRecord) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(
                    selected = !allSites,
                    onClick = { onFilterChange(false) },
                    label = { Text(str(R.string.history_filter_site)) },
                )
                FilterChip(
                    selected = allSites,
                    onClick = { onFilterChange(true) },
                    label = { Text(str(R.string.history_filter_all)) },
                )
            }
            IconButton(onClick = onReload) {
                Icon(Icons.Default.Refresh, contentDescription = str(R.string.action_reload))
            }
        }

        if (transactions.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(str(R.string.history_empty))
            }
        } else {
            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                items(transactions, key = { it.id }) { tx ->
                    Card(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelectTx(tx) },
                    ) {
                        Column(Modifier.padding(12.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    "#${tx.id} • ${tx.source}",
                                    fontWeight = FontWeight.SemiBold,
                                    modifier = Modifier.weight(1f),
                                )
                                AssistChip(onClick = { onSelectTx(tx) }, label = { Text(tx.status) })
                            }
                            if (tx.summary.isNotBlank()) {
                                Text(
                                    tx.summary,
                                    style = MaterialTheme.typography.bodySmall,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (!tx.note.isNullOrBlank()) {
                                Text(
                                    tx.note,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            }
                            Text(
                                tx.createdAt.take(19).replace('T', ' '),
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                item { Spacer(Modifier.height(16.dp)) }
            }
        }
    }
}

@Composable
fun HistoryDetailContent(
    tx: TransactionRecord,
    ops: List<TransactionOpRecord>,
    busy: Boolean,
    onBack: () -> Unit,
    onRevertTx: () -> Unit,
    onRevertOp: (TransactionOpRecord) -> Unit,
) {
    val canRevertTx = tx.status == "APPLIED" || tx.status == "PARTIAL"
    Column(Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TextButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = null)
                Spacer(Modifier.width(4.dp))
                Text("#${tx.id}")
            }
            if (canRevertTx) {
                Button(onClick = onRevertTx, enabled = !busy) {
                    Icon(Icons.Default.Restore, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(4.dp))
                    Text(str(R.string.history_revert_tx_button))
                }
            }
        }

        Text(
            "${tx.source} • ${tx.status}",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Bold,
        )
        if (tx.summary.isNotBlank()) {
            Text(tx.summary, style = MaterialTheme.typography.bodySmall)
        }
        Spacer(Modifier.height(8.dp))

        LazyColumn(
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            items(ops, key = { it.id }) { op ->
                Card(Modifier.fillMaxWidth()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                "#${op.seqOrder} ${op.opType} • ${op.status}",
                                fontWeight = FontWeight.Medium,
                                style = MaterialTheme.typography.bodySmall,
                            )
                            Text(op.targetLabel, style = MaterialTheme.typography.bodyMedium)
                            if (!op.errorMessage.isNullOrBlank()) {
                                Text(
                                    op.errorMessage,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.error,
                                )
                            }
                        }
                        if (op.status == "APPLIED") {
                            IconButton(onClick = { onRevertOp(op) }, enabled = !busy) {
                                Icon(
                                    Icons.Default.Restore,
                                    contentDescription = str(R.string.history_revert_op_title),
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
