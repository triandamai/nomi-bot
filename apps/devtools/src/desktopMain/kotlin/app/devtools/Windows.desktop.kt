package app.devtools

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogModalityType
import androidx.compose.ui.window.DialogWindow
import androidx.compose.ui.window.WindowDecoration
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.rememberDialogState
import java.awt.Dimension
import java.awt.Frame
import java.awt.GraphicsEnvironment
import java.awt.MouseInfo
import java.awt.Point
import java.awt.Rectangle
import java.awt.Window

internal actual val ownWindows: Boolean get() = !GraphicsEnvironment.isHeadless()

/** Its bar can be reached, also after a screen was unplugged. */
private fun Rectangle.isReachable(): Boolean {
    val bar = Rectangle(x, y, width, 40)
    return GraphicsEnvironment.getLocalGraphicsEnvironment().screenDevices.any {
        val seen = it.defaultConfiguration.bounds.intersection(bar)
        seen.width >= 80 && seen.height >= 20
    }
}

/** At the lower right of the app and partly beside it, as far as the screen goes. */
internal fun besideApp(app: Rectangle, screen: Rectangle, width: Int, height: Int): Rectangle {
    val gap = 16
    val x = minOf(app.x + app.width - width / 2, screen.x + screen.width - width - gap)
    val y = minOf(app.y + app.height - height + gap, screen.y + screen.height - height - gap)
    return Rectangle(maxOf(x, screen.x + gap), maxOf(y, screen.y + gap), width, height)
}

private fun startOf(place: WindowPlace?, width: Int, height: Int): Rectangle {
    val left = place?.let { Rectangle(it.x, it.y, it.width, it.height) }
    if (left != null && left.isReachable()) return left
    val app = Window.getWindows().filter { it is Frame && it.isVisible }.let { all -> all.find { it.isFocused } ?: all.firstOrNull() }
    val screen = app?.graphicsConfiguration ?: GraphicsEnvironment.getLocalGraphicsEnvironment().defaultScreenDevice.defaultConfiguration
    return besideApp(app?.bounds ?: screen.bounds, screen.bounds, width, height)
}

@OptIn(ExperimentalComposeUiApi::class)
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
) {
    val start = remember { startOf(place, width, height) }
    val state = rememberDialogState(WindowPosition(start.x.dp, start.y.dp), start.width.dp, start.height.dp)
    DialogWindow(
        onCloseRequest = onClose,
        state = state,
        title = title,
        decoration = WindowDecoration.Undecorated(),
        transparent = true,
        resizable = resizable,
        modalityType = DialogModalityType.Modeless,
    ) {
        val placed by rememberUpdatedState(onPlaced)
        DisposableEffect(window) {
            if (resizable) window.minimumSize = Dimension(SmallestWidth, SmallestHeight)
            // Written once, when it is closed, and not for every step of a move.
            onDispose { with(window) { placed(WindowPlace(x, y, this.width, this.height)) } }
        }
        content(
            Modifier.dragsWindow(window) { from, by -> setLocation(from.x + by.x, from.y + by.y) },
            Modifier.dragsWindow(window) { from, by ->
                setSize((from.width + by.x).coerceAtLeast(SmallestWidth), (from.height + by.y).coerceAtLeast(SmallestHeight))
            },
        )
    }
}

/** Follows the pointer on the screen. In the window it hardly moves, since that goes along. */
private fun Modifier.dragsWindow(window: Window, change: Window.(from: Rectangle, by: Point) -> Unit) = pointerInput(window) {
    var pointer = Point()
    var from = Rectangle()
    detectDragGestures(
        onDragStart = {
            pointer = MouseInfo.getPointerInfo().location
            from = window.bounds
        },
    ) { input, _ ->
        input.consume()
        val now = MouseInfo.getPointerInfo().location
        window.change(from, Point(now.x - pointer.x, now.y - pointer.y))
    }
}
