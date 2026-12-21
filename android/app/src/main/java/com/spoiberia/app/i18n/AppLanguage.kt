package com.spoiberia.app.i18n

import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import java.util.Locale

enum class AppLanguage(val code: String) {
    AUTO("auto"),
    ES("es"),
    EN("en");

    fun resolveLocale(baseConfig: Configuration): Locale = when (this) {
        ES -> Locale("es")
        EN -> Locale("en")
        AUTO -> {
            val sysLang = baseConfig.locales[0]?.language?.lowercase(Locale.ROOT).orEmpty()
            if (sysLang == "es") Locale("es") else Locale("en")
        }
    }

    companion object {
        fun fromCode(code: String?): AppLanguage = when (code?.lowercase(Locale.ROOT)) {
            "es" -> ES
            "en" -> EN
            else -> AUTO
        }
    }
}

object LanguagePrefs {
    private const val PREFS_NAME = "spoiberia_prefs"
    private const val KEY_LANGUAGE = "app_language"

    fun load(context: Context): AppLanguage {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return AppLanguage.fromCode(prefs.getString(KEY_LANGUAGE, AppLanguage.AUTO.code))
    }

    fun save(context: Context, language: AppLanguage) {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        prefs.edit().putString(KEY_LANGUAGE, language.code).apply()
    }
}

val LocalAppResources = staticCompositionLocalOf<Resources> {
    error("LocalAppResources not provided")
}

@Composable
fun str(@StringRes id: Int): String = LocalAppResources.current.getString(id)

@Composable
fun str(@StringRes id: Int, vararg args: Any): String = LocalAppResources.current.getString(id, *args)
