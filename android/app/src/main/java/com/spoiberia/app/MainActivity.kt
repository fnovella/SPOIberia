package com.spoiberia.app

import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import com.spoiberia.app.bridge.AuthStatus
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
import com.spoiberia.app.i18n.LanguagePrefs
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.ui.HelpDialog
import com.spoiberia.app.ui.HelpSection
import com.spoiberia.app.ui.LanguageDialog
import com.spoiberia.app.ui.LoginScreen
import com.spoiberia.app.ui.SiteDetailScreen
import com.spoiberia.app.ui.SitesScreen
import com.spoiberia.app.ui.theme.SpoIberiaTheme
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val repo = SpoRepository()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        setContent {
            val baseConfig = LocalConfiguration.current
            var appLanguage by remember { mutableStateOf(LanguagePrefs.load(applicationContext)) }
            val resolvedLocale = remember(appLanguage, baseConfig) {
                appLanguage.resolveLocale(baseConfig)
            }
            val localizedResources = remember(resolvedLocale, baseConfig) {
                val localizedConfig = Configuration(baseConfig).apply {
                    setLocale(resolvedLocale)
                }
                createConfigurationContext(localizedConfig).resources
            }

            var showLanguageDialog by remember { mutableStateOf(false) }
            var showHelpDialog by remember { mutableStateOf(false) }

            CompositionLocalProvider(LocalAppResources provides localizedResources) {
                SpoIberiaTheme {
                    val scope = rememberCoroutineScope()
                    var initialized by remember { mutableStateOf(false) }
                    var authStatus by remember { mutableStateOf(AuthStatus(authenticated = false)) }
                    var isLoggingIn by remember { mutableStateOf(false) }
                    var loginError by remember { mutableStateOf<String?>(null) }
                    var selectedSite by remember { mutableStateOf<SiteItem?>(null) }

                    LaunchedEffect(Unit) {
                        try {
                            repo.init(filesDir.absolutePath)
                            authStatus = repo.authStatus()
                        } catch (e: Exception) {
                            loginError = e.message
                        } finally {
                            initialized = true
                        }
                    }

                    val currentHelpSection = when {
                        !authStatus.authenticated -> HelpSection.LOGIN
                        selectedSite != null -> HelpSection.SITE_DETAIL
                        else -> HelpSection.SITES
                    }

                    BackHandler(enabled = !authStatus.authenticated && isLoggingIn) {
                        scope.launch {
                            runCatching { repo.cancelPkceLogin() }
                            isLoggingIn = false
                        }
                    }

                    BackHandler(enabled = authStatus.authenticated && selectedSite != null) {
                        selectedSite = null
                    }

                    when {
                        !initialized -> {
                            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                CircularProgressIndicator()
                            }
                        }
                        !authStatus.authenticated -> {
                            LoginScreen(
                                isLoggingIn = isLoggingIn,
                                errorMessage = loginError,
                                onStartLogin = { tenantOrEmail ->
                                    scope.launch {
                                        isLoggingIn = true
                                        loginError = null
                                        try {
                                            val start = repo.startPkceLogin(tenantOrEmail)
                                            val customTabs = CustomTabsIntent.Builder().build()
                                            customTabs.launchUrl(this@MainActivity, Uri.parse(start.authUrl))
                                            authStatus = repo.awaitPkceLogin()
                                        } catch (e: Exception) {
                                            loginError = e.message
                                                ?: localizedResources.getString(R.string.error_auth_failed)
                                        } finally {
                                            isLoggingIn = false
                                        }
                                    }
                                },
                                onCancelLogin = {
                                    scope.launch {
                                        runCatching { repo.cancelPkceLogin() }
                                        isLoggingIn = false
                                    }
                                },
                                onOpenHelp = { showHelpDialog = true },
                                onOpenLanguage = { showLanguageDialog = true },
                            )
                        }
                        selectedSite != null -> {
                            SiteDetailScreen(
                                repo = repo,
                                site = selectedSite!!,
                                onBack = { selectedSite = null },
                                onOpenHelp = { showHelpDialog = true },
                                onOpenLanguage = { showLanguageDialog = true },
                            )
                        }
                        else -> {
                            SitesScreen(
                                repo = repo,
                                authStatus = authStatus,
                                onSelectSite = { selectedSite = it },
                                onLogout = {
                                    scope.launch {
                                        runCatching { repo.logout() }
                                        selectedSite = null
                                        authStatus = AuthStatus(authenticated = false)
                                    }
                                },
                                onOpenHelp = { showHelpDialog = true },
                                onOpenLanguage = { showLanguageDialog = true },
                            )
                        }
                    }

                    if (showHelpDialog) {
                        HelpDialog(
                            currentSection = currentHelpSection,
                            onOpenLanguage = { showLanguageDialog = true },
                            onDismiss = { showHelpDialog = false },
                        )
                    }

                    if (showLanguageDialog) {
                        LanguageDialog(
                            current = appLanguage,
                            resolvedLocale = resolvedLocale,
                            onSelect = { chosen ->
                                appLanguage = chosen
                                LanguagePrefs.save(applicationContext, chosen)
                            },
                            onDismiss = { showLanguageDialog = false },
                        )
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
    }
}
