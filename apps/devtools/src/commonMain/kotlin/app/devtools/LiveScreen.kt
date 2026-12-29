package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.ButtonKind
import app.devtools.ui.Dev
import app.devtools.ui.DevActions
import app.devtools.ui.DevButton
import app.devtools.ui.DevDivider
import app.devtools.ui.DevIcon
import app.devtools.ui.DevIconButton
import app.devtools.ui.DevSwitch
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.Tone
import app.devtools.ui.code
import app.devtools.ui.colors
import app.devtools.ui.focusRing
import kotlin.time.Clock
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** The time, kept up to date for texts such as "in 4 s". */
@Composable
private fun now(everyMs: Long): Long {
    var now by remember { mutableLongStateOf(Clock.System.now().toEpochMilliseconds()) }
    LaunchedEffect(everyMs) {
        while (true) {
            now = Clock.System.now().toEpochMilliseconds()
            delay(everyMs)
        }
    }
    return now
}

@Composable
internal fun lostText(reason: String): String = stringResource(
    when (reason) {
        "timeout" -> Res.string.lost_timeout
        "unreachable" -> Res.string.lost_unreachable
        "refused" -> Res.string.lost_refused
        "insecure" -> Res.string.lost_insecure
        "no_server" -> Res.string.lost_no_server
        else -> Res.string.lost_closed
    },
)

/** Such as "Timed out. Trying again in 4 s." */
@Composable
private fun retryText(live: LiveConnection): String {
    val seconds = ((live.retryAtMs - now(everyMs = 1_000) + 999) / 1000).coerceAtLeast(1)
    return stringResource(Res.string.lost_retry, lostText(live.reason), durationText(seconds * 1000))
}

@Composable
private fun connectedText(live: LiveConnection, now: Long): String {
    val minutes = ((now - live.sinceMs) / 60_000).toInt()
    return when {
        minutes < 1 -> stringResource(Res.string.connected_now)
        minutes < 60 -> stringResource(Res.string.connected_minutes, minutes)
        else -> stringResource(Res.string.connected_hours, minutes / 60)
    }
}

@Composable
private fun renewText(live: LiveConnection, now: Long): String {
    val minutes = ((live.renewsAtMs - now) / 60_000).toInt()
    return if (minutes < 1) stringResource(Res.string.renews_soon, live.address) else stringResource(Res.string.renews_in, live.address, minutes)
}

@Composable
private fun ConnectionCard(state: DevToolsState, actions: DevToolsActions) {
    val live = state.connection
    val title: String
    val text: String
    val tone: Tone
    when (live.state) {
        LiveState.Online -> {
            val now = now(everyMs = 10_000)
            title = connectedText(live, now)
            text = renewText(live, now)
            tone = Tone.Accent
        }
        LiveState.Connecting -> {
            title = stringResource(Res.string.live_connecting)
            text = live.address.ifEmpty { stringResource(Res.string.connecting_text) }
            tone = Tone.Warn
        }
        LiveState.Waiting -> {
            title = stringResource(Res.string.live_lost)
            text = retryText(live)
            tone = Tone.Danger
        }
        LiveState.Off -> {
            title = stringResource(if (state.signedIn) Res.string.live_paused else Res.string.signed_out)
            text = stringResource(if (state.signedIn) Res.string.live_off_text else Res.string.live_signed_out_text)
            tone = Tone.Neutral
        }
    }
    val (fill, ink) = tone.colors()
    Column(
        Modifier.fillMaxWidth().background(fill, Shapes.medium).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            StateDot(tone)
            DevText(title, style = Dev.title, color = ink)
        }
        DevText(text, style = Dev.small, color = Dev.colors.text2)
        if (live.state == LiveState.Waiting) {
            DevButton(stringResource(Res.string.retry_now), actions::retryLive, Modifier.padding(top = 4.dp), kind = ButtonKind.Secondary)
        }
    }
}

@Composable
private fun StateDot(tone: Tone) {
    val color = with(Dev.colors) {
        when (tone) {
            Tone.Neutral -> text3
            Tone.Accent -> accent
            Tone.Warn -> warn
            Tone.Danger -> danger
        }
    }
    Box(Modifier.size(8.dp).background(color, CircleShape))
}

