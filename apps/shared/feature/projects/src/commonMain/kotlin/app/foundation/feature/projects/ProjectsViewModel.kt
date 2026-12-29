@file:OptIn(ExperimentalUuidApi::class)

package app.foundation.feature.projects

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.projects.Project
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class ProjectItem(val id: String, val name: String, val description: String, val status: String)

data class ProjectsUiState(
    val workspaceId: String = "",
    val projects: List<ProjectItem>? = null,
    val problem: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class ProjectsViewModel(
    private val driver: Driver,
    currentWorkspace: CurrentWorkspace,
) : ViewModel() {
    private val mutable = MutableStateFlow(ProjectsUiState())
    val state: StateFlow<ProjectsUiState> = mutable.asStateFlow()

    init {
        viewModelScope.launch {
            currentWorkspace.current.map { it?.id }.filterNotNull().distinctUntilChanged().flatMapLatest { workspaceId ->
                driver.projects.watchList(workspaceId = workspaceId).also {
                    mutable.update { prev -> prev.copy(workspaceId = workspaceId) }
                }
            }.collect { report ->
                mutable.update {
                    it.copy(
                        projects = report.answer?.items?.map(Project::shown),
                        problem = report.problem,
                    )
                }
            }
        }
    }

    fun create(name: String, onCreated: (String) -> Unit) {
        val workspaceId = mutable.value.workspaceId
        if (workspaceId.isEmpty()) return
        val id = Uuid.generateV7().toString()
        viewModelScope.launch {
            try {
                driver.projects.create(id = id, workspaceId = workspaceId, name = name, description = "")
                onCreated(id)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }

    fun delete(id: String) {
        viewModelScope.launch {
            try {
                driver.projects.delete(id = id)
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key) }
            }
        }
    }
}

private fun Project.shown() = ProjectItem(id = id, name = name, description = description, status = status)
