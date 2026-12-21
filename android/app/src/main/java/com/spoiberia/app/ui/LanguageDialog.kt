package com.spoiberia.app.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.spoiberia.app.R
import com.spoiberia.app.i18n.AppLanguage
import com.spoiberia.app.i18n.str
import java.util.Locale

@Composable
fun LanguageDialog(
    current: AppLanguage,
    resolvedLocale: Locale,
    onSelect: (AppLanguage) -> Unit,
    onDismiss: () -> Unit,
) {
    val autoLangName = if (resolvedLocale.language == "es") {
        str(R.string.language_name_es)
    } else {
        str(R.string.language_name_en)
    }

    val options = listOf(
        AppLanguage.AUTO to str(R.string.language_auto, autoLangName),
        AppLanguage.ES to str(R.string.language_es),
        AppLanguage.EN to str(R.string.language_en),
    )

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.language_dialog_title)) },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                options.forEach { (lang, label) ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable {
                                onSelect(lang)
                                onDismiss()
                            }
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(
                            selected = current == lang,
                            onClick = {
                                onSelect(lang)
                                onDismiss()
                            },
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodyLarge,
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text(str(R.string.action_close))
            }
        },
    )
}
