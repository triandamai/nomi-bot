@file:OptIn(ExperimentalUuidApi::class)

package app.foundation.feature.projects

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.tasks.Task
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

data class TaskItem(val id: String, val title: String, val status: String, val version: Long)

data class ProjectDetailUiState(
    val workspaceId: String = "",
    val projectId: String = "",
    val name: String = "",
    val description: String = "",
    val tasks: List<TaskItem>? = null,
    val problem: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class ProjectDetailViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
    private val projectId: String,
) : ViewModel() {
    private val mutable = MutableStateFlow(ProjectDetailUiState(projectId = projectId))
    val state: StateFlow<ProjectDetailUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                combine(
                    driver.projects.watchGet(workspaceId = workspaceId, ids = listOf(projectId)),
                    driver.tasks.watchList(workspaceId = workspaceId, projectId = projectId),
                ) { projectList, tasksList ->
                    val project = projectList.answer?.items?.firstOrNull()
                    ProjectDetailUiState(
                        workspaceId = workspaceId,
                        projectId = projectId,
                        name = project?.name ?: "",
                        description = project?.description ?: "",
                        tasks = tasksList.answer?.items?.map(Task::shown),
                        problem = projectList.problem ?: tasksList.problem,
                    )
                }
            }.collect { next -> mutable.value = next }
        }
    }

    fun addTask(title: String) {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty() || title.isBlank()) return
        viewModelScope.launch {
            try {
                driver.tasks.create(
                    id = Uuid.generateV7().toString(),
                    workspaceId = workspaceId,
                    projectId = projectId,
                    title = title,
                    description = "",
                    priority = "normal",
                )
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }

    fun toggleTask(task: TaskItem) {
        val next = if (task.status == "succeeded") "pending" else "succeeded"
        viewModelScope.launch {
            try {
                driver.tasks.update(id = task.id, baseVersion = task.version, status = next)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }

    fun assignWork(instruction: String) {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty() || instruction.isBlank()) return
        viewModelScope.launch {
            try {
                driver.projects.assignWork(workspaceId = workspaceId, projectId = projectId, instruction = instruction)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }
}

private fun Task.shown() = TaskItem(id = id, title = title, status = status, version = version)
