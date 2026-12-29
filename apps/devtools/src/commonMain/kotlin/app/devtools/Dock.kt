package app.devtools

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.devtools.ui.Dev
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Something that sticks to the left or right edge of a [room] and can be dragged to another place. */
@Stable
internal class Dock(val room: IntSize, private val margin: Float, private val scope: CoroutineScope, private val still: Boolean) {
    var place by mutableStateOf(ButtonPlace())
    var onMove: (ButtonPlace) -> Unit = {}

    /** Where it is while it isn't at an edge. */
    var free by mutableStateOf<Offset?>(null)
        private set
    var dragged by mutableStateOf(false)
        private set
    var size by mutableStateOf(IntSize.Zero)
    private var start = Offset.Zero
    private var landing: Job? = null

    private fun height(of: IntSize) = (room.height - of.height - 2 * margin).coerceAtLeast(0f)

    fun at(place: ButtonPlace, size: IntSize) = Offset(
        x = if (place.side == Side.Left) margin else room.width - size.width - margin,
        y = margin + height(size) * place.height,
    )

    fun nearest(at: Offset) = ButtonPlace(
        side = if (at.x + size.width / 2 < room.width / 2) Side.Left else Side.Right,
        height = ((at.y - margin) / height(size).coerceAtLeast(1f)).coerceIn(0f, 1f),
    )

    fun start() {
        landing?.cancel()
        start = free ?: at(place, size)
        free = start
        dragged = true
    }

    /** [by] is from where it started. */
    fun move(by: Offset) {
        val now = start + by
        free = Offset(
            now.x.coerceIn(0f, (room.width - size.width).coerceAtLeast(0).toFloat()),
            now.y.coerceIn(0f, (room.height - size.height).coerceAtLeast(0).toFloat()),
        )
    }

    fun land() {
        val from = free ?: return
        val to = nearest(from)
        dragged = false
        onMove(to)
        landing = scope.launch {
            if (!still) {
                val motion = spring<Offset>(Spring.DampingRatioLowBouncy, Spring.StiffnessMediumLow)
                animate(Offset.VectorConverter, from, at(to, size), animationSpec = motion) { now, _ -> free = now }
            }
            free = null
        }
    }
}

@Composable
internal fun rememberDock(room: IntSize, place: ButtonPlace, margin: Dp = 0.dp, onMove: (ButtonPlace) -> Unit): Dock {
    val scope = rememberCoroutineScope()
    val still = Dev.reducedMotion
    val space = with(LocalDensity.current) { margin.toPx() }
    val dock = remember(room, still, space) { Dock(room, space, scope, still) }
    dock.place = place
    dock.onMove = onMove
    return dock
}

/** Puts it where its dock says. */
internal fun Modifier.docked(dock: Dock) = placedAt(dock.room) { own ->
    dock.size = own
    dock.free ?: dock.at(dock.place, own)
}

/** What moves it when dragged. */
@Composable
internal fun Modifier.drags(dock: Dock) = followed(dock::start, dock::move, dock::land)

/**
 * Tells how far a finger went since it started, for something that goes along with it. Adding up its steps
 * would lose some: Compose leaves out those that change nothing for what is moved.
 */
@Composable
internal fun Modifier.followed(onStart: () -> Unit, onMove: (Offset) -> Unit, onEnd: () -> Unit): Modifier {
    val start by rememberUpdatedState(onStart)
    val move by rememberUpdatedState(onMove)
    val end by rememberUpdatedState(onEnd)
    val at = remember { Finger() }
    return onPlaced { at.on = it }.pointerInput(at) {
        detectDragGestures(
            onDragStart = {
                at.start = at.inRoot(it)
                start()
            },
            onDragEnd = { end() },
            onDragCancel = { end() },
        ) { change, _ ->
            change.consume()
            move(at.inRoot(change.position) - at.start)
        }
    }
}

private class Finger {
    var on: LayoutCoordinates? = null
    var start = Offset.Zero
    fun inRoot(at: Offset) = on?.takeIf { it.isAttached }?.localToRoot(at) ?: at
}

/** Puts it in the room by its own size, without a moment at the wrong place. */
internal fun Modifier.placedAt(room: IntSize, at: Density.(IntSize) -> Offset) = layout { measurable, constraints ->
    val own = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0))
    layout(room.width, room.height) {
        val to = at(IntSize(own.width, own.height))
        own.place(to.x.roundToInt(), to.y.roundToInt())
    }
}
