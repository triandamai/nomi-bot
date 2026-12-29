package app.devtools

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.dp
import androidx.navigationevent.NavigationEventInfo
import androidx.navigationevent.compose.NavigationBackHandler
import androidx.navigationevent.compose.rememberNavigationEventState
import app.devtools.resources.*
import app.devtools.ui.Dev
import app.devtools.ui.Motion
import app.devtools.ui.Shapes
import kotlin.math.abs
import kotlin.math.roundToInt
import org.jetbrains.compose.resources.stringResource

/** The back button or gesture of the system, or Escape. */
@Composable
internal fun BackPressed(onBack: () -> Unit) {
    val back by rememberUpdatedState(onBack)
    NavigationBackHandler(rememberNavigationEventState(NavigationEventInfo.None), isBackEnabled = true, onBackCompleted = { back() })
}

@Composable
internal fun BackThrough(state: DevToolsState, actions: DevToolsActions) = BackPressed {
    when {
        state.tab == DevToolsTab.Activity && state.selectedId != null -> actions.select(null)
        state.tab == DevToolsTab.Activity && state.search != null -> actions.setSearch(null)
        state.tab == DevToolsTab.Mocks && state.draft != null -> actions.changeMock(null)
        state.tab == DevToolsTab.Storage && state.storagePage != null -> actions.openStorage(null)
        else -> actions.close()
    }
}

/** Half the screen, with the app still in use above it, or almost all of it. The finger decides. */
@Composable
internal fun Sheet(state: DevToolsState, actions: DevToolsActions) {
    var height by remember { mutableFloatStateOf(0f) }
    if (!state.open && height < 1f) return
    if (state.open) BackThrough(state, actions)
    val top = with(LocalDensity.current) { WindowInsets.safeDrawing.getTop(this).toDp() }
    Box(Modifier.fillMaxSize()) {
        BoxWithConstraints(Modifier.fillMaxSize().imePadding().padding(top = top + 16.dp), contentAlignment = Alignment.BottomCenter) {
            val density = LocalDensity.current
            val full = constraints.maxHeight.toFloat()
            val half = (full * 0.58f).coerceAtLeast(with(density) { 320.dp.toPx() }).coerceAtMost(full)
            val target = when {
                !state.open -> 0f
                state.full -> full
                else -> half
            }
            var released by remember { mutableIntStateOf(0) }
            val still = Dev.reducedMotion
            LaunchedEffect(target, released) {
                if (still) height = target else animate(height, target, animationSpec = tween(Motion.SHEET, easing = Motion.easeDrawer)) { now, _ -> height = now }
            }

            val covered = if (full > half) ((height - half) / (full - half)).coerceIn(0f, 1f) else if (state.full) 1f else 0f
            val scrim = Dev.colors.scrim
            if (covered > 0f) {
                Box(
                    Modifier.fillMaxSize().alpha(covered)
                        // Also above the sheet and behind the keyboard.
                        .drawBehind { drawRect(scrim, Offset(0f, -size.height), size.copy(height = size.height * 3)) }
                        .pointerInput(Unit) { detectTapGestures { actions.close() } },
                )
            }

            val dragging = Modifier.draggable(
                state = rememberDraggableState { by -> height = (height - by).coerceIn(0f, full) },
                orientation = Orientation.Vertical,
                onDragStopped = { speed ->
                    val going = height - speed * 0.15f
                    when (listOf(0f, half, full).minBy { abs(it - going) }) {
                        0f -> actions.close()
                        full -> actions.setFull(true)
                        else -> actions.setFull(false)
                    }
                    released++
                },
            )
            val title = stringResource(Res.string.devtools_title)
            // Below half it slides away instead of getting even smaller.
            val own = with(density) { height.coerceAtLeast(half).toDp() }
            Column(
                Modifier
                    .offset { IntOffset(0, (half - height).coerceAtLeast(0f).roundToInt()) }
                    .widthIn(max = 640.dp)
                    .fillMaxWidth()
                    .height(own)
                    .shadow(24.dp, Shapes.sheet, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow)
                    .clip(Shapes.sheet)
                    .background(Dev.colors.surface)
                    .border(1.dp, Dev.colors.border, Shapes.sheet)
                    .pointerInput(Unit) { detectTapGestures {} }
                    .semantics { paneTitle = title },
            ) {
                Box(Modifier.fillMaxWidth().height(16.dp).then(dragging), contentAlignment = Alignment.Center) {
                    Box(Modifier.size(36.dp, 4.dp).background(Dev.colors.borderStrong, Shapes.pill))
                }
                NarrowDevTools(state, actions, dragging, inSheet = true)
            }
        }
    }
}
