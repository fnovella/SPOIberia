package com.spoiberia.app.ui

import android.content.Context
import android.content.res.Configuration
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import com.spoiberia.app.i18n.AppLanguage
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.ui.theme.SpoIberiaTheme
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Locale

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w411dp-h891dp-xxhdpi")
class LocalizationAndHelpUiTest {

    @get:Rule
    val composeRule = createComposeRule()

    private fun localizedResources(language: AppLanguage) =
        ApplicationProvider.getApplicationContext<Context>().let { ctx ->
            val locale = when (language) {
                AppLanguage.ES -> Locale("es")
                else -> Locale("en")
            }
            ctx.createConfigurationContext(
                Configuration(ctx.resources.configuration).apply { setLocale(locale) }
            ).resources
        }

    @Test
    fun loginScreen_switchesLanguageLiveViaDialog() {
        composeRule.setContent {
            var lang by remember { mutableStateOf(AppLanguage.EN) }
            var showLangDialog by remember { mutableStateOf(false) }
            val res = remember(lang) { localizedResources(lang) }

            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    LoginScreen(
                        isLoggingIn = false,
                        errorMessage = null,
                        onStartLogin = {},
                        onCancelLogin = {},
                        onOpenHelp = {},
                        onOpenLanguage = { showLangDialog = true },
                    )
                    if (showLangDialog) {
                        LanguageDialog(
                            current = lang,
                            resolvedLocale = Locale(if (lang == AppLanguage.ES) "es" else "en"),
                            onSelect = { lang = it },
                            onDismiss = { showLangDialog = false },
                        )
                    }
                }
            }
        }

        composeRule.onNodeWithText("Sign in with Microsoft").assertIsDisplayed()
        composeRule.onNodeWithText("SharePoint Online Administration").assertIsDisplayed()

        composeRule.onNodeWithContentDescription("Language").performClick()
        composeRule.onNodeWithText("Español").performClick()

        composeRule.onNodeWithText("Iniciar sesión con Microsoft").assertIsDisplayed()
        composeRule.onNodeWithText("Administración de SharePoint Online").assertIsDisplayed()
    }

    @Test
    fun helpDialog_showsEnglishContentAndCloses() {
        var dismissed = false
        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    HelpDialog(
                        currentSection = HelpSection.LOGIN,
                        onOpenLanguage = {},
                        onDismiss = { dismissed = true },
                    )
                }
            }
        }

        composeRule.onNodeWithText("SPOIberia Help").assertIsDisplayed()
        composeRule.onNodeWithText("Authentication (OAuth2 + PKCE)").assertIsDisplayed()
        composeRule.onNodeWithText("Current screen").assertIsDisplayed()

        composeRule.onNodeWithContentDescription("Close").performClick()
        assertTrue(dismissed)
    }

    @Test
    fun helpDialog_showsSpanishContentForSitesSection() {
        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.ES) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    HelpDialog(
                        currentSection = HelpSection.SITES,
                        onOpenLanguage = {},
                        onDismiss = {},
                    )
                }
            }
        }

        composeRule.onNodeWithText("Ayuda de SPOIberia").assertIsDisplayed()
        composeRule.onNodeWithText("Sitios SharePoint").assertIsDisplayed()
        composeRule.onNodeWithText("Pantalla actual").assertIsDisplayed()
    }

    @Test
    fun helpDialog_switchesLanguageLiveFromTopBar() {
        composeRule.setContent {
            var lang by remember { mutableStateOf(AppLanguage.ES) }
            var showLangDialog by remember { mutableStateOf(false) }
            val res = remember(lang) { localizedResources(lang) }

            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    HelpDialog(
                        currentSection = HelpSection.LOGIN,
                        onOpenLanguage = { showLangDialog = true },
                        onDismiss = {},
                    )
                    if (showLangDialog) {
                        LanguageDialog(
                            current = lang,
                            resolvedLocale = Locale(if (lang == AppLanguage.ES) "es" else "en"),
                            onSelect = { lang = it },
                            onDismiss = { showLangDialog = false },
                        )
                    }
                }
            }
        }

        composeRule.onNodeWithText("Ayuda de SPOIberia").assertIsDisplayed()

        composeRule.onNodeWithContentDescription("Idioma").performClick()
        composeRule.onNodeWithText("English").performClick()

        composeRule.onNodeWithText("SPOIberia Help").assertIsDisplayed()
    }
}
