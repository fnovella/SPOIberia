package com.spoiberia.app.ui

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
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Cloud
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.spoiberia.app.R
import com.spoiberia.app.i18n.str

enum class HelpSection {
    LOGIN,
    SITES,
    SITE_DETAIL,
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HelpDialog(
    currentSection: HelpSection,
    onOpenLanguage: () -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val versionName = runCatching {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "0.9.18"
    }.getOrDefault("0.9.18")

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(modifier = Modifier.fillMaxSize()) {
            Scaffold(
                topBar = {
                    TopAppBar(
                        title = { Text(str(R.string.help_title), fontWeight = FontWeight.Bold) },
                        navigationIcon = {
                            IconButton(onClick = onDismiss) {
                                Icon(
                                    Icons.Default.Close,
                                    contentDescription = str(R.string.action_close),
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
                        },
                    )
                },
            ) { innerPadding ->
                LazyColumn(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(innerPadding)
                        .padding(horizontal = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    item { Spacer(Modifier.height(4.dp)) }

                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Lock,
                            title = str(R.string.help_login_title),
                            body = str(R.string.help_login_body),
                            highlighted = currentSection == HelpSection.LOGIN,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Cloud,
                            title = str(R.string.help_sites_title),
                            body = str(R.string.help_sites_body),
                            highlighted = currentSection == HelpSection.SITES,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.AdminPanelSettings,
                            title = str(R.string.help_summary_title),
                            body = str(R.string.help_summary_body),
                            highlighted = currentSection == HelpSection.SITE_DETAIL,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Key,
                            title = str(R.string.help_perms_title),
                            body = str(R.string.help_perms_body),
                            highlighted = currentSection == HelpSection.SITE_DETAIL,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Group,
                            title = str(R.string.help_groups_title),
                            body = str(R.string.help_groups_body),
                            highlighted = currentSection == HelpSection.SITE_DETAIL,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Folder,
                            title = str(R.string.help_folders_title),
                            body = str(R.string.help_folders_body),
                            highlighted = currentSection == HelpSection.SITE_DETAIL,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Tune,
                            title = str(R.string.help_policies_title),
                            body = str(R.string.help_policies_body),
                            highlighted = currentSection == HelpSection.SITE_DETAIL,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Apps,
                            title = str(R.string.help_tools_title),
                            body = str(R.string.help_tools_body),
                            highlighted = currentSection == HelpSection.SITE_DETAIL,
                        )
                    }
                    item {
                        HelpSectionCard(
                            icon = Icons.Default.Language,
                            title = str(R.string.help_language_title),
                            body = str(R.string.help_language_body),
                            highlighted = false,
                        ) {
                            Spacer(Modifier.height(8.dp))
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(
                                    text = str(R.string.help_version, versionName),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                OutlinedButton(onClick = onOpenLanguage) {
                                    Icon(
                                        Icons.Default.Language,
                                        contentDescription = null,
                                        modifier = Modifier.size(18.dp),
                                    )
                                    Spacer(Modifier.width(6.dp))
                                    Text(str(R.string.help_change_language))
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
private fun HelpSectionCard(
    icon: ImageVector,
    title: String,
    body: String,
    highlighted: Boolean,
    footer: (@Composable () -> Unit)? = null,
) {
    val containerColor = if (highlighted) {
        MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)
    } else {
        MaterialTheme.colorScheme.surface
    }

    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = containerColor),
        elevation = CardDefaults.cardElevation(defaultElevation = if (highlighted) 2.dp else 1.dp),
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = icon,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = title,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                if (highlighted) {
                    AssistChip(
                        onClick = {},
                        label = {
                            Text(
                                text = str(R.string.help_current_section_badge),
                                style = MaterialTheme.typography.labelSmall,
                            )
                        },
                    )
                }
            }
            Spacer(Modifier.height(8.dp))
            Text(
                text = body,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            footer?.invoke()
        }
    }
}
