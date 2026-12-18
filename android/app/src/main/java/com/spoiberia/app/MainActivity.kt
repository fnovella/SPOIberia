package com.spoiberia.app

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import com.spoiberia.app.bridge.AuthStatus
import com.spoiberia.app.bridge.SiteItem
import com.spoiberia.app.bridge.SpoRepository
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
                                        loginError = e.message ?: "Error en autenticación"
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
                        )
                    }
                    selectedSite != null -> {
                        SiteDetailScreen(
                            repo = repo,
                            site = selectedSite!!,
                            onBack = { selectedSite = null },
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
