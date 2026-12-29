package app.foundation.feature.home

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
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.reasonText
import app.foundation.feature.home.resources.Res
import app.foundation.feature.home.resources.home_allow
import app.foundation.feature.home.resources.home_approvals
import app.foundation.feature.home.resources.home_crew
import app.foundation.feature.home.resources.home_deny
import app.foundation.feature.home.resources.home_empty_text
import app.foundation.feature.home.resources.home_empty_title
import app.foundation.feature.home.resources.home_open_crew
import app.foundation.feature.home.resources.home_open_projects
import app.foundation.feature.home.resources.home_projects
import app.foundation.feature.home.resources.home_title
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

@Composable
fun HomeRoute(onOpenProjects: () -> Unit, onOpenCrew: () -> Unit) {
    val model = koinViewModel<HomeViewModel>()
    val state by model.state.collectAsStateWithLifecycle()
    HomeScreen(
        state = state,
        onResolve = model::resolveApproval,
        onOpenProjects = onOpenProjects,
        onOpenCrew = onOpenCrew,
    )
}

@Composable
fun HomeScreen(
    state: HomeUiState,
    onResolve: (ApprovalItem, Boolean) -> Unit,
    onOpenProjects: () -> Unit,
    onOpenCrew: () -> Unit,
) {
    UiScreen(title = stringResource(Res.string.home_title)) {
        val approvals = state.approvals
        if (approvals == null && state.problem == null) {
            UiPage {
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
                UiSkeleton(Modifier.fillMaxWidth().height(96.dp))
            }
        } else {
            UiPage(gap = 16.dp) {
                state.problem?.let { UiNotice(reasonText(it)) }
                UiCard {
                    UiRow(
                        title = stringResource(Res.string.home_projects),
                        icon = Icons.Folder,
                        onClick = onOpenProjects,
                        end = { UiBadge(state.projectCount.toString()) },
                    )
                    UiRow(
                        title = stringResource(Res.string.home_crew),
                        icon = Icons.Users,
                        onClick = onOpenCrew,
                        end = { UiBadge(state.crewCount.toString()) },
                    )
                }
                if (approvals.isNullOrEmpty()) {
                    UiCard(title = stringResource(Res.string.home_empty_title)) {
                        UiRow(title = stringResource(Res.string.home_empty_text), icon = Icons.Check)
                        UiActions {
                            UiButton(stringResource(Res.string.home_open_projects), onOpenProjects)
                            UiButton(stringResource(Res.string.home_open_crew), onOpenCrew, kind = ButtonKind.Secondary)
                        }
                    }
                } else {
                    UiCard(title = stringResource(Res.string.home_approvals)) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            approvals.forEach { item ->
                                UiRow(
                                    title = item.toolName,
                                    detail = item.summary,
                                    detailTone = Tone.Warn,
                                    icon = Icons.Alert,
                                )
                                UiActions {
                                    UiButton(stringResource(Res.string.home_allow), { onResolve(item, true) })
                                    UiButton(stringResource(Res.string.home_deny), { onResolve(item, false) }, kind = ButtonKind.Secondary)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
