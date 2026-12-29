package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.ButtonKind
import app.devtools.ui.Dev
import app.devtools.ui.DevButton
import app.devtools.ui.DevChoice
import app.devtools.ui.DevDialog
import app.devtools.ui.DevDivider
import app.devtools.ui.DevIcon
import app.devtools.ui.DevIconButton
import app.devtools.ui.DevNotice
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.Tone
import app.devtools.ui.colors
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** One thing at a time: a list, or what was chosen in it. */
@Composable
internal fun NarrowDevTools(state: DevToolsState, actions: DevToolsActions, dragging: Modifier, inSheet: Boolean) {
    val selected = state.selected
    val draft = state.draft
    val page = state.storagePage
    when {
        state.tab == DevToolsTab.Activity && selected != null -> EntryDetail(selected, state, actions, beside = false)
        state.tab == DevToolsTab.Mocks && draft != null -> MockEditor(draft, state, actions, beside = false)
        state.tab == DevToolsTab.Storage && page != null -> StorageDetail(page, state, actions, beside = false)
        else -> Column(Modifier.fillMaxSize()) {
            Row(
                dragging.fillMaxWidth().heightIn(min = 44.dp).padding(start = 16.dp, end = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (!inSheet) DevIcon(Icons.Grip, Modifier.padding(end = 8.dp), size = 14.dp, color = Dev.colors.text3)
                Title(state) { actions.selectTab(DevToolsTab.Activity); actions.setFilter(ActivityFilter.Live) }
                Spacer(Modifier.weight(1f))
                if (inSheet) {
                    DevIconButton(
                        if (state.full) Icons.Collapse else Icons.Expand,
                        stringResource(if (state.full) Res.string.show_half else Res.string.fill_screen),
                        { actions.setFull(!state.full) },
                    )
                } else {
                    PanelButtons(state, actions)
                }
                DevIconButton(Icons.Close, stringResource(Res.string.devtools_close), actions::close)
            }
            Box(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) { Tabs(state, actions, Modifier.fillMaxWidth()) }
            Failure(state)
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when (state.tab) {
                    DevToolsTab.Activity -> ActivityList(state, actions, beside = false)
                    DevToolsTab.Mocks -> MockList(state, actions, beside = false)
                    DevToolsTab.Storage -> StorageOverview(state, actions, beside = false)
                }
            }
        }
    }
}

/** The list and what was chosen in it, side by side. */
@Composable
internal fun WideDevTools(state: DevToolsState, actions: DevToolsActions, bar: Modifier) {
    Column(Modifier.fillMaxSize()) {
        Row(
            bar.fillMaxWidth().heightIn(min = 56.dp).padding(start = 8.dp, end = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            DevIcon(Icons.Grip, size = 14.dp, color = Dev.colors.text3)
            Title(state) { actions.selectTab(DevToolsTab.Activity); actions.select(null) }
            Tabs(state, actions, Modifier.width(304.dp))
            Spacer(Modifier.weight(1f))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PanelButtons(state, actions)
                DevIconButton(Icons.Close, stringResource(Res.string.devtools_close), actions::close)
            }
        }
        DevDivider()
        Failure(state)
        Row(Modifier.weight(1f)) {
            Box(Modifier.width(280.dp).fillMaxHeight()) {
                when (state.tab) {
                    DevToolsTab.Activity -> ActivityList(state, actions, beside = true)
                    DevToolsTab.Mocks -> MockList(state, actions, beside = true)
                    DevToolsTab.Storage -> StorageOverview(state, actions, beside = true)
                }
            }
            Box(Modifier.width(1.dp).fillMaxHeight().background(Dev.colors.border))
            Box(Modifier.weight(1f).fillMaxHeight()) {
                val selected = state.selected
                val draft = state.draft
                val page = state.storagePage
                when {
                    state.tab == DevToolsTab.Activity && selected != null -> EntryDetail(selected, state, actions, beside = true)
                    state.tab == DevToolsTab.Mocks && draft != null -> MockEditor(draft, state, actions, beside = true)
                    state.tab == DevToolsTab.Storage && page != null -> StorageDetail(page, state, actions, beside = true)
                    state.tab == DevToolsTab.Activity -> LiveView(state, actions, beside = true)
                    else -> Choose(state.tab)
                }
            }
        }
    }
}

@Composable
private fun Choose(tab: DevToolsTab) {
    val (icon, text) = if (tab == DevToolsTab.Mocks) Icons.Flask to Res.string.choose_mock else Icons.Database to Res.string.choose_table
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Nothing(icon, stringResource(text), null) }
}

