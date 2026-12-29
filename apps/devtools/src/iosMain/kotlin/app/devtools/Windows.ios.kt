package app.devtools

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

internal actual val ownWindows = false

@Composable
internal actual fun OwnWindow(
    title: String,
    place: WindowPlace?,
    width: Int,
    height: Int,
    resizable: Boolean,
    onPlaced: (WindowPlace) -> Unit,
    onClose: () -> Unit,
    content: @Composable (bar: Modifier, corner: Modifier) -> Unit,
) = Unit
