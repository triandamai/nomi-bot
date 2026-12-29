package app.foundation.designsystem

import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.key
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.foundation.designsystem.resources.Res
import app.foundation.designsystem.resources.geist
import org.jetbrains.compose.resources.Font

enum class ThemeChoice { System, Light, Dark }

private val LocalColors = staticCompositionLocalOf { LightColors }
private val LocalFont = staticCompositionLocalOf<FontFamily> { FontFamily.SansSerif }
private val LocalReducedMotion = staticCompositionLocalOf { false }

/** People point with a finger here, so controls are bigger. */
internal expect val touchDevice: Boolean

@Composable
internal expect fun prefersReducedMotion(): Boolean

/** For a dialog that covers the whole screen, the system's bars included, and darkens it itself. */
internal expect val wholeScreen: DialogProperties

/** Inside a dialog that darkens the screen itself, so that the system doesn't as well. */
@Composable
internal expect fun NoSystemScrim()

/** Colors and text of the current theme. */
object Ui {
    val colors: Colors @Composable @ReadOnlyComposable get() = LocalColors.current

    /** Keep fades, and drop movement and loops. */
    val reducedMotion: Boolean @Composable @ReadOnlyComposable get() = LocalReducedMotion.current

    val large: TextStyle @Composable @ReadOnlyComposable get() = style(Sizes.textLg, 24, FontWeight.Medium)
    val title: TextStyle @Composable @ReadOnlyComposable get() = style(Sizes.textMd, 20, FontWeight.Medium)
    val body: TextStyle @Composable @ReadOnlyComposable get() = style(Sizes.textMd, 20, FontWeight.Normal)
    val small: TextStyle @Composable @ReadOnlyComposable get() = style(Sizes.textSm, 16, FontWeight.Normal)
    val smallTitle: TextStyle @Composable @ReadOnlyComposable get() = style(Sizes.textSm, 16, FontWeight.Medium)

    /** Phones zoom in on inputs with smaller text. */
    internal val input: TextStyle
        @Composable @ReadOnlyComposable
        get() = if (touchDevice) style(Sizes.textInputTouch, 24, FontWeight.Normal) else body

    @Composable
    @ReadOnlyComposable
    private fun style(size: Int, line: Int, weight: FontWeight) = TextStyle(
        color = colors.text,
        fontFamily = LocalFont.current,
        fontWeight = weight,
        fontSize = size.sp,
        lineHeight = line.sp,
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}

object Shapes {
    val small = RoundedCornerShape(Sizes.rSm.dp)
    val medium = RoundedCornerShape(Sizes.rMd.dp)
    val large = RoundedCornerShape(Sizes.rLg.dp)
    val sheet = RoundedCornerShape(topStart = Sizes.rSheet.dp, topEnd = Sizes.rSheet.dp)
    val pill = RoundedCornerShape(Sizes.rPill.dp)
}

/**
 * Wraps the whole app.
 *
 * @param language `en`, `id`, or null for the language of the device.
 */
@Composable
fun UiTheme(
    theme: ThemeChoice = ThemeChoice.System,
    language: String? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val dark = when (theme) {
        ThemeChoice.System -> isSystemInDarkTheme()
        ThemeChoice.Light -> false
        ThemeChoice.Dark -> true
    }
    val colors = if (dark) DarkColors else LightColors
    CompositionLocalProvider(AppLanguage provides language) {
        // Texts are read again when the language changes.
        key(language) {
            val font = FontFamily(
                listOf(FontWeight.Normal, FontWeight.Medium).map {
                    Font(Res.font.geist, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight)))
                },
            )
            CompositionLocalProvider(
                LocalColors provides colors,
                LocalFont provides font,
                LocalReducedMotion provides prefersReducedMotion(),
                LocalTextSelectionColors provides TextSelectionColors(colors.accent, colors.accent.copy(alpha = 0.3f)),
            ) {
                SystemBars(dark)
                Box(Modifier.fillMaxSize().background(colors.bg), content = content)
            }
        }
    }
}

/** Icons in the status bar that can be read on the theme's background. */
@Composable
internal expect fun SystemBars(dark: Boolean)
