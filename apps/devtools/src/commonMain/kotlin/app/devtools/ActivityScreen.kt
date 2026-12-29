package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.ButtonKind
import app.devtools.ui.Dev
import app.devtools.ui.DevButton
import app.devtools.ui.DevDivider
import app.devtools.ui.DevIcon
import app.devtools.ui.DevIconButton
import app.devtools.ui.DevSearch
import app.devtools.ui.DevSpinner
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.Tone
import app.devtools.ui.code
import app.devtools.ui.colors
import app.devtools.ui.focusRing
import kotlin.math.abs
import org.jetbrains.compose.resources.stringResource

/** Requests and live updates in one timeline, newest first. */
@Composable
internal fun ActivityList(state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    if (!beside && state.filter == ActivityFilter.Live) {
        Column(Modifier.fillMaxSize()) {
            SearchOrFilters(state, actions)
            LiveView(state, actions, beside = false)
        }
        return
    }
    if (state.timeline.isEmpty()) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val small = maxHeight < 260.dp
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).bottomEdge()) {
                Nothing(Icons.Activity, stringResource(Res.string.empty_title), stringResource(Res.string.empty_text), small = small) {
                    if (!beside) DevButton(stringResource(Res.string.back_to_app), actions::close)
                }
            }
        }
        return
    }
    Column(Modifier.fillMaxSize()) {
        if (beside) {
            DevSearch(stringResource(Res.string.search_hint), state.search.orEmpty(), { actions.setSearch(it.ifEmpty { null }) }, Modifier.padding(12.dp))
            DevDivider()
        } else {
            SearchOrFilters(state, actions)
        }
        val entries = if (beside) state.found else state.shownTimeline
        if (entries.isEmpty()) {
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                Nothing(Icons.Search, stringResource(Res.string.nothing_matches), null) {
                    DevButton(
                        stringResource(Res.string.show_all),
                        { actions.setSearch(null); actions.setFilter(ActivityFilter.All) },
                        kind = ButtonKind.Secondary,
                    )
                }
            }
            return
        }
        LazyColumn(Modifier.fillMaxSize().bottomEdge()) {
            itemsIndexed(entries, key = { _, entry -> entry.id }) { index, entry ->
                val change = state.changes[entry.id]
                fun joins(other: ActivityEntry?) = change != null && other != null && state.changes[other.id] == change
                EntryRow(
                    entry = entry,
                    chosen = beside && entry.id == state.selectedId,
                    beside = beside,
                    onClick = { actions.select(entry.id) },
                    rail = {
                        Rail(
                            entry,
                            joinsNewer = joins(entries.getOrNull(index - 1)),
                            joinsOlder = joins(entries.getOrNull(index + 1)),
                        )
                    },
                )
                if (beside) DevDivider()
            }
        }
    }
}

@Composable
private fun SearchOrFilters(state: DevToolsState, actions: DevToolsActions) {
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        val search = state.search
        if (search != null) {
            DevSearch(stringResource(Res.string.search_hint), search, actions::setSearch, Modifier.weight(1f))
            DevIconButton(Icons.Close, stringResource(Res.string.stop_searching), { actions.setSearch(null) })
        } else {
            Filters(state, actions, Modifier.weight(1f))
            DevIconButton(Icons.Search, stringResource(Res.string.search), { actions.setSearch("") })
        }
    }
}

@Composable
private fun Filters(state: DevToolsState, actions: DevToolsActions, modifier: Modifier) {
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        ActivityFilter.entries.forEach { filter ->
            val text = when (filter) {
                ActivityFilter.All -> Res.string.filter_all
                ActivityFilter.Requests -> Res.string.filter_requests
                ActivityFilter.Live -> Res.string.filter_live
                ActivityFilter.Errors -> Res.string.filter_errors
            }
            FilterChip(
                stringResource(text),
                on = state.filter == filter,
                onClick = { actions.setFilter(filter) },
                count = if (filter == ActivityFilter.Errors) state.errorCount else 0,
            )
        }
    }
}

