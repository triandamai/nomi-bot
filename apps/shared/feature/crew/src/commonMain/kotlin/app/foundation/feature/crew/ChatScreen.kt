package app.foundation.feature.crew

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.Icons
import app.foundation.designsystem.Tone
import app.foundation.designsystem.UiActions
import app.foundation.designsystem.UiBadge
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiEmpty
import app.foundation.designsystem.UiField
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.UiText
import app.foundation.designsystem.reasonText
import app.foundation.feature.crew.resources.Res
import app.foundation.feature.crew.resources.chat_allow
import app.foundation.feature.crew.resources.chat_approvals
import app.foundation.feature.crew.resources.chat_composer_label
import app.foundation.feature.crew.resources.chat_deny
import app.foundation.feature.crew.resources.chat_empty
import app.foundation.feature.crew.resources.chat_files
import app.foundation.feature.crew.resources.chat_no_selection
import app.foundation.feature.crew.resources.chat_send
import app.foundation.feature.crew.resources.chat_stop
import app.foundation.feature.crew.resources.chat_title
import app.foundation.files.AddFilesButton
import app.foundation.files.FileList
import app.foundation.files.FilesToast
import app.foundation.files.FilesViewModel
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel
import org.koin.core.parameter.parametersOf

@Composable
fun ChatRoute(
    conversationId: String,
    threadId: String,
    title: String,
    onBack: (() -> Unit)?,
) {
    val model = koinViewModel<ChatViewModel>(key = "chat-$conversationId-$threadId") {
        parametersOf(conversationId, threadId, title)
    }
    val files = koinViewModel<FilesViewModel>(key = "chat-files-$conversationId") {
        parametersOf("messages", conversationId)
    }
    val state by model.state.collectAsStateWithLifecycle()
    ChatScreen(
        state = state,
        files = files,
        onEditDraft = model::editDraft,
        onSend = model::send,
        onStop = model::stop,
        onResolveApproval = model::resolveApproval,
        onBack = onBack,
    )
}

@Composable
fun ChatScreen(
    state: ChatUiState,
    files: FilesViewModel? = null,
    onEditDraft: (String) -> Unit,
    onSend: () -> Unit,
    onStop: () -> Unit,
    onResolveApproval: (PendingApprovalItem, Boolean) -> Unit,
    onBack: (() -> Unit)?,
) {
    UiScreen(
        title = state.title.ifBlank { stringResource(Res.string.chat_title) },
        onBack = onBack,
        actions = {
            if (files != null) AddFilesButton(files)
        },
    ) {
        UiPage(gap = 16.dp) {
            state.problem?.let { UiNotice(reasonText(it)) }
            if (state.approvals.isNotEmpty()) {
                UiCard(title = stringResource(Res.string.chat_approvals)) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        state.approvals.forEach { approval ->
                            UiRow(
                                title = approval.toolName,
                                detail = approval.summary,
                                detailTone = Tone.Warn,
                                icon = Icons.Alert,
                            )
                            UiActions {
                                UiButton(
                                    stringResource(Res.string.chat_allow),
                                    { onResolveApproval(approval, true) },
                                )
                                UiButton(
                                    stringResource(Res.string.chat_deny),
                                    { onResolveApproval(approval, false) },
                                    kind = ButtonKind.Secondary,
                                )
                            }
                        }
                    }
                }
            }
            val messages = state.messages
            if (messages == null && state.problem == null) {
                UiSkeleton(Modifier.fillMaxWidth().height(72.dp))
            } else if (messages.isNullOrEmpty()) {
                UiCard {
                    UiRow(title = stringResource(Res.string.chat_empty), icon = Icons.Notes)
                }
            } else {
                UiCard {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        messages.forEach { message ->
                            UiRow(
                                title = message.senderName.ifBlank { message.role },
                                detail = message.text,
                                end = {
                                    if (message.role == "assistant") {
                                        UiBadge("AI", tone = Tone.Accent)
                                    }
                                },
                            )
                        }
                    }
                }
            }
            UiCard {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    UiField(
                        stringResource(Res.string.chat_composer_label),
                        state.draft,
                        onEditDraft,
                        onDone = onSend,
                    )
                    UiActions {
                        UiButton(stringResource(Res.string.chat_send), onSend, busy = state.sending)
                        UiButton(stringResource(Res.string.chat_stop), onStop, kind = ButtonKind.Secondary)
                    }
                }
            }
            if (files != null) {
                UiCard(title = stringResource(Res.string.chat_files)) {
                    FileList(files)
                }
            }
        }
        if (files != null) FilesToast(files)
    }
}

@Composable
fun NoChatScreen() {
    UiEmpty(
        icon = Icons.Users,
        title = stringResource(Res.string.chat_no_selection),
        text = stringResource(Res.string.chat_empty),
    )
}
