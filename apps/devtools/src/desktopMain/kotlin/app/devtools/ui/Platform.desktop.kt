package app.devtools.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.window.DialogProperties

internal actual val touchDevice = false

@Composable
internal actual fun prefersReducedMotion(): Boolean = false

@OptIn(ExperimentalComposeUiApi::class)
internal actual val wholeScreen = DialogProperties(
    usePlatformDefaultWidth = false,
    usePlatformInsets = false,
    useSoftwareKeyboardInset = false,
    scrimColor = Color.Transparent,
)

@Composable
internal actual fun NoSystemScrim() = Unit

