// Written by scripts/tokens.mjs from web/src/lib/ui/tokens.css. Change it there.
package app.foundation.designsystem

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

@Immutable
class Colors(
    val bg: Color,
    val surface: Color,
    val surface2: Color,
    val surfaceHover: Color,
    val elevated: Color,
    val border: Color,
    val borderStrong: Color,
    val inputBorder: Color,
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
    val scrim: Color,
    val shadow: Color,
)

internal val LightColors = Colors(
    bg = Color(0xFFFAFAF9),
    surface = Color(0xFFFFFFFF),
    surface2 = Color(0xFFF2F2EF),
    surfaceHover = Color(0xFFEDEDEA),
    elevated = Color(0xFFFFFFFF),
    border = Color(0x14000000),
    borderStrong = Color(0x24000000),
    inputBorder = Color(0x70000000),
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
    scrim = Color(0x52000000),
    shadow = Color(0x24000000),
)

internal val DarkColors = Colors(
    bg = Color(0xFF080A0C),
    surface = Color(0xFF131519),
    surface2 = Color(0xFF1A1D21),
    surfaceHover = Color(0xFF1F2227),
    elevated = Color(0xFF171A1E),
    border = Color(0x14FFFFFF),
    borderStrong = Color(0x24FFFFFF),
    inputBorder = Color(0x5CFFFFFF),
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
    scrim = Color(0x8F000000),
    shadow = Color(0x99000000),
)

/** Sizes in `dp`, or `sp` for text. */
object Sizes {
    const val rSm = 8
    const val rMd = 12
    const val rLg = 16
    const val rSheet = 24
    const val rPill = 999
    const val textLg = 18
    const val textMd = 14
    const val textSm = 12
    const val textInputTouch = 16
    const val weightRegular = 400
    const val weightMedium = 500
    const val topbarH = 56
    const val railW = 224
    const val listW = 320
    const val touch = 44
}

object Motion {
    const val durFast = 120
    const val durBase = 180
    const val durSheet = 400
    val easeOut = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)
    val easeInOut = CubicBezierEasing(0.77f, 0f, 0.175f, 1f)
    val easeDrawer = CubicBezierEasing(0.32f, 0.72f, 0f, 1f)
}
