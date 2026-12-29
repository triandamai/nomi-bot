package app.foundation.feature.projects

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.Icons
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiDialog
import app.foundation.designsystem.UiEmpty
import app.foundation.designsystem.UiField
import app.foundation.designsystem.UiIconButton
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.reasonText
import app.foundation.feature.projects.resources.Res
import app.foundation.feature.projects.resources.projects_create
import app.foundation.feature.projects.resources.projects_empty_text
import app.foundation.feature.projects.resources.projects_empty_title
import app.foundation.feature.projects.resources.projects_name
import app.foundation.feature.projects.resources.projects_new
import app.foundation.feature.projects.resources.projects_title
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

@Composable
fun ProjectsRoute(
    model: ProjectsViewModel,
    onOpen: (String) -> Unit,
    openId: String?,
) {
    val state by model.state.collectAsStateWithLifecycle()
    ProjectsScreen(
        state = state,
        openId = openId,
        onOpen = onOpen,
        onCreate = { name -> model.create(name, onOpen) },
    )
}

@Composable
fun ProjectsScreen(
    state: ProjectsUiState,
    openId: String?,
    onOpen: (String) -> Unit,
    onCreate: (String) -> Unit,
) {
    var dialogOpen by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }

    UiScreen(
        title = stringResource(Res.string.projects_title),
        actions = {
            UiIconButton(Icons.Plus, stringResource(Res.string.projects_new), onClick = { dialogOpen = true })
        },
    ) {
        val projects = state.projects
        when {
            projects == null && state.problem == null -> UiPage {
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
            }
            projects.isNullOrEmpty() && state.problem == null -> UiEmpty(
                icon = Icons.Folder,
                title = stringResource(Res.string.projects_empty_title),
                text = stringResource(Res.string.projects_empty_text),
            ) {
                UiButton(stringResource(Res.string.projects_new), { dialogOpen = true })
            }
            else -> UiPage(gap = 16.dp) {
                state.problem?.let { UiNotice(reasonText(it)) }
                UiCard {
                    projects.orEmpty().forEach { project ->
                        UiRow(
                            title = project.name,
                            detail = project.description.ifBlank { null },
                            icon = Icons.Folder,
                            chosen = project.id == openId,
                            onClick = { onOpen(project.id) },
                        )
                    }
                }
            }
        }
    }

    if (dialogOpen) {
        UiDialog(
            title = stringResource(Res.string.projects_new),
            onClose = { dialogOpen = false },
            actions = {
                UiButton(stringResource(Res.string.projects_create), {
                    if (name.isNotBlank()) {
                        onCreate(name.trim())
                        name = ""
                        dialogOpen = false
                    }
                })
            },
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                UiField(stringResource(Res.string.projects_name), name, { name = it })
            }
        }
    }
}

@Composable
fun NoProjectScreen() {
    UiEmpty(
        icon = Icons.Folder,
        title = stringResource(Res.string.projects_title),
        text = stringResource(Res.string.projects_empty_text),
    )
}