/** How live updates are, which topics to watch, and what came in. */
@Composable
internal fun LiveView(state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    val messages = state.messages
    Column(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.weight(1f).then(if (beside) Modifier.bottomEdge() else Modifier),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = if (beside) 16.dp else 8.dp, bottom = 16.dp),
        ) {
            item { ConnectionCard(state, actions) }
            val topics = state.connection.topics
            if (topics.isNotEmpty()) {
                item { GroupHead(stringResource(Res.string.topics), Modifier.padding(top = 8.dp)) }
                items(topics, key = { it }) { topic ->
                    DevDivider()
                    val count = state.realtimeLogs.count { it.isMessage && it.topic == topic }
                    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                        Column(Modifier.weight(1f).padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            DevText(topic, style = Dev.smallTitle.code, maxLines = 2)
                            DevText(pluralStringResource(Res.plurals.messages_count, count, count), style = Dev.small, color = Dev.colors.text3)
                        }
                        DevSwitch(topic !in state.ignoredTopics, { actions.watchTopic(topic, it) }, stringResource(Res.string.watch_what, topic))
                    }
                }
            }
            item {
                GroupHead(stringResource(Res.string.messages), Modifier.padding(top = 8.dp)) {
                    val paused = state.pausedAt != null
                    TextAction(stringResource(if (paused) Res.string.go_on else Res.string.pause), { actions.pause(!paused) })
                }
                DevDivider()
            }
            if (messages.isEmpty()) {
                item { DevText(stringResource(Res.string.no_messages), Modifier.padding(vertical = 16.dp), style = Dev.small, color = Dev.colors.text3) }
            }
            items(messages, key = { it.id }) { message ->
                MessageRow(message, onClick = { actions.select(message.id) })
                DevDivider()
            }
        }
        if (!beside) {
            DevDivider()
            DevActions(Modifier.bottomEdge().padding(horizontal = 16.dp, vertical = 12.dp)) { DevButton(stringResource(Res.string.float_over), actions::watch) }
        }
    }
}

@Composable
private fun MessageRow(message: RealtimeLogItem, onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    Row(
        Modifier.fillMaxWidth()
            .background(if (hovered) Dev.colors.surfaceHover else Color.Transparent)
            .focusRing(Shapes.small)
            .clickable(interaction, null, role = Role.Button, onClick = onClick)
            .heightIn(min = 44.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (LocalDensity.current.fontScale < 1.6f) DevText(timeText(message.timestampMs), style = Dev.small.code, color = Dev.colors.text3, maxLines = 1)
        DevText(message.titleText(), Modifier.weight(1f), style = Dev.title, maxLines = 1)
        DevText(sizeText(message.payloadSize), style = Dev.small.code, color = Dev.colors.text3, maxLines = 1)
        DevIcon(Icons.ChevronRight, size = 14.dp, color = Dev.colors.text3)
    }
}

internal const val WatcherWidth = 264
internal const val WatcherHeight = 156

/** The watcher in the app: it sticks to an edge, and the app stays usable around it. */
@Composable
internal fun FloatingWatcher(state: DevToolsState, actions: DevToolsActions) {
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        val dock = rememberDock(IntSize(constraints.maxWidth, constraints.maxHeight), state.watcher, margin = 8.dp, onMove = actions::moveWatcher)
        Watcher(
            state,
            actions,
            bar = Modifier.drags(dock),
            modifier = Modifier.docked(dock).shadow(16.dp, Shapes.large, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow),
        )
    }
}

