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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.HelpOutline
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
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
import com.spoiberia.app.bridge.AuthStatus
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.i18n.str
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SitesScreen(
    repo: SpoRepository,
    authStatus: AuthStatus,
    onSelectSite: (SiteItem) -> Unit,
    onLogout: () -> Unit,
    onOpenHelp: () -> Unit,
    onOpenLanguage: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val res = LocalAppResources.current
    var query by remember { mutableStateOf("") }
    var sites by remember { mutableStateOf<List<SiteItem>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    var showDirectUrlDialog by remember { mutableStateOf(false) }
    var directUrl by remember { mutableStateOf("https://") }
    var showOverflowMenu by remember { mutableStateOf(false) }

    fun loadSites(filter: String = query) {
        scope.launch {
            loading = true
            error = null
            try {
                sites = repo.listSites(filter)
            } catch (e: Exception) {
                error = e.message ?: res.getString(R.string.sites_error_loading)
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(Unit) {
        loadSites("")
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(str(R.string.sites_title), fontWeight = FontWeight.Bold)
                        val user = authStatus.userUpn ?: authStatus.userDisplayName ?: ""
                        if (user.isNotBlank()) {
                            Text(
                                text = user,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                },
                actions = {
                    IconButton(onClick = { loadSites() }) {
                        Icon(
                            Icons.Default.Refresh,
                            contentDescription = str(R.string.action_reload),
                        )
                    }
                    IconButton(onClick = onOpenHelp) {
                        Icon(
                            Icons.AutoMirrored.Filled.HelpOutline,
                            contentDescription = str(R.string.action_help),
                        )
                    }
                    Box {
                        IconButton(onClick = { showOverflowMenu = true }) {
                            Icon(
                                Icons.Default.MoreVert,
                                contentDescription = str(R.string.action_more_options),
                            )
                        }
                        DropdownMenu(
                            expanded = showOverflowMenu,
                            onDismissRequest = { showOverflowMenu = false },
                        ) {
                            DropdownMenuItem(
                                text = { Text(str(R.string.action_language)) },
                                leadingIcon = {
                                    Icon(Icons.Default.Language, contentDescription = null)
                                },
                                onClick = {
                                    showOverflowMenu = false
                                    onOpenLanguage()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(str(R.string.action_logout)) },
                                leadingIcon = {
                                    Icon(Icons.AutoMirrored.Filled.Logout, contentDescription = null)
                                },
                                onClick = {
                                    showOverflowMenu = false
                                    onLogout()
                                },
                            )
                        }
                    }
                },
            )
        },
        floatingActionButton = {
            FloatingActionButton(onClick = { showDirectUrlDialog = true }) {
                Icon(Icons.Default.Link, contentDescription = str(R.string.sites_fab_open_url))
            }
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(horizontal = 16.dp),
        ) {
            Spacer(modifier = Modifier.height(8.dp))
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                label = { Text(str(R.string.sites_search_label)) },
                singleLine = true,
                trailingIcon = {
                    IconButton(onClick = { loadSites(query) }) {
                        Icon(Icons.Default.Search, contentDescription = str(R.string.action_search))
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(modifier = Modifier.height(12.dp))

            when {
                loading -> {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator()
                    }
                }
                error != null -> {
                    Text(
                        text = error ?: "",
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.padding(16.dp),
                    )
                }
                sites.isEmpty() -> {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(str(R.string.sites_empty))
                    }
                }
                else -> {
                    LazyColumn(
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        items(sites, key = { it.url }) { site ->
                            Card(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onSelectSite(site) },
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surface
                                ),
                                elevation = CardDefaults.cardElevation(defaultElevation = 1.dp),
                            ) {
                                Column(modifier = Modifier.padding(14.dp)) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Text(
                                            text = site.title.ifBlank { site.url },
                                            style = MaterialTheme.typography.titleMedium,
                                            fontWeight = FontWeight.SemiBold,
                                            modifier = Modifier.weight(1f),
                                        )
                                        AssistChip(
                                            onClick = { onSelectSite(site) },
                                            label = { Text(site.role) },
                                        )
                                    }
                                    Spacer(modifier = Modifier.height(4.dp))
                                    Text(
                                        text = site.url,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                    if (!site.description.isNullOrBlank()) {
                                        Spacer(modifier = Modifier.height(4.dp))
                                        Text(
                                            text = site.description,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            maxLines = 2,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                        }
                        item { Spacer(modifier = Modifier.height(72.dp)) }
                    }
                }
            }
        }
    }

    if (showDirectUrlDialog) {
        AlertDialog(
            onDismissRequest = { showDirectUrlDialog = false },
            title = { Text(str(R.string.sites_direct_url_title)) },
            text = {
                OutlinedTextField(
                    value = directUrl,
                    onValueChange = { directUrl = it },
                    label = { Text(str(R.string.sites_direct_url_label)) },
                    placeholder = { Text(str(R.string.sites_direct_url_placeholder)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        showDirectUrlDialog = false
                        scope.launch {
                            loading = true
                            error = null
                            try {
                                val checked = repo.checkSite(directUrl.trim())
                                onSelectSite(checked)
                            } catch (e: Exception) {
                                error = e.message ?: res.getString(R.string.sites_error_open_url)
                            } finally {
                                loading = false
                            }
                        }
                    }
                ) {
                    Text(str(R.string.action_open))
                }
            },
            dismissButton = {
                TextButton(onClick = { showDirectUrlDialog = false }) {
                    Text(str(R.string.action_cancel))
                }
            },
        )
    }
}
