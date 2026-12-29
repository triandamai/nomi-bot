package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.ButtonKind
import app.devtools.ui.Dev
import app.devtools.ui.DevActions
import app.devtools.ui.DevButton
import app.devtools.ui.DevChoice
import app.devtools.ui.DevDivider
import app.devtools.ui.DevField
import app.devtools.ui.DevIcon
import app.devtools.ui.DevIconButton
import app.devtools.ui.DevSwitch
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.code
import app.devtools.ui.focusRing
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** The replies that are faked. */
@Composable
internal fun MockList(state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    if (state.mocks.isEmpty()) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).bottomEdge(), horizontalAlignment = Alignment.CenterHorizontally) {
            Nothing(Icons.Flask, stringResource(Res.string.no_mocks_title), stringResource(Res.string.no_mocks_text)) {
                DevButton(stringResource(Res.string.new_mock), actions::newMock, icon = Icons.Plus)
                DevText(stringResource(Res.string.no_mocks_hint), style = Dev.small, color = Dev.colors.text3)
            }
        }
        return
    }
    Column(Modifier.fillMaxSize()) {
        if (beside) {
            DevButton(stringResource(Res.string.new_mock), actions::newMock, Modifier.fillMaxWidth().padding(12.dp), ButtonKind.Secondary, Icons.Plus)
            DevDivider()
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).bottomEdge()) {
                // Only when they are all off, which would make the switches below a lie.
                if (!state.mocksOn) Box(Modifier.padding(12.dp)) { AllMocks(state, actions) }
                state.mocks.forEach {
                    MockLine(it, chosen = it.id == state.draft?.id, actions)
                    DevDivider()
                }
            }
            return
        }
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            AllMocks(state, actions)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                state.mocks.forEach { MockCard(it, actions) }
            }
        }
        DevDivider()
        DevActions(Modifier.bottomEdge().padding(horizontal = 16.dp, vertical = 12.dp)) { DevButton(stringResource(Res.string.new_mock), actions::newMock) }
    }
}

@Composable
private fun AllMocks(state: DevToolsState, actions: DevToolsActions) {
    val answering = state.answeringMocks
    Row(
        Modifier.fillMaxWidth().background(if (answering > 0) Dev.colors.warnSoft else Dev.colors.surface2, Shapes.medium)
            .padding(start = 12.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DevIcon(Icons.Flask, size = 20.dp, color = if (answering > 0) Dev.colors.warn else Dev.colors.text2)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val title = if (answering > 0) pluralStringResource(Res.plurals.mocks_answering, answering, answering) else stringResource(Res.string.mocks_off)
            DevText(title, style = Dev.title)
            DevText(stringResource(if (answering > 0) Res.string.mocks_until else Res.string.mocks_off_text), style = Dev.small, color = Dev.colors.text2)
        }
        DevSwitch(state.mocksOn, actions::setMocks, stringResource(Res.string.all_mocks))
    }
}

@Composable
private fun MockCard(mock: MockItem, actions: DevToolsActions) {
    val colors = Dev.colors
    Row(
        Modifier
            .fillMaxWidth()
            .focusRing(Shapes.medium)
            .clip(Shapes.medium)
            .background(colors.surface)
            .border(1.dp, colors.border, Shapes.medium)
            .clickable(role = Role.Button) { actions.editMock(mock.id) }
            .padding(start = 12.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            DevText(mock.path, style = Dev.title.code, color = if (mock.on) colors.text else colors.text2, maxLines = 2)
            MockReplyText(mock)
            val used = if (mock.used == 0) stringResource(Res.string.not_used_yet) else pluralStringResource(Res.plurals.used, mock.used, mock.used)
            DevText(used, style = Dev.small, color = colors.text3)
        }
        DevSwitch(mock.on, { actions.setMock(mock.id, it) }, stringResource(Res.string.mock_of, mock.path))
    }
}

@Composable
private fun MockLine(mock: MockItem, chosen: Boolean, actions: DevToolsActions) {
    val colors = Dev.colors
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    Row(
        Modifier.fillMaxWidth().background(if (chosen) colors.accentSoft else if (hovered) colors.surfaceHover else Color.Transparent)
            .focusRing(Shapes.small)
            .clickable(interaction, null, role = Role.Button) { actions.editMock(mock.id) }
            .heightIn(min = 56.dp).padding(horizontal = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            DevText(mock.path, style = Dev.smallTitle.code, color = if (mock.on) colors.text else colors.text2, maxLines = 1)
            MockReplyText(mock)
        }
        DevSwitch(mock.on, { actions.setMock(mock.id, it) }, stringResource(Res.string.mock_of, mock.path))
    }
}