@Composable
private fun Title(state: DevToolsState, onLive: () -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        DevText(stringResource(Res.string.devtools_title), Modifier.semantics { heading() }, style = Dev.large, maxLines = 1)
        val (tone, text) = when {
            !state.signedIn -> Tone.Neutral to Res.string.signed_out
            state.online -> Tone.Accent to Res.string.live
            else -> Tone.Warn to Res.string.offline
        }
        val (fill, ink) = tone.colors()
        val open = stringResource(Res.string.open_live)
        Row(
            // More can be pressed than is seen.
            Modifier.clip(Shapes.pill).clickable(role = Role.Button, onClickLabel = open, onClick = onLive).heightIn(min = 44.dp).wrapContentHeight()
                .background(fill, Shapes.pill).padding(horizontal = 8.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (tone == Tone.Accent) Box(Modifier.size(6.dp).background(Dev.colors.accent, CircleShape))
            if (tone == Tone.Warn) DevIcon(Icons.Offline, size = 12.dp, color = ink)
            DevText(stringResource(text), style = Dev.smallTitle, color = ink, maxLines = 1)
        }
    }
}

@Composable
private fun Tabs(state: DevToolsState, actions: DevToolsActions, modifier: Modifier) {
    // Three words have to fit beside each other, also when text is very large.
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.3f))) {
        DevChoice(
            options = listOf(
                DevToolsTab.Activity to stringResource(Res.string.tab_activity),
                DevToolsTab.Mocks to stringResource(Res.string.tab_mocks),
                DevToolsTab.Storage to stringResource(Res.string.tab_storage),
            ),
            chosen = state.tab,
            onChoose = actions::selectTab,
            modifier = modifier,
        )
    }
}

@Composable
private fun PanelButtons(state: DevToolsState, actions: DevToolsActions) {
    DevIconButton(Icons.Shrink, stringResource(Res.string.shrink), actions::watch)
    if (state.tab == DevToolsTab.Activity) {
        DevIconButton(Icons.Trash, stringResource(Res.string.clear_activity), actions::clearActivity, enabled = state.timeline.isNotEmpty())
    }
}

@Composable
internal fun Failure(state: DevToolsState) {
    if (state.failed) DevNotice(stringResource(Res.string.failed), Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
}

/** What is asked before something can't be undone, and small forms. */
@Composable
internal fun Questions(state: DevToolsState, actions: DevToolsActions) {
    state.preference?.let { PreferenceForm(it, state, actions) }
    val question = state.question ?: return
    val no = { actions.ask(null) }
    val title: String
    val text: String
    val yes: String
    val keep: String
    when (question) {
        is Question.ClearTable -> {
            val rows = question.rows.toInt()
            title = stringResource(Res.string.ask_clear_table, question.table)
            text = if (question.table == "outbox") {
                pluralStringResource(Res.plurals.ask_clear_outbox_text, rows, rows)
            } else {
                pluralStringResource(Res.plurals.ask_clear_table_text, rows, rows)
            }
            yes = pluralStringResource(Res.plurals.delete_rows, rows, rows)
            keep = stringResource(Res.string.keep_it)
        }
        is Question.DeleteRow -> {
            title = stringResource(Res.string.ask_delete_row)
            text = if (question.table == "outbox") {
                pluralStringResource(Res.plurals.ask_clear_outbox_text, 1, 1)
            } else {
                pluralStringResource(Res.plurals.ask_clear_table_text, 1, 1)
            }
            yes = pluralStringResource(Res.plurals.delete_rows, 1, 1)
            keep = stringResource(Res.string.keep_it)
        }
        is Question.ClearPreferences -> {
            title = stringResource(Res.string.ask_clear_preferences)
            text = stringResource(Res.string.ask_clear_preferences_text)
            yes = pluralStringResource(Res.plurals.delete_preferences, question.count, question.count)
            keep = stringResource(Res.string.keep_them)
        }
        is Question.RunSql -> {
            title = stringResource(Res.string.ask_run_sql)
            text = stringResource(Res.string.ask_run_sql_text)
            yes = stringResource(Res.string.run_it)
            keep = stringResource(Res.string.cancel)
        }
        Question.FakeSave -> {
            title = stringResource(Res.string.ask_fake_save)
            text = stringResource(Res.string.ask_fake_save_text)
            yes = stringResource(Res.string.turn_on_mock)
            keep = stringResource(Res.string.cancel)
        }
    }
    DevDialog(
        title,
        onClose = no,
        actions = {
            DevButton(keep, no, kind = ButtonKind.Secondary)
            DevButton(yes, { actions.confirm(question) }, kind = if (question == Question.FakeSave) ButtonKind.Primary else ButtonKind.Destroy)
        },
    ) { DevText(text, color = Dev.colors.text2) }
}
