@file:OptIn(ExperimentalUuidApi::class)

package app.foundation.feature.crew

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.agents.Agent
import app.foundation.proto.channels.Channel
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

data class AgentItem(
    val id: String,
    val name: String,
    val title: String,
    val phase: String,
)

data class ChannelItem(
    val id: String,
    val name: String,
    val topic: String,
)

data class CrewUiState(
    val workspaceId: String = "",
    val agents: List<AgentItem>? = null,
    val channels: List<ChannelItem>? = null,
    val problem: String? = null,
    val busy: Boolean = false,
)

@OptIn(ExperimentalCoroutinesApi::class)
class CrewViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
) : ViewModel() {
    private val mutable = MutableStateFlow(CrewUiState())
    val state: StateFlow<CrewUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                mutable.update { it.copy(workspaceId = workspaceId) }
                combine(
                    driver.agents.watchList(workspaceId = workspaceId),
                    driver.channels.watchList(workspaceId = workspaceId),
                ) { agents, channels ->
                    agents to channels
                }
            }.collect { (agentsReport, channelsReport) ->
                mutable.update {
                    it.copy(
                        agents = agentsReport.answer?.items?.map(Agent::shown),
                        channels = channelsReport.answer?.items?.map(Channel::shown),
                        problem = agentsReport.problem ?: channelsReport.problem,
                    )
                }
            }
        }
    }

    fun createFromPurpose(name: String, purpose: String, onDone: (String) -> Unit) {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty()) return
        val id = Uuid.generateV7().toString()
        mutable.update { it.copy(busy = true, problem = null) }
        viewModelScope.launch {
            try {
                val created = driver.agents.createFromPurpose(
                    id = id,
                    workspaceId = workspaceId,
                    name = name.trim(),
                    purpose = purpose.trim(),
                )
                mutable.update { it.copy(busy = false) }
                onDone(created.id)
            } catch (refused: Refused) {
                mutable.update { it.copy(busy = false, problem = refused.key) }
            }
        }
    }

    fun clearProblem() {
        mutable.update { it.copy(problem = null) }
    }
}

private fun Agent.shown() = AgentItem(
    id = id,
    name = name,
    title = title,
    phase = phase,
)

private fun Channel.shown() = ChannelItem(
    id = id,
    name = name,
    topic = topic,
)
