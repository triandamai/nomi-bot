@file:OptIn(ExperimentalUuidApi::class)

package app.foundation.feature.crew

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.approvals.ApprovalRequest
import app.foundation.proto.messages.ChatMessage
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class ChatMessageItem(
    val id: String,
    val role: String,
    val senderName: String,
    val text: String,
)

data class PendingApprovalItem(
    val id: String,
    val toolName: String,
    val summary: String,
    val version: Long,
)

data class ChatUiState(
    val workspaceId: String = "",
    val conversationId: String = "",
    val threadId: String = "",
    val title: String = "",
    val draft: String = "",
    val messages: List<ChatMessageItem>? = null,
    val approvals: List<PendingApprovalItem> = emptyList(),
    val problem: String? = null,
    val sending: Boolean = false,
)

@OptIn(ExperimentalCoroutinesApi::class)
class ChatViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
    private val conversationId: String,
    private val threadId: String,
    title: String,
) : ViewModel() {
    private val mutable = MutableStateFlow(
        ChatUiState(
            conversationId = conversationId,
            threadId = threadId,
            title = title,
        ),
    )
    val state: StateFlow<ChatUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            driver.chatDrafts.watchGet(conversationId = conversationId, threadId = threadId)
                .collect { report ->
                    val text = report.answer?.text
                    if (text != null && mutable.value.draft.isEmpty()) {
                        mutable.update { it.copy(draft = text) }
                    }
                }
        }
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                mutable.update { it.copy(workspaceId = workspaceId) }
                combine(
                    driver.messages.watchList(
                        workspaceId = workspaceId,
                        conversationId = conversationId,
                        threadId = threadId,
                    ),
                    driver.approvals.watchList(
                        workspaceId = workspaceId,
                        status = "pending",
                        conversationId = conversationId,
                    ),
                ) { messages, approvals ->
                    messages to approvals
                }
            }.collect { (messagesReport, approvalsReport) ->
                mutable.update {
                    it.copy(
                        messages = messagesReport.answer?.items?.map(ChatMessage::shown),
                        approvals = approvalsReport.answer?.items?.map(ApprovalRequest::shown).orEmpty(),
                        problem = messagesReport.problem ?: approvalsReport.problem,
                    )
                }
            }
        }
    }

    fun editDraft(text: String) {
        mutable.update { it.copy(draft = text) }
        viewModelScope.launch {
            try {
                driver.chatDrafts.save(conversationId = conversationId, threadId = threadId, text = text)
            } catch (_: Refused) {
                // Local draft failures should not block typing.
            }
        }
    }

    fun send() {
        val snapshot = mutable.value
        val text = snapshot.draft.trim()
        if (text.isEmpty() || snapshot.workspaceId.isEmpty()) return
        mutable.update { it.copy(sending = true, problem = null) }
        viewModelScope.launch {
            try {
                driver.messages.create(
                    id = Uuid.generateV7().toString(),
                    workspaceId = snapshot.workspaceId,
                    conversationId = conversationId,
                    threadId = threadId,
                    role = "user",
                    senderName = "You",
                    text = text,
                    dispatch = true,
                )
                driver.chatDrafts.clear(conversationId = conversationId, threadId = threadId)
                mutable.update { it.copy(draft = "", sending = false) }
            } catch (refused: Refused) {
                mutable.update { it.copy(sending = false, problem = refused.key) }
            }
        }
    }

    fun stop() {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty()) return
        viewModelScope.launch {
            try {
                driver.messages.stop(
                    workspaceId = workspaceId,
                    conversationId = conversationId,
                    threadId = threadId,
                )
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }

    fun resolveApproval(item: PendingApprovalItem, allow: Boolean) {
        viewModelScope.launch {
            try {
                driver.approvals.resolve(
                    id = item.id,
                    baseVersion = item.version,
                    decision = if (allow) "approved" else "denied",
                )
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }
}

private fun ChatMessage.shown() = ChatMessageItem(
    id = id,
    role = role,
    senderName = sender_name,
    text = text,
)

private fun ApprovalRequest.shown() = PendingApprovalItem(
    id = id,
    toolName = tool_name,
    summary = summary,
    version = version,
)
