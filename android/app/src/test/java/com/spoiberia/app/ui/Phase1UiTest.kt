package com.spoiberia.app.ui

import android.content.Context
import android.content.res.Configuration
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollToNode
import androidx.test.core.app.ApplicationProvider
import com.spoiberia.app.bridge.LibrarySyncStatus
import com.spoiberia.app.bridge.SiteMembersLibraryRestrictionStatus
import com.spoiberia.app.bridge.SitePoliciesReport
import com.spoiberia.app.bridge.SiteSyncStatus
import com.spoiberia.app.i18n.AppLanguage
import com.spoiberia.app.i18n.LocalAppResources
import com.spoiberia.app.ui.theme.SpoIberiaTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Locale

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w411dp-h891dp-xxhdpi")
class Phase1UiTest {

    @get:Rule
    val composeRule = createComposeRule()

    private fun localizedResources(language: AppLanguage) =
        ApplicationProvider.getApplicationContext<Context>().let { ctx ->
            val locale = if (language == AppLanguage.ES) Locale("es") else Locale("en")
            ctx.createConfigurationContext(
                Configuration(ctx.resources.configuration).apply { setLocale(locale) }
            ).resources
        }

    @Test
    fun formatStorageBytes_formatsUnitsAccurately() {
        assertEquals("0 B", formatStorageBytes(0L))
        assertEquals("512 B", formatStorageBytes(512L))
        assertEquals("1.0 KB", formatStorageBytes(1024L))
        assertEquals("1.5 MB", formatStorageBytes(1536L * 1024L))
        assertEquals("2.0 GB", formatStorageBytes(2L * 1024L * 1024L * 1024L))
    }

    @Test
    fun sitePoliciesContent_rendersSiteAndLibraryPoliciesInEnglish() {
        val sample = SitePoliciesReport(
            syncStatus = SiteSyncStatus(
                siteUrl = "https://tenant.sharepoint.com/sites/Demo",
                siteTitle = "Demo",
                excludeFromOfflineClient = false,
                syncEnabled = true,
                membersCanShare = true,
                libraries = listOf(
                    LibrarySyncStatus(
                        id = "11111111-1111-1111-1111-111111111111",
                        title = "Shared Documents",
                        excludeFromOfflineClient = true,
                        syncEnabled = false,
                        shortcutButtonHidden = false,
                    )
                ),
            ),
            memberRestriction = SiteMembersLibraryRestrictionStatus(
                restricted = true,
            ),
        )

        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    SitePoliciesContent(
                        report = sample,
                        busy = false,
                        onReload = {},
                        onToggleSiteOfflineSync = {},
                        onToggleMembersCanShare = {},
                        onToggleMembersLibraryRestriction = {},
                        onToggleLibraryOfflineSync = { _, _ -> },
                        onToggleLibraryShortcuts = { _, _ -> },
                    )
                }
            }
        }

        composeRule.onNodeWithText("Site policies").assertIsDisplayed()
        composeRule.onNodeWithText("Site offline sync").assertIsDisplayed()
        composeRule.onNodeWithText("Members can share").assertIsDisplayed()
        composeRule.onNodeWithText("Restrict library management by members").assertIsDisplayed()
        composeRule.onNodeWithText("Library policies (1)").assertIsDisplayed()
        composeRule.onNodeWithText("Shared Documents").assertIsDisplayed()
    }

    @Test
    fun helpDialog_includesPoliciesCardInSpanish() {
        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.ES) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    HelpDialog(
                        currentSection = HelpSection.SITE_DETAIL,
                        onOpenLanguage = {},
                        onDismiss = {},
                    )
                }
            }
        }

        composeRule.onNodeWithText("Ayuda de SPOIberia").assertIsDisplayed()
        composeRule.onNode(hasScrollAction()).performScrollToNode(hasText("Políticas del sitio"))
        composeRule.onNodeWithText("Políticas del sitio").assertIsDisplayed()
    }
}
