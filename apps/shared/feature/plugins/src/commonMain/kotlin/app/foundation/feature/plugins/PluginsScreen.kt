package app.foundation.feature.plugins

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.Icons
import app.foundation.designsystem.Tone
import app.foundation.designsystem.UiBadge
import app.foundation.designsystem.UiCard
import app.foundation.designsystem.UiEmpty
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.UiSwitch
import app.foundation.designsystem.reasonText
import app.foundation.feature.plugins.resources.Res
import app.foundation.feature.plugins.resources.plugins_empty_text
import app.foundation.feature.plugins.resources.plugins_empty_title
import app.foundation.feature.plugins.resources.plugins_memory
import app.foundation.feature.plugins.resources.plugins_skills
import app.foundation.feature.plugins.resources.plugins_title
import app.foundation.feature.plugins.resources.plugins_workers
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

@Composable
fun PluginsRoute(onBack: () -> Unit) {
    val model = koinViewModel<PluginsViewModel>()
    val state by model.state.collectAsStateWithLifecycle()
    PluginsScreen(state = state, onToggleSkill = model::toggleSkill, onBack = onBack)
}

@Composable
fun PluginsScreen(
    state: PluginsUiState,
    onToggleSkill: (String, Boolean) -> Unit,
    onBack: () -> Unit,
) {
    UiScreen(title = stringResource(Res.string.plugins_title), onBack = onBack) {
        val workers = state.workers
        when {
            workers == null && state.problem == null -> UiPage {
                UiSkeleton(Modifier.fillMaxWidth().height(64.dp))
            }
            workers.isNullOrEmpty() && state.skills.isEmpty() && state.memories.isEmpty() && state.problem == null -> UiEmpty(
                icon = Icons.Computer,
                title = stringResource(Res.string.plugins_empty_title),
                text = stringResource(Res.string.plugins_empty_text),
            )
            else -> UiPage(gap = 16.dp) {
                state.problem?.let { UiNotice(reasonText(it)) }
                if (!workers.isNullOrEmpty()) {
                    UiCard(title = stringResource(Res.string.plugins_workers)) {
                        workers.forEach { worker ->
                            UiRow(
                                title = worker.name,
                                detail = "${worker.platform} · ${worker.runtimes}",
                                icon = Icons.Computer,
                                end = { UiBadge(worker.status, tone = if (worker.status == "online") Tone.Accent else Tone.Neutral) },
                            )
                        }
                    }
                }
                if (state.skills.isNotEmpty()) {
                    UiCard(title = stringResource(Res.string.plugins_skills)) {
                        state.skills.forEach { skill ->
                            UiRow(
                                title = skill.slug,
                                end = { UiSwitch(skill.enabled, { onToggleSkill(skill.slug, it) }, skill.slug) },
                            )
                        }
                    }
                }
                if (state.memories.isNotEmpty()) {
                    UiCard(title = stringResource(Res.string.plugins_memory)) {
                        state.memories.forEach { entry ->
                            UiRow(title = entry.content, detail = entry.kind)
                        }
                    }
                }
            }
        }
    }
}
