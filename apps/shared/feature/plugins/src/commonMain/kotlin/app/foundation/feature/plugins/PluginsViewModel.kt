package app.foundation.feature.plugins

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.plugins.MemoryItem
import app.foundation.proto.plugins.Skill
import app.foundation.proto.runtimes.WorkerNode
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

data class WorkerItem(val id: String, val name: String, val platform: String, val status: String, val runtimes: Int)
data class SkillItem(val slug: String, val enabled: Boolean)
data class MemoryEntry(val id: String, val content: String, val kind: String)

data class PluginsUiState(
    val workspaceId: String = "",
    val workers: List<WorkerItem>? = null,
    val skills: List<SkillItem> = emptyList(),
    val memories: List<MemoryEntry> = emptyList(),
    val problem: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class PluginsViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
) : ViewModel() {
    private val mutable = MutableStateFlow(PluginsUiState())
    val state: StateFlow<PluginsUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                combine(
                    driver.runtimes.watchListWorkers(workspaceId = workspaceId),
                    driver.plugins.watchListSkills(workspaceId = workspaceId),
                    driver.plugins.watchList(workspaceId = workspaceId),
                ) { workers, skills, memories ->
                    PluginsUiState(
                        workspaceId = workspaceId,
                        workers = workers.answer?.items?.map(WorkerNode::shown),
                        skills = skills.answer?.items?.map(Skill::shown) ?: emptyList(),
                        memories = memories.answer?.items?.map(MemoryItem::shown) ?: emptyList(),
                        problem = workers.problem ?: skills.problem ?: memories.problem,
                    )
                }
            }.collect { next -> mutable.value = next }
        }
    }

    fun toggleSkill(slug: String, enabled: Boolean) {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty()) return
        viewModelScope.launch {
            try {
                driver.plugins.toggleSkill(workspaceId = workspaceId, slug = slug, enabled = enabled)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }
}

private fun WorkerNode.shown() = WorkerItem(id = id, name = name, platform = platform, status = status, runtimes = capabilities.count { it.available })
private fun Skill.shown() = SkillItem(slug = slug, enabled = enabled)
private fun MemoryItem.shown() = MemoryEntry(id = id, content = content, kind = kind)
