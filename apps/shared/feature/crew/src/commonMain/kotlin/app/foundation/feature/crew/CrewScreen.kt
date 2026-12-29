package app.foundation.feature.crew

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.Icons
import app.foundation.designsystem.Tone
import app.foundation.designsystem.UiBadge
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiDialog
import app.foundation.designsystem.UiDivider
import app.foundation.designsystem.UiField
import app.foundation.designsystem.UiIconButton
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.reasonText
import app.foundation.designsystem.resources.Res as Shared
import app.foundation.designsystem.resources.cancel
import app.foundation.feature.crew.resources.Res
import app.foundation.feature.crew.resources.crew_agents
import app.foundation.feature.crew.resources.crew_channels
import app.foundation.feature.crew.resources.crew_create
import app.foundation.feature.crew.resources.crew_empty_text
import app.foundation.feature.crew.resources.crew_empty_title
import app.foundation.feature.crew.resources.crew_name
import app.foundation.feature.crew.resources.crew_new_from_purpose
import app.foundation.feature.crew.resources.crew_purpose
import app.foundation.feature.crew.resources.crew_title
import org.jetbrains.compose.resources.stringResource

@Composable
fun CrewRoute(
    model: CrewViewModel,
    onOpenAgent: (AgentItem) -> Unit,
    onOpenChannel: (ChannelItem) -> Unit,
    openConversationId: String?,
) {
    val state by model.state.collectAsStateWithLifecycle()
    CrewScreen(
        state = state,
        openConversationId = openConversationId,
        onOpenAgent = onOpenAgent,
        onOpenChannel = onOpenChannel,
        onCreateFromPurpose = model::createFromPurpose,
    )
}

@Composable
fun CrewScreen(
    state: CrewUiState,
    openConversationId: String? = null,
    onOpenAgent: (AgentItem) -> Unit,
    onOpenChannel: (ChannelItem) -> Unit,
    onCreateFromPurpose: (String, String, (String) -> Unit) -> Unit,
) {
    var dialogOpen by rememberSaveable { mutableStateOf(false) }

    UiScreen(
        title = stringResource(Res.string.crew_title),
        actions = {
            UiIconButton(Icons.Plus, stringResource(Res.string.crew_new_from_purpose), { dialogOpen = true })
        },
    ) {
        val agents = state.agents
        val channels = state.channels
        if (agents == null && channels == null && state.problem == null) {
            UiPage {
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
            }
        } else {
            UiPage(gap = 16.dp) {
                state.problem?.let { UiNotice(reasonText(it)) }
                if (agents.isNullOrEmpty() && channels.isNullOrEmpty()) {
                    UiCard(title = stringResource(Res.string.crew_empty_title)) {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            UiRow(title = stringResource(Res.string.crew_empty_text), icon = Icons.Users)
                            UiButton(stringResource(Res.string.crew_new_from_purpose), { dialogOpen = true })
                        }
                    }
                } else {
                    if (!agents.isNullOrEmpty()) {
                        UiCard(title = stringResource(Res.string.crew_agents)) {
                            agents.forEachIndexed { index, agent ->
                                if (index > 0) UiDivider()
                                UiRow(
                                    title = agent.name,
                                    detail = agent.title.ifBlank { null },
                                    icon = Icons.Users,
                                    chosen = openConversationId == agent.id,
                                    onClick = { onOpenAgent(agent) },
                                ) {
                                    if (agent.phase.isNotBlank() && agent.phase != "idle") {
                                        UiBadge(agent.phase, tone = Tone.Accent)
                                    }
                                }
                            }
                        }
                    }
                    if (!channels.isNullOrEmpty()) {
                        UiCard(title = stringResource(Res.string.crew_channels)) {
                            channels.forEachIndexed { index, channel ->
                                if (index > 0) UiDivider()
                                UiRow(
                                    title = channel.name,
                                    detail = channel.topic.ifBlank { null },
                                    icon = Icons.Notes,
                                    chosen = openConversationId == channel.id,
                                    onClick = { onOpenChannel(channel) },
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    if (dialogOpen) {
        CreateCrewDialog(
            busy = state.busy,
            onClose = { dialogOpen = false },
            onCreate = { name, purpose ->
                onCreateFromPurpose(name, purpose) {
                    dialogOpen = false
                }
            },
        )
    }
}

@Composable
private fun CreateCrewDialog(
    busy: Boolean,
    onClose: () -> Unit,
    onCreate: (String, String) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf("") }
    var purpose by rememberSaveable { mutableStateOf("") }
    UiDialog(
        title = stringResource(Res.string.crew_new_from_purpose),
        onClose = onClose,
        actions = {
            UiButton(stringResource(Shared.string.cancel), onClose, kind = ButtonKind.Secondary)
            UiButton(
                stringResource(Res.string.crew_create),
                {
                    if (name.isNotBlank() && purpose.isNotBlank()) {
                        onCreate(name, purpose)
                    }
                },
                busy = busy,
            )
        },
    ) {
        UiField(stringResource(Res.string.crew_name), name, { name = it })
        UiField(stringResource(Res.string.crew_purpose), purpose, { purpose = it })
    }
}
