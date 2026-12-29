package app.foundation.designsystem

import android.app.Activity
import android.content.res.Configuration
import android.os.LocaleList
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ProvidedValue
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import java.util.Locale

internal actual val touchDevice = true

@Composable
internal actual fun prefersReducedMotion(): Boolean {
    val context = LocalContext.current
    return remember { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}

@Composable
internal actual fun SystemBars(dark: Boolean) {
    val view = LocalView.current
    val window = (view.context as? Activity)?.window ?: return
    SideEffect {
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = !dark
            isAppearanceLightNavigationBars = !dark
        }
    }
}

internal actual val wholeScreen = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)

@Composable
internal actual fun NoSystemScrim() {
    val window = (LocalView.current.parent as? DialogWindowProvider)?.window
    SideEffect { window?.setDimAmount(0f) }
}

actual object AppLanguage {
    private var ofDevice: Locale? = null

    actual val current: String
        @Composable get() = LocalConfiguration.current.locales[0].language.modern()

    @Composable
    actual infix fun provides(language: String?): ProvidedValue<*> {
        val device = ofDevice ?: Locale.getDefault().also { ofDevice = it }
        val locale = language?.let(Locale::forLanguageTag) ?: device
        Locale.setDefault(locale)
        val configuration = Configuration(LocalConfiguration.current).apply { setLocales(LocaleList(locale)) }
        val resources = LocalContext.current.resources
        @Suppress("DEPRECATION")
        resources.updateConfiguration(configuration, resources.displayMetrics)
        return LocalConfiguration provides configuration
    }

    /** Java's old code for Indonesian. */
    private fun String.modern() = if (this == "in") "id" else this
}
