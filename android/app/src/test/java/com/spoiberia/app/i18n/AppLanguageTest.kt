package com.spoiberia.app.i18n

import android.content.Context
import android.content.res.Configuration
import androidx.test.core.app.ApplicationProvider
import com.spoiberia.app.R
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Locale

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AppLanguageTest {

    @Test
    fun fromCode_parsesKnownValuesAndDefaultsToAuto() {
        assertEquals(AppLanguage.ES, AppLanguage.fromCode("es"))
        assertEquals(AppLanguage.ES, AppLanguage.fromCode("ES"))
        assertEquals(AppLanguage.EN, AppLanguage.fromCode("en"))
        assertEquals(AppLanguage.EN, AppLanguage.fromCode("EN"))
        assertEquals(AppLanguage.AUTO, AppLanguage.fromCode("auto"))
        assertEquals(AppLanguage.AUTO, AppLanguage.fromCode(null))
        assertEquals(AppLanguage.AUTO, AppLanguage.fromCode("fr"))
    }

    @Test
    fun resolveLocale_respectsExplicitAndAutoSettings() {
        val esConfig = Configuration().apply { setLocale(Locale("es", "ES")) }
        val esMxConfig = Configuration().apply { setLocale(Locale("es", "MX")) }
        val enConfig = Configuration().apply { setLocale(Locale("en", "US")) }
        val frConfig = Configuration().apply { setLocale(Locale("fr", "FR")) }

        assertEquals("es", AppLanguage.ES.resolveLocale(enConfig).language)
        assertEquals("en", AppLanguage.EN.resolveLocale(esConfig).language)

        assertEquals("es", AppLanguage.AUTO.resolveLocale(esConfig).language)
        assertEquals("es", AppLanguage.AUTO.resolveLocale(esMxConfig).language)
        assertEquals("en", AppLanguage.AUTO.resolveLocale(enConfig).language)
        assertEquals("en", AppLanguage.AUTO.resolveLocale(frConfig).language)
    }

    @Test
    fun languagePrefs_persistsSelection() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        context.getSharedPreferences("spoiberia_prefs", Context.MODE_PRIVATE).edit().clear().commit()

        assertEquals(AppLanguage.AUTO, LanguagePrefs.load(context))

        LanguagePrefs.save(context, AppLanguage.ES)
        assertEquals(AppLanguage.ES, LanguagePrefs.load(context))

        LanguagePrefs.save(context, AppLanguage.EN)
        assertEquals(AppLanguage.EN, LanguagePrefs.load(context))
    }

    @Test
    fun localizedResources_returnExpectedStringsForEnglishAndSpanish() {
        val context = ApplicationProvider.getApplicationContext<Context>()

        val enRes = context.createConfigurationContext(
            Configuration(context.resources.configuration).apply { setLocale(Locale("en")) }
        ).resources
        val esRes = context.createConfigurationContext(
            Configuration(context.resources.configuration).apply { setLocale(Locale("es")) }
        ).resources

        assertEquals("Sign in with Microsoft", enRes.getString(R.string.login_button))
        assertEquals("SharePoint Sites", enRes.getString(R.string.sites_title))
        assertEquals("SPOIberia Help", enRes.getString(R.string.help_title))

        assertEquals("Iniciar sesión con Microsoft", esRes.getString(R.string.login_button))
        assertEquals("Sitios SharePoint", esRes.getString(R.string.sites_title))
        assertEquals("Ayuda de SPOIberia", esRes.getString(R.string.help_title))
    }
}
