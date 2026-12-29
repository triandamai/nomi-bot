package app.foundation.feature.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.FieldKind
import app.foundation.designsystem.Icons
import app.foundation.designsystem.ThemeChoice
import app.foundation.designsystem.Tone
import app.foundation.designsystem.Ui
import app.foundation.designsystem.UiBadge
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiChoice
import app.foundation.designsystem.UiDialog
import app.foundation.designsystem.UiDivider
import app.foundation.designsystem.UiField
import app.foundation.designsystem.UiIcon
import app.foundation.designsystem.UiIconButton
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.UiText
import app.foundation.designsystem.reasonText
import app.foundation.designsystem.resources.Res as Shared
import app.foundation.designsystem.resources.cancel
import app.foundation.designsystem.resources.try_again
import app.foundation.feature.settings.resources.*
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

private enum class Open { Nothing, Name, Workspaces, NewWorkspace, SignOut }

/** @param onMembers gets the id of the workspace. */
@Composable
fun SettingsRoute(
    onMembers: (String) -> Unit,
    viewModel: SettingsViewModel = koinViewModel(),
    onPlugins: (() -> Unit)? = null,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    SettingsScreen(state, viewModel, onMembers, onPlugins = onPlugins)
}

@Composable
fun SettingsScreen(
    state: SettingsUiState,
    actions: SettingsActions,
    onMembers: (String) -> Unit,
    modifier: Modifier = Modifier,
    onPlugins: (() -> Unit)? = null,
) {
    var open by rememberSaveable { mutableStateOf(Open.Nothing) }
    val show = { what: Open ->
        actions.forgetFailure()
        open = what
    }

    UiScreen(stringResource(Res.string.settings), modifier) {
        UiPage {
            val problem = state.failed.takeIf { open == Open.Nothing } ?: state.problem
            problem?.let {
                UiNotice(reasonText(it), tone = if (it == "offline") Tone.Neutral else Tone.Danger) {
                    UiButton(stringResource(Shared.string.try_again), {
                        actions.forgetFailure()
                        actions.tryAgain()
                    }, kind = ButtonKind.Secondary)
                }
            }
            state.invitations.forEach { invitation ->
                UiNotice(stringResource(Res.string.invited_you, invitation.workspaceName), tone = Tone.Accent, icon = Icons.Mail) {
                    UiButton(stringResource(Res.string.join), { actions.join(invitation.id) }, busy = state.busy)
                }
            }
            UiCard(title = stringResource(Res.string.workspace)) {
                val now = state.workspace
                if (now == null) {
                    LoadingRow()
                } else {
                    UiRow(now.name, detail = now.kind(), onClick = { show(Open.Workspaces) }) { UiIcon(Icons.ChevronsUpDown) }
                    if (!now.personal) {
                        UiDivider()
                        UiRow(stringResource(Res.string.members), onClick = { onMembers(now.id) }) { UiIcon(Icons.ChevronRight) }
                    }
                }
            }
            UiCard(title = stringResource(Res.string.you)) {
                val me = state.me
                if (me == null) {
                    if (state.problem == null) LoadingRow() else UiRow(stringResource(Res.string.unknown))
                } else {
                    UiRow(me.name, detail = me.email, onClick = { show(Open.Name) }) { UiIcon(Icons.ChevronRight) }
                }
            }
            Look(state.theme, state.language, actions)
            if (onPlugins != null) {
                UiCard {
                    UiRow(stringResource(Res.string.plugins), icon = Icons.Terminal, onClick = onPlugins) { UiIcon(Icons.ChevronRight) }
                }
            }
            state.devices?.let { devices ->
                UiCard(title = stringResource(Res.string.devices)) {
                    devices.forEachIndexed { index, device ->
                        if (index > 0) UiDivider()
                        UiRow(device.name, icon = if (device.phone) Icons.Phone else Icons.Computer) {
                            if (device.current) {
                                UiBadge(stringResource(Res.string.this_device), tone = Tone.Accent)
                            } else {
                                val label = stringResource(Res.string.sign_out_device, device.name)
                                UiIconButton(Icons.Close, label, { actions.signOutDevice(device.id) }, Modifier.offset(x = 8.dp), enabled = !state.busy)
                            }
                        }
                    }
                }
            }
            UiButton(stringResource(Res.string.sign_out), { show(Open.SignOut) }, Modifier.fillMaxWidth(), ButtonKind.Secondary)
        }
    }

    val close = { show(Open.Nothing) }
    when (open) {
        Open.Nothing -> Unit
        Open.Name -> NameDialog(
            stringResource(Res.string.name), stringResource(Res.string.name), stringResource(Res.string.save),
            state.me?.name.orEmpty(), state.busy, state.failed, close,
        ) { actions.rename(it, close) }
        Open.NewWorkspace -> NameDialog(
            stringResource(Res.string.new_workspace), stringResource(Res.string.workspace_name), stringResource(Res.string.create),
            "", state.busy, state.failed, close,
        ) { actions.createWorkspace(it, close) }
        Open.Workspaces -> Workspaces(state, actions::chooseWorkspace, close) { show(Open.NewWorkspace) }
        Open.SignOut -> SignOut(state, actions::signOut, close)
    }
}

