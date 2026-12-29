package app.foundation.feature.scout

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.Icons
import app.foundation.designsystem.UiActions
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiEmpty
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.reasonText
import app.foundation.feature.scout.resources.Res
import app.foundation.feature.scout.resources.scout_dismiss
import app.foundation.feature.scout.resources.scout_done
import app.foundation.feature.scout.resources.scout_empty_text
import app.foundation.feature.scout.resources.scout_empty_title
import app.foundation.feature.scout.resources.scout_follow_ups
import app.foundation.feature.scout.resources.scout_routines
import app.foundation.feature.scout.resources.scout_run
import app.foundation.feature.scout.resources.scout_title
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

@Composable
fun ScoutRoute() {
    val model = koinViewModel<ScoutViewModel>()
    val state by model.state.collectAsStateWithLifecycle()
    ScoutScreen(state = state, onAct = model::act, onRunRoutine = model::runRoutine)
}

@Composable
fun ScoutScreen(
    state: ScoutUiState,
    onAct: (String, String) -> Unit,
    onRunRoutine: (String) -> Unit,
) {
    UiScreen(title = stringResource(Res.string.scout_title)) {
        val followUps = state.followUps
        when {
            followUps == null && state.problem == null -> UiPage {
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
            }
            followUps.isNullOrEmpty() && state.routines.isEmpty() && state.problem == null -> UiEmpty(
                icon = Icons.Check,
                title = stringResource(Res.string.scout_empty_title),
                text = stringResource(Res.string.scout_empty_text),
            )
            else -> UiPage(gap = 16.dp) {
                state.problem?.let { UiNotice(reasonText(it)) }
                if (!followUps.isNullOrEmpty()) {
                    UiCard(title = stringResource(Res.string.scout_follow_ups)) {
                        followUps.forEach { item ->
                            UiRow(title = item.title, detail = item.detail)
                            UiActions {
                                UiButton(stringResource(Res.string.scout_done), { onAct(item.id, "done") })
                                UiButton(stringResource(Res.string.scout_dismiss), { onAct(item.id, "dismiss") }, kind = ButtonKind.Secondary)
                            }
                        }
                    }
                }
                if (state.routines.isNotEmpty()) {
                    UiCard(title = stringResource(Res.string.scout_routines)) {
                        state.routines.forEach { routine ->
                            UiRow(
                                title = routine.name,
                                detail = routine.schedule,
                                end = {
                                    UiButton(stringResource(Res.string.scout_run), { onRunRoutine(routine.id) }, kind = ButtonKind.Secondary)
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}
