package app.foundation.designsystem

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ProvidedValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.window.DialogProperties
import platform.Foundation.NSLocale
import platform.Foundation.NSUserDefaults
import platform.Foundation.preferredLanguages
import platform.UIKit.UIAccessibilityIsReduceMotionEnabled

internal actual val touchDevice = true

@Composable
internal actual fun prefersReducedMotion(): Boolean = UIAccessibilityIsReduceMotionEnabled()

// Follows the system's theme. The app is drawn below the bar, which adapts by itself.
@Composable
internal actual fun SystemBars(dark: Boolean) = Unit

@OptIn(ExperimentalComposeUiApi::class)
internal actual val wholeScreen = DialogProperties(
    usePlatformDefaultWidth = false,
    usePlatformInsets = false,
    useSoftwareKeyboardInset = false,
    scrimColor = Color.Transparent,
)

@Composable
internal actual fun NoSystemScrim() = Unit

actual object AppLanguage {
    private const val KEY = "AppleLanguages"
    private val local = staticCompositionLocalOf { "en" }

    actual val current: String
        @Composable get() = local.current

    @Composable
    actual infix fun provides(language: String?): ProvidedValue<*> {
        val defaults = NSUserDefaults.standardUserDefaults
        if (language == null) defaults.removeObjectForKey(KEY) else defaults.setObject(listOf(language), KEY)
        val now = language ?: (NSLocale.preferredLanguages.firstOrNull() as? String ?: "en")
        return local provides now.substringBefore('-')
    }
}
