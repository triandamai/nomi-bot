package app.foundation.feature.scout

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.scout.FollowUp
import app.foundation.proto.scout.Routine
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

data class FollowUpItem(val id: String, val title: String, val detail: String, val status: String)
data class RoutineItem(val id: String, val name: String, val schedule: String, val enabled: Boolean)

data class ScoutUiState(
    val workspaceId: String = "",
    val followUps: List<FollowUpItem>? = null,
    val routines: List<RoutineItem> = emptyList(),
    val problem: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class ScoutViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
) : ViewModel() {
    private val mutable = MutableStateFlow(ScoutUiState())
    val state: StateFlow<ScoutUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                combine(
                    driver.scout.watchList(workspaceId = workspaceId),
                    driver.scout.watchListRoutines(workspaceId = workspaceId),
                ) { followUps, routines ->
                    ScoutUiState(
                        workspaceId = workspaceId,
                        followUps = followUps.answer?.items?.map(FollowUp::shown),
                        routines = routines.answer?.items?.map(Routine::shown) ?: emptyList(),
                        problem = followUps.problem ?: routines.problem,
                    )
                }
            }.collect { next -> mutable.value = next }
        }
    }

    fun act(id: String, action: String) {
        viewModelScope.launch {
            try {
                driver.scout.actOnFollowUp(id = id, action = action)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }

    fun runRoutine(id: String) {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty()) return
        viewModelScope.launch {
            try {
                driver.scout.runRoutineNow(workspaceId = workspaceId, id = id)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }
}

private fun FollowUp.shown() = FollowUpItem(id = id, title = title, detail = detail, status = status)
private fun Routine.shown() = RoutineItem(id = id, name = name, schedule = schedule, enabled = enabled)
