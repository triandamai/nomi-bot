@file:OptIn(ExperimentalTestApi::class)

package app.foundation.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.foundation.feature.crew.ChatPlace
import app.foundation.feature.crew.CrewPlace
import app.foundation.feature.home.HomePlace
import app.foundation.feature.plugins.PluginsPlace
import app.foundation.feature.projects.ProjectPlace
import app.foundation.feature.projects.ProjectsPlace
import app.foundation.feature.scout.ScoutPlace
import app.foundation.feature.settings.MembersPlace
import app.foundation.feature.settings.SettingsPlace
import app.foundation.navigation.Navigator
import app.foundation.navigation.rememberNavigator
import app.foundation.proto.agents.Agent
import app.foundation.proto.agents.AgentList
import app.foundation.proto.agents.ListAgents
import app.foundation.proto.approvals.ApprovalList
import app.foundation.proto.approvals.ApprovalRequest
import app.foundation.proto.approvals.ListApprovals
import app.foundation.proto.channels.Channel
import app.foundation.proto.channels.ChannelList
import app.foundation.proto.channels.ListChannels
import app.foundation.proto.chat_drafts.ChatDraft
import app.foundation.proto.chat_drafts.GetChatDraft
import app.foundation.proto.messages.ChatMessage
import app.foundation.proto.messages.ListMessages
import app.foundation.proto.messages.MessageList
import app.foundation.proto.plugins.ListMemories
import app.foundation.proto.plugins.MemoryList
import app.foundation.proto.plugins.SkillList
import app.foundation.proto.plugins.WorkspaceQuery
import app.foundation.proto.projects.ListProjects
import app.foundation.proto.projects.Project
import app.foundation.proto.projects.ProjectList
import app.foundation.proto.runtimes.ListWorkersRequest
import app.foundation.proto.runtimes.WorkerList
import app.foundation.proto.scout.FollowUpList
import app.foundation.proto.scout.ListFollowUps
import app.foundation.proto.scout.ListRoutinesRequest
import app.foundation.proto.scout.RoutineList
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.tasks.ListTasks
import app.foundation.proto.tasks.TaskList
import app.foundation.proto.workspaces.ListRequest
import app.foundation.proto.workspaces.Workspace
import app.foundation.proto.workspaces.WorkspaceList
import app.foundation.testing.FakeServer
import app.foundation.testing.FakeTransfers
import app.foundation.testing.Size
import app.foundation.testing.screenTest
import app.foundation.testing.seen
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotSame

class AppTest {
    private fun server() = FakeServer().apply {
        val projects = listOf(
            Project(id = "p1", workspace_id = "w", name = "Launch Plan", description = "Ship v1", status = "active", version = 1),
            Project(id = "p2", workspace_id = "w", name = "Mobile Polish", description = "Android and iOS", status = "active", version = 1),
        )
        val agents = listOf(
            Agent(id = "a1", workspace_id = "w", name = "Aria", title = "Lead", phase = "idle", version = 1),
        )
        val channels = listOf(
            Channel(id = "c1", workspace_id = "w", name = "general", topic = "Daily updates", version = 1),
        )
        val approvals = listOf(
            ApprovalRequest(
                id = "ap1",
                workspace_id = "w",
                agent_id = "a1",
                conversation_id = "a1",
                thread_id = "main",
                tool_name = "write_file",
                summary = "Update README.md",
                status = "pending",
                version = 1,
            ),
        )
        val messages = listOf(
            ChatMessage(id = "m1", workspace_id = "w", conversation_id = "a1", thread_id = "main", role = "assistant", sender_name = "Aria", text = "Ready to help", version = 1),
        )
        on<ListRequest>("workspaces/List") { WorkspaceList(listOf(Workspace(id = "w", name = "Ayu", personal = true))) }
        on<ListProjects>("projects/List") { ProjectList(projects) }
        on<ListTasks>("tasks/List") { TaskList() }
        on<ListAgents>("agents/List") { AgentList(agents) }
        on<ListChannels>("channels/List") { ChannelList(channels) }
        on<ListApprovals>("approvals/List") { ApprovalList(approvals) }
        on<ListMessages>("messages/List") { MessageList(messages) }
        on<GetChatDraft>("chat_drafts/Get") { ChatDraft(conversation_id = it.conversation_id, thread_id = it.thread_id) }
        on<ListFollowUps>("scout/List") { FollowUpList() }
        on<ListRoutinesRequest>("scout/ListRoutines") { RoutineList() }
        on<ListMemories>("plugins/List") { MemoryList() }
        on<WorkspaceQuery>("plugins/ListSkills") { SkillList() }
        on<ListWorkersRequest>("runtimes/ListWorkers") { WorkerList() }
        FakeTransfers(this)
        status(SyncStatus(signed_in = true, online = true))
    }

