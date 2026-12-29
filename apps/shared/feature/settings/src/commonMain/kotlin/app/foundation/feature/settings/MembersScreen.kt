package app.foundation.feature.settings

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.AppLanguage
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.FieldKind
import app.foundation.designsystem.Icons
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
import app.foundation.designsystem.UiText
import app.foundation.designsystem.reasonText
import app.foundation.designsystem.resources.Res as Shared
import app.foundation.designsystem.resources.cancel
import app.foundation.designsystem.resources.try_again
import app.foundation.feature.settings.resources.*
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel
import org.koin.core.parameter.parametersOf

private sealed interface Asking {
    data object Leave : Asking
    data class Change(val member: MemberItem) : Asking
    data class Remove(val member: MemberItem) : Asking
}

@Composable
fun MembersRoute(workspaceId: String, onBack: () -> Unit, viewModel: MembersViewModel = koinViewModel { parametersOf(workspaceId) }) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    MembersScreen(state, viewModel, onBack)
}

@Composable
fun MembersScreen(state: MembersUiState, actions: MembersActions, onBack: () -> Unit) {
    var inviting by rememberSaveable { mutableStateOf(false) }
    var asking by remember { mutableStateOf<Asking?>(null) }
    val invite = { open: Boolean ->
        actions.forgetFailure()
        inviting = open
    }
    val ask = { what: Asking? ->
        actions.forgetFailure()
        asking = what
    }

    UiScreen(stringResource(Res.string.members), onBack = onBack, actions = {
        if (state.manages) {
            UiIconButton(Icons.Plus, stringResource(Res.string.invite), { invite(true) })
        }
    }) {
        UiPage {
            val problem = state.failed.takeIf { !inviting && asking == null } ?: state.problem
            problem?.let {
                UiNotice(reasonText(it)) {
                    UiButton(stringResource(Shared.string.try_again), {
                        actions.forgetFailure()
                        actions.tryAgain()
                    }, kind = ButtonKind.Secondary)
                }
            }
            val members = state.members
            if (members == null) {
                if (state.problem == null) UiCard { LoadingRow() }
                return@UiPage
            }
            UiCard {
                members.forEachIndexed { index, member ->
                    if (index > 0) UiDivider()
                    val changeable = state.canChange(member)
                    val change = { ask(Asking.Change(member)) }
                    UiRow(member.name, detail = member.email, onClick = change.takeIf { changeable }) {
                        UiBadge(member.role.text())
                        if (changeable) UiIcon(Icons.ChevronRight)
                    }
                }
            }
            if (state.invited.isNotEmpty()) {
                UiCard(title = stringResource(Res.string.invited)) {
                    state.invited.forEachIndexed { index, invitation ->
                        if (index > 0) UiDivider()
                        UiRow(invitation.email, detail = invitation.role.text()) {
                            UiIconButton(
                                Icons.Close, stringResource(Res.string.cancel_invitation, invitation.email),
                                { actions.cancelInvitation(invitation.id) }, Modifier.offset(x = 8.dp), enabled = !state.busy,
                            )
                        }
                    }
                }
            }
            UiButton(stringResource(Res.string.leave), { ask(Asking.Leave) }, Modifier.fillMaxWidth(), ButtonKind.Secondary)
        }
    }

    if (inviting) Invite(state, actions) { invite(false) }
    when (val now = asking) {
        null -> Unit
        is Asking.Leave -> Confirm(
            stringResource(Res.string.leave_title, state.workspaceName), stringResource(Res.string.leave_text),
            stringResource(Res.string.leave_short), state, { ask(null) },
        ) { actions.leave(onBack) }
        is Asking.Change -> Change(now.member, state, { ask(null) }, { ask(Asking.Remove(now.member)) }) {
            actions.changeRole(now.member, it) { ask(null) }
        }
        is Asking.Remove -> Confirm(
            stringResource(Res.string.remove_title, now.member.name), stringResource(Res.string.remove_text),
            stringResource(Res.string.remove_short), state, { ask(null) },
        ) { actions.remove(now.member) { ask(null) } }
    }
}

@Composable
private fun MemberRole.text() = stringResource(
    when (this) {
        MemberRole.Owner -> Res.string.owner
        MemberRole.Admin -> Res.string.admin
        MemberRole.Member -> Res.string.member
    },
)

@Composable
private fun Change(member: MemberItem, state: MembersUiState, onClose: () -> Unit, onRemove: () -> Unit, onSave: (MemberRole) -> Unit) {
    var role by rememberSaveable { mutableStateOf(member.role) }
    UiDialog(member.name, onClose, actions = {
        UiButton(stringResource(Res.string.remove_short), onRemove, kind = ButtonKind.Secondary)
        UiButton(stringResource(Res.string.save), { onSave(role) }, busy = state.busy)
    }) {
        // Nobody can make someone more than they are themself.
        val roles = MemberRole.entries.filter { it <= state.role }
        UiChoice(roles.map { it to it.text() }, role, { role = it }, Modifier.fillMaxWidth())
        UiText(stringResource(role.help()), color = Ui.colors.text2)
        state.failed?.let { UiNotice(reasonText(it)) }
    }
}

private fun MemberRole.help() = when (this) {
    MemberRole.Owner -> Res.string.owner_help
    MemberRole.Admin -> Res.string.admin_help
    MemberRole.Member -> Res.string.member_help
}

@Composable
private fun Confirm(title: String, text: String, button: String, state: MembersUiState, onClose: () -> Unit, onYes: () -> Unit) {
    UiDialog(title, onClose, actions = {
        UiButton(stringResource(Shared.string.cancel), onClose, kind = ButtonKind.Secondary)
        UiButton(button, onYes, kind = ButtonKind.Danger, busy = state.busy)
    }) {
        UiText(text, color = Ui.colors.text2)
        state.failed?.let { UiNotice(reasonText(it)) }
    }
}

@Composable
private fun Invite(state: MembersUiState, actions: MembersActions, onClose: () -> Unit) {
    var email by rememberSaveable { mutableStateOf("") }
    var role by rememberSaveable { mutableStateOf(MemberRole.Member) }
    val language = AppLanguage.current
    val send = { actions.invite(email, role, language, onClose) }
    UiDialog(stringResource(Res.string.invite), onClose, actions = {
        UiButton(stringResource(Shared.string.cancel), onClose, kind = ButtonKind.Secondary)
        UiButton(stringResource(Res.string.send_invite), send, busy = state.busy)
    }) {
        UiText(stringResource(Res.string.invite_text), color = Ui.colors.text2)
        UiField(
            stringResource(Res.string.email), email, { email = it }, kind = FieldKind.Email,
            error = state.failed?.let { reasonText(it) }, onDone = send,
        )
        UiChoice(
            listOf(MemberRole.Member, MemberRole.Admin).map { it to it.text() },
            role, { role = it }, Modifier.fillMaxWidth(),
        )
    }
}
