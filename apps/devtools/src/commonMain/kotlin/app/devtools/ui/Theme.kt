package app.devtools.ui

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.key
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.devtools.resources.Res
import app.devtools.resources.geist
import org.jetbrains.compose.resources.Font

/** What DevTools looks like. `System` follows the device. */
enum class DevToolsTheme { System, Light, Dark }

@Immutable
internal class DevColors(
    val surface: Color,
    val surface2: Color,
    val surfaceHover: Color,
    val elevated: Color,
    val border: Color,
    val borderStrong: Color,
    val text: Color,
    val text2: Color,
    val text3: Color,
    val accent: Color,
    val accentInk: Color,
    val accentSoft: Color,
    val accentText: Color,
    val warn: Color,
    val warnSoft: Color,
    val danger: Color,
    val dangerSoft: Color,
    val knob: Color,
    val scrim: Color,
    val shadow: Color,
)

private val Light = DevColors(
    surface = Color(0xFFFFFFFF),
    surface2 = Color(0xFFF2F2EF),
    surfaceHover = Color(0xFFEDEDEA),
    elevated = Color(0xFFFFFFFF),
    border = Color(0x14000000),
    borderStrong = Color(0x24000000),
    text = Color(0xFF0E1114),
    text2 = Color(0xFF474B50),
    text3 = Color(0xFF63666B),
    accent = Color(0xFF007F51),
    accentInk = Color(0xFFF9FDFB),
    accentSoft = Color(0x1C008E58),
    accentText = Color(0xFF00643F),
    warn = Color(0xFF974D00),
    warnSoft = Color(0x2EEB9F2C),
    danger = Color(0xFFC51D28),
    dangerSoft = Color(0x1AD73337),
    knob = Color(0xFFFFFFFF),
    scrim = Color(0x52000000),
    shadow = Color(0x24000000),
)

private val Dark = DevColors(
    surface = Color(0xFF131519),
    surface2 = Color(0xFF1A1D21),
    surfaceHover = Color(0xFF1F2227),
    elevated = Color(0xFF171A1E),
    border = Color(0x14FFFFFF),
    borderStrong = Color(0x24FFFFFF),
    text = Color(0xFFEEF0F3),
    text2 = Color(0xFFB1B4B9),
    text3 = Color(0xFF92959A),
    accent = Color(0xFF3FCF95),
    accentInk = Color(0xFF010F07),
    accentSoft = Color(0x243FCF95),
    accentText = Color(0xFF6BDEAA),
    warn = Color(0xFFF2B54A),
    warnSoft = Color(0x24F2B54A),
    danger = Color(0xFFFD736F),
    dangerSoft = Color(0x24FD736F),
    knob = Color(0xFFFFFFFF),
    scrim = Color(0x8F000000),
    shadow = Color(0x99000000),
)

private val LocalColors = staticCompositionLocalOf { Light }
private val LocalFont = staticCompositionLocalOf<FontFamily> { FontFamily.SansSerif }
private val LocalReducedMotion = staticCompositionLocalOf { false }

/** People point with a finger here, so controls are bigger. */
internal val LocalTouch = staticCompositionLocalOf { touchDevice }

/** Colors and text of the current theme. */
internal object Dev {
    val colors: DevColors @Composable @ReadOnlyComposable get() = LocalColors.current
    val touch: Boolean @Composable @ReadOnlyComposable get() = LocalTouch.current

    /** Keep fades, and drop movement and loops. */
    val reducedMotion: Boolean @Composable @ReadOnlyComposable get() = LocalReducedMotion.current

    val large: TextStyle @Composable @ReadOnlyComposable get() = style(18, 24, FontWeight.Medium)
    val title: TextStyle @Composable @ReadOnlyComposable get() = style(14, 20, FontWeight.Medium)
    val body: TextStyle @Composable @ReadOnlyComposable get() = style(14, 20, FontWeight.Normal)
    val small: TextStyle @Composable @ReadOnlyComposable get() = style(12, 16, FontWeight.Normal)
    val smallTitle: TextStyle @Composable @ReadOnlyComposable get() = style(12, 16, FontWeight.Medium)

    /** Phones zoom in on inputs with smaller text. */
    val input: TextStyle @Composable @ReadOnlyComposable get() = if (touch) style(16, 24, FontWeight.Normal) else body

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

/** For what a computer reads, such as paths and payloads. Nothing else. */
internal val TextStyle.code: TextStyle get() = copy(fontFamily = FontFamily.Monospace)

internal object Shapes {
    val small = RoundedCornerShape(8.dp)
    val medium = RoundedCornerShape(12.dp)
    val large = RoundedCornerShape(16.dp)
    val sheet = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
    val pill = RoundedCornerShape(percent = 50)
}

internal object Motion {
    const val FAST = 120
    const val BASE = 180
    const val SHEET = 400
    val easeOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)
    val easeDrawer = CubicBezierEasing(0.32f, 0.72f, 0f, 1f)
}

/** Texts are read again when the [language] of the app changes. */
@Composable
internal fun DevTheme(theme: DevToolsTheme, language: String?, content: @Composable () -> Unit) = key(language) {
    val dark = when (theme) {
        DevToolsTheme.System -> isSystemInDarkTheme()
        DevToolsTheme.Light -> false
        DevToolsTheme.Dark -> true
    }
    val colors = if (dark) Dark else Light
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
        content = content,
    )
}
