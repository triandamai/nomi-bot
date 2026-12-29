package app.devtools.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.window.DialogProperties

internal expect val touchDevice: Boolean

@Composable
internal expect fun prefersReducedMotion(): Boolean

/** For a dialog that covers the whole screen, the system's bars included, and darkens it itself. */
internal expect val wholeScreen: DialogProperties

/** Inside a dialog that darkens the screen itself, so that the system doesn't as well. */
@Composable
internal expect fun NoSystemScrim()
