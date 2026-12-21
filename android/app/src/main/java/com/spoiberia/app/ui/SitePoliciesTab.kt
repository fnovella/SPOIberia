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
import androidx.compose.material.icons.filled.CloudSync
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Security
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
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
import com.spoiberia.app.bridge.LibrarySyncStatus
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SitePoliciesReport
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch
import java.util.Locale

fun formatStorageBytes(bytes: Long): String {
    if (bytes <= 0L) return "0 B"
    val units = arrayOf("B", "KB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var unitIdx = 0
    while (value >= 1024.0 && unitIdx < units.lastIndex) {
        value /= 1024.0
        unitIdx++
    }
    return if (unitIdx == 0) {
        "$bytes B"
    } else {
        String.format(Locale.US, "%.1f %s", value, units[unitIdx])
    }
}

@Composable
fun SitePoliciesTab(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var report by remember { mutableStateOf<SitePoliciesReport?>(null) }
    var loading by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun load() {
        scope.launch {
            loading = true
            error = null
            try {
                report = repo.getSitePolicies(site.url)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.policies_error_loading)
            } finally {
                loading = false
            }
        }
    }

    fun runUpdate(action: suspend () -> Unit) {
        scope.launch {
            busy = true
            try {
                action()
                onMessage(res.getString(R.string.policies_updated))
                report = repo.getSitePolicies(site.url)
            } catch (e: Exception) {
                onMessage(res.getString(R.string.error_prefix, e.message ?: ""))
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(site.url) { load() }

    when {
        loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
        error != null -> Text(error ?: "", color = MaterialTheme.colorScheme.error)
        report != null -> SitePoliciesContent(
            report = report!!,
            busy = busy,
            onReload = ::load,
            onToggleSiteOfflineSync = { allowSync ->
                runUpdate { repo.setSiteOfflineSync(site.url, !allowSync) }
            },
            onToggleMembersCanShare = { allow ->
                runUpdate { repo.setMembersCanShare(site.url, allow) }
            },
            onToggleMembersLibraryRestriction = { restrict ->
                runUpdate { repo.setMembersLibraryRestriction(site.url, restrict) }
            },
            onToggleLibraryOfflineSync = { lib, allowSync ->
                runUpdate { repo.setLibraryOfflineSync(site.url, lib.id, !allowSync) }
            },
            onToggleLibraryShortcuts = { lib, allowShortcuts ->
                runUpdate { repo.setLibraryOneDriveShortcuts(site.url, lib.id, !allowShortcuts) }
            },
        )
    }
}

@Composable
fun SitePoliciesContent(
    report: SitePoliciesReport,
    busy: Boolean,
    onReload: () -> Unit,
    onToggleSiteOfflineSync: (Boolean) -> Unit,
    onToggleMembersCanShare: (Boolean) -> Unit,
    onToggleMembersLibraryRestriction: (Boolean) -> Unit,
    onToggleLibraryOfflineSync: (LibrarySyncStatus, Boolean) -> Unit,
    onToggleLibraryShortcuts: (LibrarySyncStatus, Boolean) -> Unit,
) {
    val sync = report.syncStatus
    val restriction = report.memberRestriction

    LazyColumn(
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item {
            Spacer(Modifier.height(4.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = str(R.string.policies_site_header),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
                IconButton(onClick = onReload, enabled = !busy) {
                    Icon(Icons.Default.Refresh, contentDescription = str(R.string.action_reload))
                }
            }
        }

        item {
            Card(Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    PolicySwitchRow(
                        title = str(R.string.policies_site_offline_sync),
                        subtitle = if (!sync.excludeFromOfflineClient) {
                            str(R.string.policies_state_enabled)
                        } else {
                            str(R.string.policies_state_disabled)
                        },
                        checked = !sync.excludeFromOfflineClient,
                        enabled = !busy,
                        onCheckedChange = onToggleSiteOfflineSync,
                    )

                    PolicySwitchRow(
                        title = str(R.string.policies_members_can_share),
                        subtitle = if (sync.membersCanShare) {
                            str(R.string.policies_state_enabled)
                        } else {
                            str(R.string.policies_state_disabled)
                        },
                        checked = sync.membersCanShare,
                        enabled = !busy,
                        onCheckedChange = onToggleMembersCanShare,
                    )

                    PolicySwitchRow(
                        title = str(R.string.policies_restrict_member_manage),
                        subtitle = if (restriction.restricted) {
                            str(R.string.policies_state_restricted)
                        } else {
                            str(
                                R.string.policies_member_manage_details,
                                restriction.unrestrictedCustomGroups.size,
                                restriction.unrestrictedUniqueLibraries.size,
                            )
                        },
                        checked = restriction.restricted,
                        enabled = !busy,
                        onCheckedChange = onToggleMembersLibraryRestriction,
                    )
                }
            }
        }

        if (sync.libraries.isNotEmpty()) {
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        Icons.Default.CloudSync,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = str(R.string.policies_libraries_header, sync.libraries.size),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }

            items(sync.libraries, key = { it.id }) { lib ->
                Card(Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier.padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(
                                Icons.Default.Security,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(lib.title, fontWeight = FontWeight.SemiBold)
                        }

                        PolicySwitchRow(
                            title = str(R.string.policies_library_offline_sync),
                            subtitle = if (!lib.excludeFromOfflineClient) {
                                str(R.string.policies_state_enabled)
                            } else {
                                str(R.string.policies_state_disabled)
                            },
                            checked = !lib.excludeFromOfflineClient,
                            enabled = !busy,
                            onCheckedChange = { onToggleLibraryOfflineSync(lib, it) },
                        )

                        PolicySwitchRow(
                            title = str(R.string.policies_library_onedrive_shortcuts),
                            subtitle = if (!lib.shortcutButtonHidden) {
                                str(R.string.policies_state_enabled)
                            } else {
                                str(R.string.policies_state_disabled)
                            },
                            checked = !lib.shortcutButtonHidden,
                            enabled = !busy,
                            onCheckedChange = { onToggleLibraryShortcuts(lib, it) },
                        )
                    }
                }
            }
        }

        item { Spacer(Modifier.height(16.dp)) }
    }
}

@Composable
private fun PolicySwitchRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    enabled: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
            Text(
                subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            enabled = enabled,
        )
    }
}