    private fun ComposeUiTest.tab(name: String) = onNode(isSelectable() and hasText(name))

    @Test
    fun `home shows approvals and navigates across main tabs`() {
        val server = server()
        screenTest(Size.Phone, screen = { App(server.driver) }) {
            seen("write_file").assertIsDisplayed()
            tab("Projects").performClick()
            seen("Launch Plan").performClick()
            onNodeWithText("Mobile Polish").assertDoesNotExist()
            onNodeWithContentDescription("Back").performClick()
            seen("Mobile Polish").assertIsDisplayed()
            tab("Crew").performClick()
            seen("Aria").performClick()
            seen("Ready to help").assertIsDisplayed()
            onNodeWithContentDescription("Back").performClick()
            tab("Scout").performClick()
            tab("Settings").performClick()
            seen("Plugins").performClick()
            onNodeWithContentDescription("Back").performClick()
            seen("Plugins").assertIsDisplayed()
        }
    }

    @Test
    fun `on a wide screen a project opens beside the list`() {
        val server = server()
        screenTest(Size.Desktop, screen = { App(server.driver) }) {
            tab("Projects").performClick()
            seen("Launch Plan").performClick()
            seen("Mobile Polish").assertIsDisplayed()
            onNodeWithContentDescription("Back").assertDoesNotExist()
        }
    }

    @Test
    fun `signing out leaves nothing behind for the next person`() {
        val server = server()
        screenTest(Size.Phone, screen = { App(server.driver) }) {
            tab("Projects").performClick()
            seen("Launch Plan").performClick()
            server.status(SyncStatus())
            seen("Forgot your password?").assertIsDisplayed()
            server.status(SyncStatus(signed_in = true, online = true))
            seen("write_file").assertIsDisplayed()
        }
    }

    @Test
    fun `changing the language stays in settings`() {
        val server = server()
        screenTest(Size.Phone, screen = { App(server.driver) }) {
            seen("write_file")
            tab("Settings").performClick()
            onNodeWithText("Indonesia").performClick()
            seen("Tampilan").assertIsDisplayed()
        }
    }

    @Test
    fun `the place in the app survives being saved`() {
        lateinit var navigator: Navigator
        var shown by mutableStateOf(true)
        screenTest(screen = {
            rememberSaveableStateHolder().let {
                if (shown) it.SaveableStateProvider("app") { navigator = rememberNavigator(HomePlace, places) }
            }
        }) {
            val destinations = listOf(
                MembersPlace("w1"),
                PluginsPlace,
                ProjectPlace("p1"),
                ChatPlace("a1", "main", "Aria"),
                ProjectsPlace,
                CrewPlace,
                ScoutPlace,
            )
            for (open in destinations) {
                navigator.tab(SettingsPlace)
                navigator.open(open)
                val before = navigator
                shown = false
                waitForIdle()
                shown = true
                waitForIdle()
                assertNotSame(before, navigator)
                assertEquals(listOf(SettingsPlace, open), navigator.places.toList())
            }
        }
    }
}
