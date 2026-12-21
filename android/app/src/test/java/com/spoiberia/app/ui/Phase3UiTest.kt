package com.spoiberia.app.ui

import android.content.Context
import android.content.res.Configuration
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import com.spoiberia.app.bridge.StagingItem
import com.spoiberia.app.bridge.TransactionOpRecord
import com.spoiberia.app.bridge.TransactionRecord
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
class Phase3UiTest {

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
    fun historyListContent_rendersTransactionAndHandlesSelect() {
        var picked: TransactionRecord? = null
        val tx = TransactionRecord(
            id = 42,
            createdAt = "2026-12-21T12:00:00Z",
            source = "ANDROID_GROUP_MEMBER",
            status = "APPLIED",
            summary = "1 op applied",
            note = "Added Alice",
        )

        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    HistoryListContent(
                        transactions = listOf(tx),
                        allSites = false,
                        onFilterChange = {},
                        onReload = {},
                        onSelectTx = { picked = it },
                    )
                }
            }
        }

        composeRule.onNodeWithText("#42 • ANDROID_GROUP_MEMBER").assertIsDisplayed().performClick()
        assertEquals(42L, picked?.id)
        composeRule.onNodeWithText("APPLIED").assertIsDisplayed()
        composeRule.onNodeWithText("Added Alice").assertIsDisplayed()
    }

    @Test
    fun historyDetailContent_showsRevertButtonForAppliedTx() {
        val tx = TransactionRecord(id = 7, source = "ANDROID_STAGING", status = "APPLIED", summary = "2 ops")
        val ops = listOf(
            TransactionOpRecord(
                id = 100,
                transactionId = 7,
                seqOrder = 1,
                opType = "CREATE_FOLDER",
                targetLabel = "Documents/2026",
                status = "APPLIED",
            ),
        )

        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.ES) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    HistoryDetailContent(
                        tx = tx,
                        ops = ops,
                        busy = false,
                        onBack = {},
                        onRevertTx = {},
                        onRevertOp = {},
                    )
                }
            }
        }

        composeRule.onNodeWithText("Revertir TX").assertIsDisplayed()
        composeRule.onNodeWithText("Documents/2026").assertIsDisplayed()
    }

    @Test
    fun stagingContent_rendersPendingOpsAndApplyButton() {
        val items = listOf(
            StagingItem(index = 0, opType = "CREATE_FOLDER", label = "Create folder 'Documents/Test'"),
            StagingItem(index = 1, opType = "ASSIGN_FOLDER_ROLE", label = "Grant Read to Visitors"),
        )

        composeRule.setContent {
            val res = remember { localizedResources(AppLanguage.EN) }
            CompositionLocalProvider(LocalAppResources provides res) {
                SpoIberiaTheme {
                    StagingContent(
                        items = items,
                        note = "",
                        busy = false,
                        onNoteChange = {},
                        onReload = {},
                        onRemoveItem = {},
                        onClear = {},
                        onApplyClick = {},
                    )
                }
            }
        }

        composeRule.onNodeWithText("Pending operations (2)").assertIsDisplayed()
        composeRule.onNodeWithText("Apply all (2)").assertIsDisplayed()
        composeRule.onNodeWithText("Create folder 'Documents/Test'").assertIsDisplayed()
    }
}