@Composable
private fun EntryRow(entry: ActivityEntry, chosen: Boolean, beside: Boolean, onClick: () -> Unit, rail: @Composable () -> Unit) {
    val colors = Dev.colors
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val fill = when {
        entry.failed && (chosen || !beside) -> colors.dangerSoft
        chosen -> colors.accentSoft
        hovered -> colors.surfaceHover
        else -> Color.Transparent
    }
    Row(
        Modifier
            .fillMaxWidth()
            .background(fill)
            .drawBehind { if (chosen) drawRect(if (entry.failed) colors.danger else colors.accent, size = Size(2.dp.toPx(), size.height)) }
            .focusRing(Shapes.small)
            .clickable(interaction, null, role = Role.Button, onClick = onClick)
            .semantics { if (chosen) selected = true }
            .heightIn(min = if (beside) 52.dp else 56.dp)
            .height(IntrinsicSize.Min)
            .padding(horizontal = if (beside) 12.dp else 16.dp),
        horizontalArrangement = Arrangement.spacedBy(if (beside) 12.dp else 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Very large text needs the room. The detail has the time too.
        if (LocalDensity.current.fontScale < 1.6f) DevText(timeText(entry.timestampMs), style = Dev.small.code, color = colors.text3, maxLines = 1)
        // Beside the detail, which has the rest of the change, a plain list is calmer.
        if (!beside) rail()
        Column(Modifier.weight(1f).padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(if (beside) 2.dp else 4.dp)) {
            when (entry) {
                is HttpLogItem -> {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        DevText(entry.path.ifEmpty { entry.url }, Modifier.weight(1f, fill = false), style = Dev.smallTitle.code, maxLines = 1)
                        if (entry.mocked) MockBadge()
                    }
                    val problem = entry.problemText()
                    val end = problem ?: sizeText(entry.requestSize + entry.responseSize)
                    val text = if (beside && !entry.inFlight) {
                        "${entry.method}  ${durationText(entry.durationMs)}"
                    } else if (entry.inFlight) "${entry.method}  ${stringResource(Res.string.sign_busy)}" else "${entry.method}  ${durationText(entry.durationMs)}  $end"
                    DevText(text, style = Dev.small, color = if (problem != null) colors.danger else colors.text2, maxLines = 2)
                }
                is RealtimeLogItem -> {
                    DevText(entry.titleText(), style = if (beside) Dev.smallTitle else Dev.title, maxLines = 1)
                    DevText(entry.detailText(), style = Dev.small, color = if (entry.failed) colors.danger else colors.text2, maxLines = 2)
                }
            }
        }
        when (entry) {
            is HttpLogItem -> if (entry.inFlight) {
                DevSpinner(size = 14.dp, color = colors.accent)
            } else {
                DevText(entry.statusText(), style = Dev.smallTitle.code, color = if (entry.failed) colors.danger else colors.text2, maxLines = 1)
            }
            is RealtimeLogItem -> if (!beside) DevIcon(Icons.ChevronRight, size = 14.dp, color = colors.text3)
        }
    }
}