@Composable
private fun WorkspaceItem.kind() = stringResource(if (personal) Res.string.personal else Res.string.shared)

@Composable
internal fun LoadingRow() {
    UiSkeleton(Modifier.padding(16.dp).fillMaxWidth().height(24.dp))
}

@Composable
private fun Look(theme: ThemeChoice, language: String?, actions: SettingsActions) {
    UiCard(title = stringResource(Res.string.look)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Setting(stringResource(Res.string.theme)) {
                UiChoice(
                    listOf(
                        ThemeChoice.System to stringResource(Res.string.theme_system),
                        ThemeChoice.Light to stringResource(Res.string.theme_light),
                        ThemeChoice.Dark to stringResource(Res.string.theme_dark),
                    ),
                    theme, actions::theme, Modifier.fillMaxWidth(),
                )
            }
            Setting(stringResource(Res.string.language)) {
                UiChoice(
                    // Each in its own words, so anyone can find theirs.
                    listOf(null to stringResource(Res.string.language_system), "en" to "English", "id" to "Indonesia"),
                    language, actions::language, Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun Setting(label: String, content: @Composable ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        UiText(label, style = Ui.smallTitle, color = Ui.colors.text2)
        content()
    }
}

@Composable
private fun NameDialog(
    title: String,
    label: String,
    button: String,
    start: String,
    busy: Boolean,
    failed: String?,
    onClose: () -> Unit,
    onDone: (String) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf(start) }
    UiDialog(title, onClose, actions = {
        UiButton(stringResource(Shared.string.cancel), onClose, kind = ButtonKind.Secondary)
        UiButton(button, { onDone(name) }, busy = busy)
    }) {
        UiField(label, name, { name = it }, kind = FieldKind.Name, error = failed?.let { reasonText(it) }, onDone = { onDone(name) })
    }
}

@Composable
private fun Workspaces(state: SettingsUiState, onChoose: (String) -> Unit, onClose: () -> Unit, onNew: () -> Unit) {
    UiDialog(stringResource(Res.string.workspace), onClose, actions = {
        UiButton(stringResource(Res.string.new_workspace), onNew, kind = ButtonKind.Secondary, icon = Icons.Plus)
    }) {
        UiCard {
            state.workspaces.forEachIndexed { index, workspace ->
                if (index > 0) UiDivider()
                val on = workspace.id == state.workspace?.id
                UiRow(workspace.name, detail = workspace.kind(), chosen = on, onClick = {
                    onChoose(workspace.id)
                    onClose()
                }) { if (on) UiIcon(Icons.Check, color = Ui.colors.accentText) }
            }
        }
    }
}

@Composable
private fun SignOut(state: SettingsUiState, onSignOut: () -> Unit, onClose: () -> Unit) {
    UiDialog(stringResource(Res.string.sign_out_title), onClose, actions = {
        UiButton(stringResource(Shared.string.cancel), onClose, kind = ButtonKind.Secondary)
        UiButton(stringResource(Res.string.sign_out), onSignOut, kind = ButtonKind.Danger, busy = state.busy)
    }) {
        UiText(stringResource(Res.string.sign_out_text), color = Ui.colors.text2)
        if (state.unsent) UiNotice(stringResource(Res.string.sign_out_unsent), tone = Tone.Warn)
        state.failed?.let { UiNotice(reasonText(it)) }
    }
}
