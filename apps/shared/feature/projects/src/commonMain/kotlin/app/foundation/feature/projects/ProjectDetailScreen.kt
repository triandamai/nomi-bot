package app.foundation.feature.projects

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.Icons
import app.foundation.designsystem.Tone
import app.foundation.designsystem.UiBadge
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiField
import app.foundation.designsystem.UiIconButton
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.reasonText
import app.foundation.feature.projects.resources.Res
import app.foundation.feature.projects.resources.projects_add_task
import app.foundation.feature.projects.resources.projects_assign_hint
import app.foundation.feature.projects.resources.projects_assign_work
import app.foundation.feature.projects.resources.projects_delete
import app.foundation.feature.projects.resources.projects_files
import app.foundation.feature.projects.resources.projects_task_title
import app.foundation.feature.projects.resources.projects_tasks
import app.foundation.files.AddFilesButton
import app.foundation.files.FileList
import app.foundation.files.FilesToast
import app.foundation.files.FilesViewModel
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel
import org.koin.core.parameter.parametersOf

@Composable
fun ProjectDetailRoute(
    projectId: String,
    onDelete: () -> Unit,
    onBack: (() -> Unit)?,
) {
    val model = koinViewModel<ProjectDetailViewModel> { parametersOf(projectId) }
    val files = koinViewModel<FilesViewModel>(key = "project-files-$projectId") { parametersOf("projects", projectId) }
    val state by model.state.collectAsStateWithLifecycle()
    ProjectDetailScreen(
        state = state,
        files = files,
        onAddTask = model::addTask,
        onToggleTask = model::toggleTask,
        onAssignWork = model::assignWork,
        onDelete = onDelete,
        onBack = onBack,
    )
}

@Composable
fun ProjectDetailScreen(
    state: ProjectDetailUiState,
    files: FilesViewModel? = null,
    onAddTask: (String) -> Unit,
    onToggleTask: (TaskItem) -> Unit,
    onAssignWork: (String) -> Unit,
    onDelete: () -> Unit,
    onBack: (() -> Unit)?,
) {
    var taskTitle by remember { mutableStateOf("") }
    var instruction by remember { mutableStateOf("") }

    UiScreen(
        title = state.name.ifBlank { stringResource(Res.string.projects_tasks) },
        onBack = onBack,
        actions = {
            if (files != null) AddFilesButton(files)
            UiIconButton(Icons.Trash, stringResource(Res.string.projects_delete), onDelete)
        },
    ) {
        UiPage(gap = 16.dp) {
            state.problem?.let { UiNotice(reasonText(it)) }
            UiCard(title = stringResource(Res.string.projects_assign_work)) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    UiField(stringResource(Res.string.projects_assign_hint), instruction, { instruction = it })
                    UiButton(stringResource(Res.string.projects_assign_work), {
                        if (instruction.isNotBlank()) {
                            onAssignWork(instruction.trim())
                            instruction = ""
                        }
                    })
                }
            }
            UiCard(title = stringResource(Res.string.projects_tasks)) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    state.tasks.orEmpty().forEach { task ->
                        UiRow(
                            title = task.title,
                            icon = if (task.status == "succeeded") Icons.Check else Icons.Terminal,
                            onClick = { onToggleTask(task) },
                            end = { UiBadge(task.status, tone = if (task.status == "succeeded") Tone.Accent else Tone.Neutral) },
                        )
                    }
                    UiField(stringResource(Res.string.projects_task_title), taskTitle, { taskTitle = it })
                    UiButton(
                        stringResource(Res.string.projects_add_task),
                        {
                            if (taskTitle.isNotBlank()) {
                                onAddTask(taskTitle.trim())
                                taskTitle = ""
                            }
                        },
                        kind = ButtonKind.Secondary,
                    )
                }
            }
            if (files != null) {
                UiCard(title = stringResource(Res.string.projects_files)) {
                    FileList(files)
                }
            }
        }
        if (files != null) FilesToast(files)
    }
}
