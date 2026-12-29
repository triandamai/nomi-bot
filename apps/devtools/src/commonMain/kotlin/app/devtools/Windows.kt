package app.devtools

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.Dev
import app.devtools.ui.DevIcon
import app.devtools.ui.Icons
import app.devtools.ui.Motion
import app.devtools.ui.Shapes
import kotlin.math.roundToInt
import org.jetbrains.compose.resources.stringResource

/** Whether DevTools can have windows of its own here, beside the app's. */
internal expect val ownWindows: Boolean

/**
 * A window without a frame that stays above the app's own. It starts where it was left, or else at the
 * lower right of the app. The content gets what moves it and what resizes it.
 */
@Composable
internal expect fun OwnWindow(
    title: String,
    place: WindowPlace?,
    width: Int,
    height: Int,
    resizable: Boolean,
    onPlaced: (WindowPlace) -> Unit,
    onClose: () -> Unit,
    content: @Composable (bar: Modifier, corner: Modifier) -> Unit,
)

internal const val SmallestWidth = 360
internal const val SmallestHeight = 400

private const val FADED = 0.4f

/** From this width there is room for a list and its detail. */
private val WideWindow = 640.dp

/** What is in the window. [faded] while someone works in the app, until the pointer comes back. */
@Composable
internal fun WindowContent(state: DevToolsState, actions: DevToolsActions, faded: Boolean, bar: Modifier, corner: Modifier, modifier: Modifier = Modifier) {
    val alpha by animateFloatAsState(if (faded) FADED else 1f, tween(Motion.BASE))
    val title = stringResource(Res.string.devtools_title)
    BackThrough(state, actions)
    BoxWithConstraints(
        modifier.alpha(alpha).clip(Shapes.large).background(Dev.colors.surface).border(1.dp, Dev.colors.borderStrong, Shapes.large)
            .pointerInput(Unit) { detectTapGestures {} }
            .semantics { paneTitle = title },
    ) {
        if (maxWidth >= WideWindow) WideDevTools(state, actions, bar) else NarrowDevTools(state, actions, bar, inSheet = false)
        Box(corner.align(Alignment.BottomEnd).size(24.dp), contentAlignment = Alignment.BottomEnd) {
            // Small enough to stay clear of a button in the footer.
            DevIcon(Icons.Resize, Modifier.padding(4.dp), size = 10.dp, color = Dev.colors.text3)
        }
    }
}

/** The window inside a wide app, on a tablet for example. */
@Composable
internal fun InAppWindow(state: DevToolsState, actions: DevToolsActions, faded: Boolean, onReturn: () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(8.dp)) {
        val roomWidth = maxWidth.value.toInt()
        val roomHeight = maxHeight.value.toInt()
        fun fit(place: WindowPlace): WindowPlace {
            val width = place.width.coerceIn(minOf(SmallestWidth, roomWidth), roomWidth)
            val height = place.height.coerceIn(minOf(SmallestHeight, roomHeight), roomHeight)
            return WindowPlace(place.x.coerceIn(0, roomWidth - width), place.y.coerceIn(0, roomHeight - height), width, height)
        }
        val saved = state.window ?: WindowPlace(roomWidth - WindowWidth - 32, roomHeight - WindowHeight - 32)
        /** While a finger moves or resizes it. */
        var moving by remember { mutableStateOf<WindowPlace?>(null) }
        val place = fit(moving ?: saved)
        val now by rememberUpdatedState(place)
        val density = LocalDensity.current.density
        @Composable
        fun Modifier.changes(change: WindowPlace.(Offset) -> WindowPlace): Modifier {
            var start by remember { mutableStateOf(now) }
            return followed(
                onStart = { start = now },
                onMove = { moving = start.change(it / density) },
                onEnd = {
                    moving?.let { actions.moveWindow(fit(it)) }
                    moving = null
                },
            )
        }
        val back by rememberUpdatedState(onReturn)
        WindowContent(
            state,
            actions,
            faded,
            bar = Modifier.changes { copy(x = x + it.x.roundToInt(), y = y + it.y.roundToInt()) },
            corner = Modifier.changes { copy(width = (width + it.x.roundToInt()).coerceAtMost(roomWidth - x), height = (height + it.y.roundToInt()).coerceAtMost(roomHeight - y)) },
            modifier = Modifier.offset { IntOffset(place.x.dp.roundToPx(), place.y.dp.roundToPx()) }.size(place.width.dp, place.height.dp)
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            if (event.type == PointerEventType.Enter || event.type == PointerEventType.Press) back()
                        }
                    }
                }
                .then(if (faded) Modifier else Modifier.shadow(24.dp, Shapes.large, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow)),
        )
    }
}
