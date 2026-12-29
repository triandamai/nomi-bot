// A first screen in the apps: a list with every state. What it looks like from there is up to you.

const RESOURCES = (none) => `<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="title">${none.title}</string>
    <string name="none">${none.text}</string>
</resources>
`;

export function composeFiles(feature) {
  const { name, item, service, words } = feature;
  const folder = `apps/shared/feature/${name}`;
  const code = `kotlin/app/foundation/feature/${name}`;
  const texts = `${folder}/src/commonMain/composeResources`;
  return {
    [`${folder}/build.gradle.kts`]: `plugins {
    alias(libs.plugins.foundation.feature)
}
`,
    [`${texts}/values/strings.xml`]: RESOURCES({ title: words, text: `No ${words.toLowerCase()} yet` }),
    [`${texts}/values-id/strings.xml`]: RESOURCES({ title: words, text: 'Belum ada isinya' }),
    [`${folder}/src/commonMain/${code}/${service}ViewModel.kt`]: viewModel({ ...feature, ...titled(feature) }),
    [`${folder}/src/commonMain/${code}/${service}Screen.kt`]: screen(feature),
    [`${folder}/src/commonMain/${code}/${service}Places.kt`]: places(feature),
    [`${folder}/src/commonMain/${code}/${service}Module.kt`]: module(feature),
    [`${folder}/src/desktopTest/${code}/${service}ScreenTest.kt`]: test({ name, item, service, words, ...titled(feature) }),
  };
}

/** What a record is called in a list. */
function titled({ fields, words }) {
  const texts = fields.filter((field) => field.type === 'text');
  const field = texts.find((text) => !text.optional) ?? texts[0];
  if (!field) return { titleType: '', from: '', title: 'stringResource(Res.string.title)', row: '', given: '', shown: words };
  return {
    titleType: `, val title: String${field.optional ? '?' : ''}`,
    from: `, it.${field.name}`,
    row: ' row ->',
    title: field.optional ? 'row.title ?: stringResource(Res.string.title)' : 'row.title',
    given: `, ${field.name} = "First"`,
    shown: 'First',
  };
}

const viewModel = ({ name, camel, item, service, titleType, from }) => `package app.foundation.feature.${name}

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn

/** One in the list. */
data class ${item}Row(val id: String${titleType})

data class ${service}UiState(
    /** Null while loading. */
    val rows: List<${item}Row>? = null,
    /** The key of what went wrong. */
    val problem: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class ${service}ViewModel(private val driver: Driver, workspace: CurrentWorkspace) : ViewModel() {
    private val attempts = MutableStateFlow(0)

    val state: StateFlow<${service}UiState> = combine(workspace.current, attempts) { workspace, _ -> workspace?.id }
        .flatMapLatest { workspaceId -> if (workspaceId == null) flowOf(${service}UiState()) else read(workspaceId) }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), ${service}UiState())

    fun tryAgain() {
        attempts.value++
    }

    private fun read(workspaceId: String): Flow<${service}UiState> =
        driver.${camel}.watchList(workspaceId = workspaceId).map { report ->
            ${service}UiState(report.answer?.items?.map { ${item}Row(it.id${from}) }, report.problem)
        }
}
`;

const places = ({ name, camel, service }) => `package app.foundation.feature.${name}

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object ${service}Place : NavKey

/** So that they can be saved. */
fun PolymorphicModuleBuilder<NavKey>.${camel}Places() {
    subclass(${service}Place::class)
}

fun EntryProviderScope<NavKey>.${camel}Entries() {
    entry<${service}Place> { ${service}Route() }
}
`;

const module = ({ name, camel, service }) => `package app.foundation.feature.${name}

import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun ${camel}Module() = module {
    viewModelOf(::${service}ViewModel)
}
`;

const screen = (feature) => `package app.foundation.feature.${feature.name}

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.Icons
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiDivider
import app.foundation.designsystem.UiEmpty
import app.foundation.designsystem.UiRow
import app.foundation.designsystem.UiScreen
import app.foundation.designsystem.UiSkeleton
import app.foundation.designsystem.reasonText
import app.foundation.designsystem.resources.Res as Shared
import app.foundation.designsystem.resources.try_again
import app.foundation.feature.${feature.name}.resources.*
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

@Composable
fun ${feature.service}Route(viewModel: ${feature.service}ViewModel = koinViewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    ${feature.service}Screen(state, viewModel::tryAgain)
}

@Composable
fun ${feature.service}Screen(state: ${feature.service}UiState, onTryAgain: () -> Unit) {
    UiScreen(stringResource(Res.string.title)) {
        val rows = state.rows
        val problem = state.problem
        when {
            problem != null -> UiEmpty(Icons.Alert, reasonText(problem), null) {
                UiButton(stringResource(Shared.string.try_again), onTryAgain, kind = ButtonKind.Secondary)
            }
            rows == null -> Loading()
            rows.isEmpty() -> UiEmpty(Icons.Folder, stringResource(Res.string.none), null)
            else -> LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom).asPaddingValues(),
            ) {
                items(rows, { it.id }) {${titled(feature).row}
                    Column(Modifier.animateItem()) {
                        UiRow(${titled(feature).title})
                        UiDivider()
                    }
                }
            }
        }
    }
}

@Composable
private fun Loading() {
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        repeat(5) { UiSkeleton(Modifier.fillMaxWidth().height(40.dp)) }
    }
}
`;

const test = ({ name, item, service, words, given, shown }) => `@file:OptIn(ExperimentalTestApi::class)

package app.foundation.feature.${name}

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Refused
import app.foundation.proto.${name}.${item}
import app.foundation.proto.${name}.${item}List
import app.foundation.proto.${name}.List${service}
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.workspaces.ListRequest
import app.foundation.proto.workspaces.Workspace
import app.foundation.proto.workspaces.WorkspaceList
import app.foundation.testing.FakeServer
import app.foundation.testing.pictures
import app.foundation.testing.screenTest
import kotlin.test.Test

class ${service}ScreenTest {
    private var items = listOf(${item}(id = "1"${given}, workspace_id = "w"))
    private val server = FakeServer().apply {
        on<ListRequest>("workspaces/List") { WorkspaceList(listOf(Workspace(id = "w", personal = true))) }
        on<List${service}>("${name}/List") { ${item}List(items) }
        status(SyncStatus(signed_in = true, online = true))
    }

    @Composable
    private fun Screen() {
        val scope = rememberCoroutineScope()
        ${service}Route(remember { ${service}ViewModel(server.driver, CurrentWorkspace(server.driver, scope)) })
    }

    @Test
    fun \`a change shows by itself\`() = screenTest(screen = { Screen() }) {
        onAllNodesWithText("${shown}").assertCountEquals(${shown === words ? 2 : 1})
        items = emptyList()
        server.changed()
        onNodeWithText("No ${words.toLowerCase()} yet").assertIsDisplayed()
    }

    @Test
    fun \`a failed list can be tried again\`() {
        server.on<List${service}>("${name}/List") { throw Refused("storage") }
        screenTest(screen = { Screen() }) {
            server.on<List${service}>("${name}/List") { ${item}List(emptyList()) }
            onNodeWithText("Try again").performClick()
            onNodeWithText("No ${words.toLowerCase()} yet").assertIsDisplayed()
        }
    }

    @Test
    fun \`pictures\`() {
        pictures("${name}", screen = { Screen() })
        items = emptyList()
        pictures("${name}-empty", language = "id", screen = { Screen() })
    }
}
`;
