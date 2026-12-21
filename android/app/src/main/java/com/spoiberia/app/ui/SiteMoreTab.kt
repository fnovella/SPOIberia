package com.spoiberia.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.PlaylistAddCheck
import androidx.compose.material.icons.filled.Security
import androidx.compose.material.icons.filled.TableChart
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.Card
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.str

enum class MoreSection {
    MENU,
    POLICIES,
    RECYCLE_BIN,
    ROLES,
    MATRIX,
    STAGING,
    HISTORY,
}

@Composable
internal fun SiteMoreTab(
    repo: SpoRepository,
    site: SiteItem,
    onMessage: (String) -> Unit,
) {
    var section by remember { mutableStateOf(MoreSection.MENU) }

    BackHandler(enabled = section != MoreSection.MENU) {
        section = MoreSection.MENU
    }

    if (section == MoreSection.MENU) {
        SiteMoreMenu(onSelect = { section = it })
    } else {
        Column(modifier = Modifier.fillMaxSize()) {
            TextButton(onClick = { section = MoreSection.MENU }) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = null)
                Spacer(Modifier.width(4.dp))
                Text(str(R.string.tab_more))
            }
            when (section) {
                MoreSection.POLICIES -> SitePoliciesTab(repo, site, onMessage)
                MoreSection.RECYCLE_BIN -> RecycleBinScreen(repo, site, onMessage)
                MoreSection.ROLES -> RolesScreen(repo, site, onMessage)
                MoreSection.MATRIX -> MatrixScreen(repo, site, onMessage)
                MoreSection.STAGING -> StagingScreen(repo, site, onMessage)
                MoreSection.HISTORY -> HistoryScreen(repo, site, onMessage)
                MoreSection.MENU -> Unit
            }
        }
    }
}

@Composable
fun SiteMoreMenu(onSelect: (MoreSection) -> Unit) {
    LazyColumn(
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item { Spacer(Modifier.height(6.dp)) }
        item {
            MoreMenuCard(
                icon = Icons.Default.Tune,
                title = str(R.string.more_policies_title),
                subtitle = str(R.string.more_policies_subtitle),
                onClick = { onSelect(MoreSection.POLICIES) },
            )
        }
        item {
            MoreMenuCard(
                icon = Icons.Default.DeleteSweep,
                title = str(R.string.more_recycle_bin_title),
                subtitle = str(R.string.more_recycle_bin_subtitle),
                onClick = { onSelect(MoreSection.RECYCLE_BIN) },
            )
        }
        item {
            MoreMenuCard(
                icon = Icons.Default.Security,
                title = str(R.string.more_roles_title),
                subtitle = str(R.string.more_roles_subtitle),
                onClick = { onSelect(MoreSection.ROLES) },
            )
        }
        item {
            MoreMenuCard(
                icon = Icons.Default.TableChart,
                title = str(R.string.more_matrix_title),
                subtitle = str(R.string.more_matrix_subtitle),
                onClick = { onSelect(MoreSection.MATRIX) },
            )
        }
        item {
            MoreMenuCard(
                icon = Icons.Default.PlaylistAddCheck,
                title = str(R.string.more_staging_title),
                subtitle = str(R.string.more_staging_subtitle),
                onClick = { onSelect(MoreSection.STAGING) },
            )
        }
        item {
            MoreMenuCard(
                icon = Icons.Default.History,
                title = str(R.string.more_history_title),
                subtitle = str(R.string.more_history_subtitle),
                onClick = { onSelect(MoreSection.HISTORY) },
            )
        }
        item { Spacer(Modifier.height(16.dp)) }
    }
}

@Composable
private fun MoreMenuCard(
    icon: ImageVector,
    title: String,
    subtitle: String,
    onClick: () -> Unit,
) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(28.dp),
            )
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Text(
                    subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Icon(Icons.Default.ChevronRight, contentDescription = null)
        }
    }
}
