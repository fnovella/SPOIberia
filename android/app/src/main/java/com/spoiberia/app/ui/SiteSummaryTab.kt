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
internal fun SiteAdminsTab(repo: SpoRepository, site: SiteItem) {
    val res = LocalAppResources.current
    var report by remember { mutableStateOf<SiteAdminsReport?>(null) }
    var storage by remember { mutableStateOf<SiteStorageMetrics?>(null) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(site.url) {
        loading = true
        error = null
        try {
            report = repo.siteAdmins(site.url)
            storage = runCatching { repo.siteStorageMetrics(site.url) }.getOrNull()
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
                storage?.let { sm ->
                    item {
                        Card(Modifier.fillMaxWidth()) {
                            Column(
                                modifier = Modifier.padding(14.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(Icons.Default.Storage, contentDescription = null)
                                    Spacer(Modifier.width(8.dp))
                                    Text(str(R.string.summary_storage_title), fontWeight = FontWeight.Bold)
                                }
                                val used = sm.storageUsedBytes
                                val quota = sm.storageQuotaBytes
                                val pct = sm.storagePercentageUsed
                                if (used != null && quota != null && quota > 0L) {
                                    val pctLabel = String.format(Locale.US, "%.1f%%", pct ?: (used * 100.0 / quota))
                                    Text(
                                        str(
                                            R.string.summary_storage_usage,
                                            formatStorageBytes(used),
                                            formatStorageBytes(quota),
                                            pctLabel,
                                        ),
                                        style = MaterialTheme.typography.bodyMedium,
                                    )
                                    val progress = ((used.toFloat() / quota.toFloat()).coerceIn(0f, 1f))
                                    LinearProgressIndicator(
                                        progress = { progress },
                                        modifier = Modifier.fillMaxWidth(),
                                    )
                                } else {
                                    Text(
                                        str(
                                            R.string.summary_storage_used_only,
                                            formatStorageBytes(used ?: sm.currentScopeTotalBytes),
                                        ),
                                        style = MaterialTheme.typography.bodyMedium,
                                    )
                                }
                                val rbBytes = sm.recycleBinBytes
                                val rbCount = sm.recycleBinItemCount
                                if (rbBytes != null && rbCount != null) {
                                    Text(
                                        str(
                                            R.string.summary_storage_recycle_bin,
                                            formatStorageBytes(rbBytes),
                                            rbCount,
                                        ),
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                val topLibs = sm.entries
                                    .filter { it.totalSizeBytes > 0L }
                                    .sortedByDescending { it.totalSizeBytes }
                                    .take(5)
                                if (topLibs.isNotEmpty()) {
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        str(R.string.summary_storage_top_libraries),
                                        style = MaterialTheme.typography.labelLarge,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                    topLibs.forEach { entry ->
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.SpaceBetween,
                                        ) {
                                            Text(
                                                entry.name,
                                                style = MaterialTheme.typography.bodySmall,
                                                modifier = Modifier.weight(1f),
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                            Text(
                                                formatStorageBytes(entry.totalSizeBytes),
                                                style = MaterialTheme.typography.bodySmall,
                                                fontWeight = FontWeight.Medium,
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

