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
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.test.core.app.ApplicationProvider
import com.spoiberia.app.bridge.RecycleBinItem
import com.spoiberia.app.bridge.RecycleBinReport
import com.spoiberia.app.bridge.RoleDefinition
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
class Phase2UiTest {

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
    fun siteMoreMenu_rendersAllFourSectionsAndSelectsMatrix() {
        var selected: MoreSection? = null
        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    SiteMoreMenu(onSelect = { selected = it })
                }
            }
        }

        composeRule.onNodeWithText("Site Policies").assertIsDisplayed()
        composeRule.onNodeWithText("Recycle Bin").assertIsDisplayed()
        composeRule.onNodeWithText("Permission Levels (Roles)").assertIsDisplayed()
        composeRule.onNodeWithText("Permissions Matrix").assertIsDisplayed().performClick()
        assertEquals(MoreSection.MATRIX, selected)
    }

    @Test
    fun recycleBinContent_filtersAndShowsRestoreButton() {
        val report = RecycleBinReport(
            totalItems = 2,
            totalSizeBytes = 2048L,
            items = listOf(
                RecycleBinItem(
                    id = "1",
                    title = "Report.xlsx",
                    leafName = "Report.xlsx",
                    dirName = "Shared Documents",
                    isFolder = false,
                    itemState = 1,
                    sizeBytes = 1024L,
                    deletedDate = "2026-12-20T10:00:00Z",
                ),
                RecycleBinItem(
                    id = "2",
                    title = "OldFolder",
                    leafName = "OldFolder",
                    dirName = "Archive",
                    isFolder = true,
                    itemState = 2,
                    sizeBytes = 1024L,
                    deletedDate = "2026-12-19T10:00:00Z",
                ),
            ),
        )

        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    RecycleBinContent(
                        report = report,
                        query = "",
                        stageFilter = 0,
                        typeFilter = 2, // folders only
                        selectedIds = setOf("2"),
                        busy = false,
                        onQueryChange = {},
                        onStageFilterChange = {},
                        onTypeFilterChange = {},
                        onToggleSelect = {},
                        onReload = {},
                        onRestoreClick = {},
                    )
                }
            }
        }

        composeRule.onNodeWithText("OldFolder").assertIsDisplayed()
        composeRule.onNodeWithText("Report.xlsx").assertDoesNotExist()
        composeRule.onNodeWithText("Restore selected (1)").assertIsDisplayed()
    }

    @Test
    fun rolesContent_showsBuiltinAndCustomBadges() {
        val roles = listOf(
            RoleDefinition(id = 1, name = "Read", description = "Read items", roleTypeKind = 2),
            RoleDefinition(id = 2, name = "Custom Viewer", description = "Only view", roleTypeKind = 0),
        )

        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.ES) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    RolesContent(
                        roles = roles,
                        onNewRole = {},
                        onExportJson = {},
                        onImportJson = {},
                        onEditRole = {},
                        onDeleteRole = {},
                    )
                }
            }
        }

        composeRule.onNodeWithText("Read").assertIsDisplayed()
        composeRule.onNodeWithText("Integrado").assertIsDisplayed()
        composeRule.onNodeWithText("Custom Viewer").assertIsDisplayed()
        composeRule.onNodeWithText("Custom").assertIsDisplayed()
    }

    @Test
    fun helpDialog_includesMoreToolsCardInEnglish() {
        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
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

        composeRule.onNode(hasScrollAction())
            .performScrollToNode(hasText("More Tools (Recycle Bin, Roles, Matrix, Staging & History)"))
        composeRule.onNodeWithText("More Tools (Recycle Bin, Roles, Matrix, Staging & History)").assertIsDisplayed()
    }
}