@Composable
private fun MockReplyText(mock: MockItem) {
    val colors = Dev.colors
    val reply = when (mock.reply) {
        MockReply.Success -> stringResource(Res.string.reply_success)
        MockReply.Error -> stringResource(Res.string.reply_error_is, errorText(mock.error))
        MockReply.Offline -> stringResource(Res.string.no_connection)
    }
    val ink = when {
        !mock.on -> colors.text2
        mock.reply == MockReply.Error -> colors.danger
        mock.reply == MockReply.Offline -> colors.warn
        else -> colors.text2
    }
    DevText(if (mock.delayMs > 0) stringResource(Res.string.after, reply, durationText(mock.delayMs)) else reply, style = Dev.small, color = ink)
}

@Composable
internal fun MockEditor(draft: MockDraft, state: DevToolsState, actions: DevToolsActions, beside: Boolean) {
    val used = state.mocks.find { it.id == draft.id }?.used ?: 0
    val copiedAt = draft.copiedAtMs
    Detail(
        title = stringResource(if (draft.id == 0L) Res.string.new_mock else Res.string.edit_mock),
        subtitle = when {
            copiedAt != null -> stringResource(Res.string.copied_from, timeText(copiedAt))
            used > 0 -> pluralStringResource(Res.plurals.used, used, used)
            else -> stringResource(Res.string.not_used_yet)
        },
        beside = beside,
        onBack = { actions.changeMock(null) },
        isCode = false,
        end = { if (draft.id != 0L) DevIconButton(Icons.Trash, stringResource(Res.string.delete_mock), { actions.deleteMock(draft.id) }) },
        actions = { DevButton(stringResource(Res.string.save_mock), actions::saveMock) },
    ) {
        Failure(state)
        DevField(
            label = stringResource(Res.string.request),
            value = draft.path,
            onChange = { actions.changeMock(draft.copy(path = it, problem = "")) },
            hint = stringResource(Res.string.path_hint),
            error = if (draft.problem == "path") stringResource(Res.string.path_wrong) else null,
            onDone = actions::saveMock,
        )
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            DevText(stringResource(Res.string.reply_with), style = Dev.smallTitle, color = Dev.colors.text2)
            DevChoice(
                options = listOf(
                    MockReply.Success to stringResource(Res.string.reply_success),
                    MockReply.Error to stringResource(Res.string.reply_error),
                    MockReply.Offline to stringResource(Res.string.offline),
                ),
                chosen = draft.reply,
                onChoose = { actions.changeMock(draft.copy(reply = it, problem = "")) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        when (draft.reply) {
            MockReply.Success -> {
                val real = state.realReply(draft.path.trim())
                DevField(
                    label = stringResource(Res.string.response_body),
                    value = draft.body,
                    onChange = { actions.changeMock(draft.copy(body = it, problem = "")) },
                    hint = stringResource(Res.string.body_hint),
                    error = if (draft.problem == "body") stringResource(Res.string.body_wrong, draft.line) else null,
                    lines = 6..16,
                    action = if (real != null && real != draft.body) {
                        { TextAction(stringResource(Res.string.reset_body), { actions.changeMock(draft.copy(body = real, problem = "")) }, Modifier.offset(x = 8.dp)) }
                    } else {
                        null
                    },
                )
            }
            MockReply.Error -> Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                DevText(stringResource(Res.string.which_error), style = Dev.smallTitle, color = Dev.colors.text2)
                MockErrors.forEach { key ->
                    ErrorOption(errorText(key), effectText(key), on = draft.error == key, beside) { actions.changeMock(draft.copy(error = key)) }
                }
            }
            MockReply.Offline -> DevText(stringResource(Res.string.offline_effect), color = Dev.colors.text2)
        }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            DevText(stringResource(Res.string.delay), style = Dev.smallTitle, color = Dev.colors.text2)
            DevChoice(
                options = listOf(0L, 1_000L, 3_000L, 10_000L).map { it to if (it == 0L) stringResource(Res.string.delay_none) else durationText(it) },
                chosen = draft.delayMs,
                onChoose = { actions.changeMock(draft.copy(delayMs = it)) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Composable
private fun ErrorOption(title: String, effect: String, on: Boolean, beside: Boolean, onChoose: () -> Unit) {
    val colors = Dev.colors
    Row(
        Modifier
            .fillMaxWidth()
            .focusRing(Shapes.medium)
            .clip(Shapes.medium)
            .background(if (on) colors.accentSoft else colors.surface)
            .border(1.dp, if (on) colors.accent else colors.border, Shapes.medium)
            .selectable(on, role = Role.RadioButton, onClick = onChoose)
            .heightIn(min = if (beside) 40.dp else 52.dp)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(16.dp).border(if (on) 4.dp else 1.dp, if (on) colors.accent else colors.borderStrong, CircleShape))
        if (beside) {
            DevText(title, style = Dev.title)
            DevText(effect, Modifier.weight(1f), style = Dev.small, color = colors.text2, align = TextAlign.End)
        } else {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                DevText(title, style = Dev.title)
                DevText(effect, style = Dev.small, color = colors.text2)
            }
        }
    }
}