/** The last live messages, small enough to leave open. [bar] is what moves it. */
@Composable
internal fun Watcher(state: DevToolsState, actions: DevToolsActions, bar: Modifier, modifier: Modifier = Modifier) {
    val colors = Dev.colors
    val live = state.connection
    val paused = state.pausedAt != null
    val lost = live.state == LiveState.Waiting
    val fresh = freshMessage(state.messages.firstOrNull()?.id)
    val title = stringResource(Res.string.watcher)
    val edge = when {
        lost -> colors.danger
        fresh != null -> colors.accent
        else -> colors.borderStrong
    }
    val fingers = Dev.touch
    Column(
        modifier.width(WatcherWidth.dp).clip(Shapes.large).background(colors.surface)
            .border(if (fresh != null && !lost) 2.dp else 1.dp, edge, Shapes.large)
            .semantics { paneTitle = title },
    ) {
        Row(bar.fillMaxWidth().heightIn(min = 44.dp).padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            // Very large text needs the room.
            if (LocalDensity.current.fontScale < 1.6f) DevIcon(Icons.Grip, size = 14.dp, color = colors.text3)
            val (tone, text) = when {
                lost -> Tone.Danger to Res.string.reconnecting
                live.state == LiveState.Off -> Tone.Neutral to if (state.signedIn) Res.string.live_paused else Res.string.signed_out
                paused -> Tone.Warn to Res.string.paused
                live.state == LiveState.Connecting -> Tone.Warn to Res.string.live_connecting
                else -> Tone.Accent to Res.string.watching
            }
            Box(Modifier.padding(horizontal = 6.dp)) { StateDot(tone) }
            DevText(stringResource(text), Modifier.weight(1f).semantics { heading() }, style = Dev.smallTitle, maxLines = 1)
            val button = if (fingers) Modifier.width(40.dp) else Modifier
            DevIconButton(
                if (paused) Icons.Play else Icons.Pause,
                stringResource(if (paused) Res.string.go_on else Res.string.pause),
                { actions.pause(!paused) },
                button,
            )
            DevIconButton(Icons.Expand, stringResource(Res.string.open_live), actions::expandWatcher, button)
            DevIconButton(Icons.Close, stringResource(Res.string.stop_watching), actions::stopWatching, button)
        }
        DevDivider()
        // As high as three messages, so that nothing jumps when they arrive.
        Column(Modifier.fillMaxWidth().heightIn(min = if (fingers) 134.dp else (WatcherHeight - 45).dp)) {
            when {
                lost -> Lost(live, actions)
                state.messages.isEmpty() -> DevText(stringResource(Res.string.no_messages), Modifier.padding(12.dp), style = Dev.small, color = colors.text2)
                else -> state.messages.take(3).forEachIndexed { index, message ->
                    if (index > 0) DevDivider()
                    WatchedRow(message, fresh = message.id == fresh) { actions.openMessage(message.id) }
                }
            }
        }
    }
}

@Composable
private fun Lost(live: LiveConnection, actions: DevToolsActions) = Column(
    Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.padding(12.dp),
    verticalArrangement = Arrangement.spacedBy(8.dp),
) {
    DevText(stringResource(Res.string.live_lost), style = Dev.title, color = Dev.colors.danger)
    DevText(retryText(live), style = Dev.small, color = Dev.colors.text2)
    DevButton(stringResource(Res.string.retry_now), actions::retryLive, kind = ButtonKind.Secondary)
}

@Composable
private fun WatchedRow(message: RealtimeLogItem, fresh: Boolean, onClick: () -> Unit) {
    val colors = Dev.colors
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val fill = if (fresh) colors.accentSoft else if (hovered) colors.surfaceHover else Color.Transparent
    Row(
        Modifier.fillMaxWidth().background(fill)
            .clickable(interaction, null, role = Role.Button, onClick = onClick)
            .semantics { if (fresh) liveRegion = LiveRegionMode.Polite }
            .heightIn(min = if (Dev.touch) 44.dp else 35.dp)
            .padding(horizontal = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (LocalDensity.current.fontScale < 1.6f) DevText(timeText(message.timestampMs), style = Dev.small.code, color = colors.text3, maxLines = 1)
        DevText(message.titleText(), Modifier.weight(1f), style = if (fresh) Dev.smallTitle else Dev.small, color = colors.text, maxLines = 1)
        DevText(sizeText(message.payloadSize), Modifier.widthIn(max = 64.dp), style = Dev.small.code, color = colors.text3, maxLines = 1)
    }
}

/** The [newest] message for a moment after it arrives. Not the one that was there already. */
@Composable
private fun freshMessage(newest: Long?): Long? {
    var known by remember { mutableStateOf(newest ?: 0) }
    var fresh by remember { mutableStateOf<Long?>(null) }
    LaunchedEffect(newest) {
        if (newest != null && newest > known) {
            fresh = newest
            known = newest
            delay(2_500)
        }
        fresh = null
    }
    return fresh
}
