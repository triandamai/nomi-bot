package app.foundation.feature.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.approvals.ApprovalRequest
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

data class ApprovalItem(
    val id: String,
    val toolName: String,
    val summary: String,
    val version: Long,
)

data class HomeUiState(
    val approvals: List<ApprovalItem>? = null,
    val projectCount: Int = 0,
    val crewCount: Int = 0,
    val problem: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class HomeViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
) : ViewModel() {
    private val mutable = MutableStateFlow(HomeUiState())
    val state: StateFlow<HomeUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                combine(
                    driver.approvals.watchList(workspaceId = workspaceId, status = "pending"),
                    driver.projects.watchList(workspaceId = workspaceId),
                    driver.agents.watchList(workspaceId = workspaceId),
                ) { approvals, projects, agents ->
                    HomeUiState(
                        approvals = approvals.answer?.items?.map(ApprovalRequest::shown),
                        projectCount = projects.answer?.items?.size ?: 0,
                        crewCount = agents.answer?.items?.size ?: 0,
                        problem = approvals.problem ?: projects.problem ?: agents.problem,
                    )
                }
            }.collect { next -> mutable.value = next }
        }
    }

    fun resolveApproval(item: ApprovalItem, allow: Boolean) {
        viewModelScope.launch {
            try {
                driver.approvals.resolve(
                    id = item.id,
                    baseVersion = item.version,
                    decision = if (allow) "allow_once" else "deny",
                )
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }
}

private fun ApprovalRequest.shown() = ApprovalItem(
    id = id,
    toolName = tool_name,
    summary = summary,
    version = version,
)
