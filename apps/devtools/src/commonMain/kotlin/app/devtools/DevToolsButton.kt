package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.Dev
import app.devtools.ui.DevIcon
import app.devtools.ui.DevSpinner
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.code
import app.devtools.ui.focusRing
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

private val Height = 44.dp
private val Round = 56.dp

private fun tabShape(side: Side) =
    if (side == Side.Right) RoundedCornerShape(topStart = 22.dp, bottomStart = 22.dp) else RoundedCornerShape(topEnd = 22.dp, bottomEnd = 22.dp)

/** What the button tells. What needs attention first comes first. */
private sealed interface Sign {
    class Mocks(val count: Int) : Sign
    class Errors(val count: Int) : Sign
    data object Offline : Sign
    data object Busy : Sign
    data object Live : Sign
    data object SignedOut : Sign
}

@Composable
private fun signOf(state: DevToolsState): Sign {
    val waiting = state.httpLogs.any { it.inFlight }
    // Most requests are over before anyone could see it. Changing for each would only flicker.
    var busy by remember { mutableStateOf(false) }
    LaunchedEffect(waiting) {
        if (waiting) delay(300)
        busy = waiting
    }
    return when {
        state.answeringMocks > 0 -> Sign.Mocks(state.answeringMocks)
        state.newErrors > 0 -> Sign.Errors(state.newErrors)
        !state.signedIn -> Sign.SignedOut
        !state.online -> Sign.Offline
        busy -> Sign.Busy
        else -> Sign.Live
    }
}

@Composable
private fun signText(sign: Sign): String = when (sign) {
    is Sign.Mocks -> pluralStringResource(Res.plurals.sign_mocks, sign.count, sign.count)
    is Sign.Errors -> pluralStringResource(Res.plurals.sign_errors, sign.count, sign.count)
    Sign.Offline -> stringResource(Res.string.offline)
    Sign.Busy -> stringResource(Res.string.sign_busy)
    Sign.Live -> stringResource(Res.string.live)
    Sign.SignedOut -> stringResource(Res.string.signed_out)
}

/** Sticks to an edge of the screen. It can be dragged to another place, and held for more. */
@Composable
internal fun DevToolsButton(state: DevToolsState, actions: DevToolsActions) {
    var menu by remember { mutableStateOf(false) }
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        val room = IntSize(constraints.maxWidth, constraints.maxHeight)
        val dock = rememberDock(room, state.button, onMove = actions::moveButton)
        val place = dock.place
        val at = dock.free
        if (dock.dragged && at != null) Targets(dock.nearest(at), room)

        val sign = signOf(state)
        val label = stringResource(Res.string.devtools_open)
        val says = signText(sign)
        val more = stringResource(Res.string.more)
        val otherSide = stringResource(if (place.side == Side.Right) Res.string.move_left else Res.string.move_right)
        val shape = if (at != null) CircleShape else tabShape(place.side)
        val line = when (sign) {
            is Sign.Mocks -> Dev.colors.warn
            is Sign.Errors -> Dev.colors.danger
            else -> Dev.colors.borderStrong
        }
        Row(
            Modifier
                .docked(dock)
                .drags(dock)
                .onSecondaryPress { menu = true }
                .shadow(8.dp, shape, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow)
                .focusRing(shape)
                .clip(shape)
                .background(Dev.colors.surface)
                .border(1.dp, line, shape)
                .combinedClickable(role = Role.Button, onLongClickLabel = more, onLongClick = { menu = true }, onClick = actions::open)
                .semantics {
                    contentDescription = label
                    stateDescription = says
                    customActions = listOf(
                        CustomAccessibilityAction(otherSide) {
                            actions.moveButton(place.copy(side = place.side.other))
                            true
                        },
                    )
                }
                .then(
                    if (at != null) {
                        Modifier.size(Round)
                    } else {
                        Modifier.height(Height).padding(
                            start = if (place.side == Side.Right) 14.dp else 12.dp,
                            end = if (place.side == Side.Right) 12.dp else 14.dp,
                        )
                    },
                ),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            DevIcon(Icons.Terminal, size = if (at != null) 20.dp else 18.dp, color = Dev.colors.text)
            if (at == null) SignMark(sign)
        }

        val news = state.news
        if (news != null && at == null && !menu) News(news, place, room, dock.size, actions)
        if (menu) MoreMenu(state, actions, room, dock.at(place, dock.size), dock.size) { menu = false }
    }
}

private fun Modifier.onSecondaryPress(then: () -> Unit) = pointerInput(Unit) {
    awaitEachGesture {
        val event = awaitPointerEvent()
        if (event.type == PointerEventType.Press && event.buttons.isSecondaryPressed) {
            event.changes.forEach { it.consume() }
            then()
        }
    }
}