@Composable
private fun MockBadge() {
    Row(
        Modifier.background(Dev.colors.warnSoft, Shapes.pill).padding(horizontal = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DevIcon(Icons.Flask, size = 12.dp, color = Dev.colors.warn)
        DevText(stringResource(Res.string.mock), style = Dev.smallTitle, color = Dev.colors.warn, maxLines = 1)
    }
}

/** A square for a request and a ring for a live update. A strong line joins what belongs to one change. */
@Composable
private fun Rail(entry: ActivityEntry, joinsNewer: Boolean, joinsOlder: Boolean) {
    val colors = Dev.colors
    val mark = when {
        entry.failed -> colors.danger
        joinsNewer || joinsOlder -> colors.accent
        else -> colors.text3
    }
    Box(
        Modifier.width(16.dp).fillMaxHeight().drawBehind {
            val middle = center
            fun line(joins: Boolean, from: Float, to: Float) {
                val thick = if (joins) 2.dp.toPx() else 1.dp.toPx()
                drawLine(if (joins) colors.accent else colors.border, Offset(middle.x, from), Offset(middle.x, to), thick)
            }
            line(joinsNewer, 0f, middle.y)
            line(joinsOlder, middle.y, size.height)
            val half = 4.dp.toPx()
            if (entry is HttpLogItem) {
                drawRoundRect(mark, Offset(middle.x - half, middle.y - half), Size(2 * half, 2 * half), CornerRadius(2.dp.toPx()))
            } else {
                drawCircle(colors.surface, half + 1.dp.toPx(), middle)
                drawCircle(mark, half - 1.dp.toPx(), middle, style = Stroke(2.dp.toPx()))
            }
        },
    )
}

@Composable
internal fun EntryDetail(entry: ActivityEntry, state: DevToolsState, actions: DevToolsActions, beside: Boolean) = when (entry) {
    is HttpLogItem -> RequestDetail(entry, state, actions, beside)
    is RealtimeLogItem -> LiveDetail(entry, state, actions, beside)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RequestDetail(entry: HttpLogItem, state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    val copy = rememberCopy()
    var copies by remember(entry.id) { mutableStateOf(0) }
    val mock = state.mocks.find { it.id == entry.mockId && it.on }
    Detail(
        title = entry.path.ifEmpty { entry.url },
        subtitle = stringResource(Res.string.sent_at, entry.method, timeText(entry.timestampMs)),
        beside = beside,
        onBack = { actions.select(null) },
        actionsOnTop = true,
        end = { if (!beside) DevIconButton(Icons.Close, stringResource(Res.string.devtools_close), actions::close) },
        actions = {
            DevButton(
                stringResource(if (justCopied(copies)) Res.string.copied else Res.string.copy_all),
                { copy(entry.asText()); copies++ },
                kind = ButtonKind.Secondary,
            )
            when {
                mock != null -> DevButton(stringResource(Res.string.turn_off_mock), { actions.setMock(mock.id, false) })
                entry.canMock -> DevButton(stringResource(if (beside) Res.string.mock_this else Res.string.mock_this_request), { actions.mockRequest(entry) })
            }
        },
    ) {
        if (entry.mocked) {
            Row(
                Modifier.fillMaxWidth().background(Dev.colors.warnSoft, Shapes.medium).padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                DevIcon(Icons.Flask, size = 20.dp, color = Dev.colors.warn)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    DevText(stringResource(Res.string.answered_by_mock), style = Dev.title)
                    DevText(stringResource(Res.string.nothing_reached_server), style = Dev.small, color = Dev.colors.text2)
                }
                if (state.mocks.any { it.id == entry.mockId }) TextAction(stringResource(Res.string.edit_mock), { actions.editMock(entry.mockId) })
            }
        }
        val (fill, ink) = (if (entry.failed) Tone.Danger else if (entry.inFlight) Tone.Neutral else Tone.Accent).colors()
        Column(Modifier.fillMaxWidth().background(fill, Shapes.medium).padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (entry.inFlight) DevSpinner(color = ink) else DevText(entry.statusText(), style = Dev.large.code, color = ink)
                val text = entry.problemText() ?: stringResource(if (entry.inFlight) Res.string.sign_busy else Res.string.went_well)
                DevText(text, Modifier.weight(1f), style = Dev.title, color = ink)
            }
            entry.outcomeText()?.let { DevText(it, style = Dev.small, color = Dev.colors.text2) }
            if (!entry.inFlight) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    listOf(
                        durationText(entry.durationMs),
                        stringResource(Res.string.size_sent, sizeText(entry.requestSize)),
                        if (entry.mocked) stringResource(Res.string.mocked_reply) else stringResource(Res.string.size_received, sizeText(entry.responseSize)),
                    ).forEach { DevText(it, style = Dev.small, color = Dev.colors.text2) }
                }
            }
        }
        CodeBlock(stringResource(Res.string.request_body), entry.requestBody)
        CodeBlock(stringResource(Res.string.response_body), entry.responseBody)
        SameChange(entry, state, actions)
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Fact(stringResource(Res.string.address), entry.url)
            if (entry.commandId.isNotEmpty()) Fact(stringResource(Res.string.command_id), entry.commandId)
        }
        val hidden = stringResource(Res.string.hidden)
        fun List<HeaderItem>.shown() = joinToString("\n") {
            // The SDK keeps only the start of a token.
            "${it.name}: ${it.value}" + if (it.value.endsWith("…")) " $hidden" else ""
        }
        if (entry.requestHeaders.isNotEmpty()) CodeBlock(stringResource(Res.string.request_headers), entry.requestHeaders.shown())
        if (entry.responseHeaders.isNotEmpty()) CodeBlock(stringResource(Res.string.response_headers), entry.responseHeaders.shown())
    }
}