@Composable
private fun SignMark(sign: Sign) {
    when (sign) {
        is Sign.Mocks -> Row(
            Modifier.background(Dev.colors.warnSoft, Shapes.pill).padding(horizontal = 8.dp, vertical = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            DevIcon(Icons.Flask, size = 12.dp, color = Dev.colors.warn)
            DevText("${sign.count}", style = Dev.smallTitle, color = Dev.colors.warn)
        }
        is Sign.Errors -> Box(
            Modifier.widthIn(min = 20.dp).background(Dev.colors.danger, Shapes.pill).padding(horizontal = 4.dp, vertical = 2.dp),
            contentAlignment = Alignment.Center,
        ) { DevText("${sign.count}", style = Dev.smallTitle, color = Dev.colors.surface) }
        Sign.Offline -> DevIcon(Icons.Offline, size = 14.dp, color = Dev.colors.warn)
        Sign.Busy -> DevSpinner(size = 14.dp, color = Dev.colors.accent)
        Sign.Live -> Box(Modifier.size(8.dp).background(Dev.colors.accent, CircleShape))
        Sign.SignedOut -> Unit
    }
}

/** Where it will land. */
@Composable
private fun Targets(to: ButtonPlace, room: IntSize) {
    val colors = Dev.colors
    val left = to.side == Side.Left
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.align(Alignment.CenterStart).fillMaxHeight().width(4.dp).background(if (left) colors.accent else colors.borderStrong))
        Box(Modifier.align(Alignment.CenterEnd).fillMaxHeight().width(4.dp).background(if (left) colors.borderStrong else colors.accent))
        Box(
            Modifier
                .placedAt(room) { Offset(if (left) 0f else (room.width - it.width).toFloat(), (room.height - it.height) * to.height) }
                .size(60.dp, Height)
                .background(colors.accentSoft, tabShape(to.side))
                .drawBehind {
                    val dashes = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 4.dp.toPx()))
                    drawOutline(tabShape(to.side).createOutline(size, layoutDirection, this), colors.accent, style = Stroke(1.dp.toPx(), pathEffect = dashes))
                },
        )
        Hint(
            stringResource(if (left) Res.string.release_left else Res.string.release_right),
            Modifier.align(Alignment.BottomCenter).padding(bottom = 80.dp, start = 16.dp, end = 16.dp),
        )
    }
}

/** An error from a moment ago. */
@Composable
private fun News(error: HttpLogItem, place: ButtonPlace, room: IntSize, button: IntSize, actions: DevToolsActions) {
    LaunchedEffect(error.id) {
        delay(5_000)
        actions.dismissNews()
    }
    Box(
        Modifier
            .placedAt(room) {
                val gap = 8.dp.toPx()
                Offset(
                    x = if (place.side == Side.Left) button.width + gap else room.width - button.width - gap - it.width,
                    y = (room.height - button.height) * place.height + (button.height - it.height) / 2f,
                )
            }
            .padding(vertical = 4.dp)
            .widthIn(max = 240.dp)
            .shadow(8.dp, Shapes.small, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow)
            .clip(Shapes.small)
            .background(Dev.colors.elevated)
            .border(1.dp, Dev.colors.borderStrong, Shapes.small)
            .clickable(role = Role.Button) {
                actions.open()
                actions.select(error.id)
            }
            .semantics { liveRegion = LiveRegionMode.Polite }
            .heightIn(min = 36.dp)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        DevText("${error.method} ${error.path} ${error.statusText()}", style = Dev.small.code, color = Dev.colors.danger, maxLines = 2)
    }
}

@Composable
private fun MoreMenu(state: DevToolsState, actions: DevToolsActions, room: IntSize, button: Offset, buttonSize: IntSize, onClose: () -> Unit) {
    val copy = rememberCopy()
    BackPressed(onClose)
    val scrim = Dev.colors.scrim
    Box(
        Modifier.fillMaxSize()
            // Under the system's bars too, which this place leaves free.
            .drawBehind { drawRect(scrim, Offset(-size.width, -size.height), size * 3f) }
            .pointerInput(Unit) { detectTapGestures { onClose() } },
    )
    val title = stringResource(Res.string.devtools_title)
    Column(
        Modifier
            .placedAt(room) {
                val edge = 8.dp.toPx()
                val above = button.y - it.height - edge
                Offset(
                    x = if (state.button.side == Side.Left) edge else room.width - it.width - edge,
                    y = if (above >= edge) above else (button.y + buttonSize.height + edge).coerceAtMost(room.height - it.height - edge),
                )
            }
            .width(256.dp)
            .shadow(16.dp, Shapes.large, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow)
            .background(Dev.colors.elevated, Shapes.large)
            .border(1.dp, Dev.colors.border, Shapes.large)
            .semantics { paneTitle = title }
            .padding(8.dp),
    ) {
        listOf(
            MenuItem(stringResource(Res.string.open_activity), Icons.Activity) {
                actions.selectTab(DevToolsTab.Activity)
                actions.open()
            },
            MenuItem(stringResource(Res.string.copy_log), Icons.Copy) { copy(state.sessionLog()) },
            MenuItem(stringResource(Res.string.clear_activity), Icons.Erase, onClick = actions::clearActivity),
            MenuItem(stringResource(Res.string.hide_until_launch), Icons.Hide, onClick = actions::hide),
        ).forEach { MenuRow(it, onClose) }
    }
}