@Composable
private fun LiveDetail(entry: RealtimeLogItem, state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    val copy = rememberCopy()
    var copies by remember(entry.id) { mutableStateOf(0) }
    val time = timeText(entry.timestampMs)
    Detail(
        title = entry.titleText(),
        subtitle = if (entry.isMessage) stringResource(Res.string.received_at, time, sizeText(entry.payloadSize)) else stringResource(Res.string.live_at, time),
        beside = beside,
        onBack = { actions.select(null) },
        isCode = false,
        actionsOnTop = true,
        end = { if (!beside) DevIconButton(Icons.Close, stringResource(Res.string.devtools_close), actions::close) },
        actions = if (entry.isMessage) {
            {
                // Beside the list there is little room, and the payload has a copy button of its own.
                if (!beside) {
                    DevButton(
                        stringResource(if (justCopied(copies)) Res.string.copied else Res.string.copy_payload),
                        { copy(entry.payload); copies++ },
                        kind = ButtonKind.Secondary,
                    )
                }
                DevButton(stringResource(Res.string.keep_watching), actions::watch)
            }
        } else {
            null
        },
    ) {
        if (entry.topic.isNotEmpty()) CodeBlock(stringResource(Res.string.topic), entry.topic.replace(", ", "\n"))
        if (entry.isMessage) CodeBlock(stringResource(Res.string.payload), entry.payload) else CodeBlock(stringResource(Res.string.details), entry.summary)
        LedTo(entry, state, actions)
    }
}

/** What a message made the app do. */
@Composable
private fun LedTo(entry: RealtimeLogItem, state: DevToolsState, actions: DevToolsActions) {
    val syncs = state.sameChange(entry).filterIsInstance<HttpLogItem>().filter { it.id > entry.id }.asReversed()
    if (syncs.isEmpty()) return
    Column {
        GroupHead(stringResource(Res.string.led_to))
        syncs.take(MAX_LINKED).forEach { sync ->
            val result = sync.problemText() ?: stringResource(Res.string.status_after, sync.statusText(), durationText(sync.durationMs))
            LinkRow(Icons.Fetch, sync.path, result, isCode = true) { actions.select(sync.id) }
        }
        syncs.flatMap { it.changed }.distinct().take(MAX_LINKED).forEach { record ->
            val text = if (record.deleted) stringResource(Res.string.record_deleted, record.id) else stringResource(Res.string.record_updated, record.id, record.version.toString())
            LinkRow(Icons.Database, RECORDS, text, isCode = true) { actions.openTable(RECORDS) }
        }
    }
}

@Composable
private fun SameChange(entry: ActivityEntry, state: DevToolsState, actions: DevToolsActions) {
    val others = state.sameChange(entry)
    if (others.isEmpty()) return
    Column {
        GroupHead(stringResource(Res.string.same_change))
        others.take(MAX_LINKED).forEach { other ->
            val between = other.timestampMs - entry.timestampMs
            val what = stringResource(if (other is HttpLogItem) Res.string.request else Res.string.live_message)
            LinkRow(
                icon = if (other is HttpLogItem) Icons.Fetch else Icons.Live,
                title = if (other is RealtimeLogItem) other.titleText() else (other as HttpLogItem).path,
                text = stringResource(if (between >= 0) Res.string.later else Res.string.earlier, what, durationText(abs(between))),
                isCode = other is HttpLogItem,
            ) { actions.select(other.id) }
        }
    }
}

@Composable
private fun LinkRow(icon: ImageVector, title: String, text: String, isCode: Boolean, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().focusRing(Shapes.small).clip(Shapes.small).clickable(role = Role.Button, onClick = onClick)
        .heightIn(min = 44.dp).padding(vertical = 4.dp),
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    DevIcon(icon, size = 16.dp, color = Dev.colors.accent)
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        DevText(title, style = if (isCode) Dev.smallTitle.code else Dev.smallTitle, maxLines = 1)
        DevText(text, style = Dev.small, color = Dev.colors.text2)
    }
    DevIcon(Icons.ChevronRight, size = 14.dp, color = Dev.colors.text3)
}

private const val MAX_LINKED = 8
private const val RECORDS = "records"
