@file:OptIn(ExperimentalTestApi::class)

package app.foundation.feature.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.ThemeChoice
import app.foundation.designsystem.UiTheme
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Refused
import app.foundation.proto.accounts.Device
import app.foundation.proto.accounts.DeviceList
import app.foundation.proto.accounts.Done
import app.foundation.proto.accounts.ListDevicesRequest
import app.foundation.proto.accounts.MeRequest
import app.foundation.proto.accounts.SignOutDeviceRequest
import app.foundation.proto.accounts.SignOutRequest
import app.foundation.proto.accounts.UpdateMeRequest
import app.foundation.proto.accounts.User
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.workspaces.AcceptInvitationRequest
import app.foundation.proto.workspaces.ChangeRoleRequest
import app.foundation.proto.workspaces.CreateRequest
import app.foundation.proto.workspaces.Invitation
import app.foundation.proto.workspaces.InvitationList
import app.foundation.proto.workspaces.InviteRequest
import app.foundation.proto.workspaces.LeaveRequest
import app.foundation.proto.workspaces.ListRequest
import app.foundation.proto.workspaces.Member
import app.foundation.proto.workspaces.MemberList
import app.foundation.proto.workspaces.MembersRequest
import app.foundation.proto.workspaces.MyInvitationsRequest
import app.foundation.proto.workspaces.RemoveMemberRequest
import app.foundation.proto.workspaces.Role
import app.foundation.proto.workspaces.Workspace
import app.foundation.proto.workspaces.WorkspaceList
import app.foundation.testing.FakeServer
import app.foundation.testing.pictures
import app.foundation.testing.screenTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

private class World(var role: Role = Role.ROLE_OWNER) {
    val server = FakeServer()
    var name = "Ayu Lestari"
    val devices = mutableListOf(
        Device(id = "b", name = "Pixel 10", platform = "android"),
        Device(id = "a", name = "Ayu's MacBook", platform = "macos", current = true),
    )
    val workspaces = mutableListOf(
        Workspace(id = "me", name = "Ayu Lestari", personal = true, role = Role.ROLE_OWNER),
        Workspace(id = "shop", name = "Corner shop", role = role),
    )
    val invitations = mutableListOf(Invitation(id = "i", workspace_name = "Book club"))
    val members = mutableListOf(
        Member("1", "Ayu Lestari", "ayu@example.com", role),
        Member("2", "Budi Santoso", "budi.santoso@example.com", Role.ROLE_MEMBER),
    )

    init {
        server.status(SyncStatus(signed_in = true, online = true))
        server.on<ListRequest>("workspaces/List") { WorkspaceList(workspaces.toList()) }
        server.on<MeRequest>("accounts/Me") { User(id = "1", email = "ayu@example.com", name = name) }
        server.on<UpdateMeRequest>("accounts/UpdateMe") {
            if (it.name.isNullOrBlank()) throw Refused("name_required", mapOf("field" to "name"))
            name = it.name!!
            User(id = "1", email = "ayu@example.com", name = name)
        }
        server.on<ListDevicesRequest>("accounts/ListDevices") { DeviceList(devices.toList()) }
        server.on<SignOutDeviceRequest>("accounts/SignOutDevice") { asked -> devices.removeAll { it.id == asked.id }; Done() }
        server.on<SignOutRequest>("accounts/SignOut") { Done() }
        server.on<MyInvitationsRequest>("workspaces/MyInvitations") { InvitationList(invitations.toList()) }
        server.on<AcceptInvitationRequest>("workspaces/AcceptInvitation") { invitations.clear(); add(Workspace(id = "club", name = "Book club")) }
        server.on<CreateRequest>("workspaces/Create") { add(Workspace(id = "new", name = it.name, role = Role.ROLE_OWNER)) }
        server.on<MembersRequest>("workspaces/Members") { MemberList(members.toList(), listOf(Invitation(id = "x", email = "citra@example.com"))) }
        server.on<RemoveMemberRequest>("workspaces/RemoveMember") { asked -> members.removeAll { it.user_id == asked.user_id }; WorkspaceDone() }
        server.on<ChangeRoleRequest>("workspaces/ChangeRole") { WorkspaceDone() }
        server.on<LeaveRequest>("workspaces/Leave") { throw Refused("last_owner") }
        server.on<InviteRequest>("workspaces/Invite") { throw Refused("already_member") }
    }

    private fun add(workspace: Workspace) = workspace.also {
        workspaces += it
        server.changed()
    }
}

private typealias WorkspaceDone = app.foundation.proto.workspaces.Done

@Composable
private fun Settings(world: World, onMembers: (String) -> Unit = {}) {
    val scope = rememberCoroutineScope()
    val model = remember { SettingsViewModel(world.server.driver, CurrentWorkspace(world.server.driver, scope), Appearance(world.server.driver.preferences)) }
    SettingsRoute(onMembers, model)
}

@Composable
private fun Members(world: World, onBack: () -> Unit = {}) {
    val scope = rememberCoroutineScope()
    MembersRoute("shop", onBack, remember { MembersViewModel(world.server.driver, CurrentWorkspace(world.server.driver, scope), "shop") })
}

class SettingsTest {
    private val world = World()

    private fun ComposeUiTest.press(text: String) {
        val nodes = onAllNodes(hasClickAction() and hasText(text))
        nodes[nodes.fetchSemanticsNodes().lastIndex].performClick()
    }

    @Test
    fun `changes the name, and says what is wrong with it`() = screenTest(screen = { Settings(world) }) {
        onNodeWithText("ayu@example.com").performClick()
        onNode(hasSetTextAction()).performTextInput("Dewi ")
        press("Save")
        waitForIdle()
        assertTrue("Dewi" in world.name)
        onNode(hasSetTextAction()).assertDoesNotExist()
        world.name = ""
        world.server.on<UpdateMeRequest>("accounts/UpdateMe") { throw Refused("name_too_long", mapOf("field" to "name")) }
        onNodeWithText("ayu@example.com").performClick()
        press("Save")
        onNodeWithText("Use a shorter name.").assertIsDisplayed()
    }

    @Test
    fun `what was wrong in a dialog is gone when it is closed`() = screenTest(screen = { Settings(world) }) {
        world.server.on<UpdateMeRequest>("accounts/UpdateMe") { throw Refused("name_too_long", mapOf("field" to "name")) }
        onNodeWithText("ayu@example.com").performClick()
        press("Save")
        onNodeWithText("Use a shorter name.").assertIsDisplayed()
        press("Cancel")
        onNodeWithText("Use a shorter name.").assertDoesNotExist()
    }

    @Test
    fun `what was wrong with leaving is gone when the question is closed`() = screenTest(screen = { Members(world) }) {
        press("Leave workspace")
        press("Leave")
        onNodeWithText("A workspace needs an owner. Make someone else the owner first.").assertIsDisplayed()
        press("Cancel")
        onNodeWithText("A workspace needs an owner. Make someone else the owner first.").assertDoesNotExist()
    }

    @Test
    fun `signs out another device`() = screenTest(screen = { Settings(world) }) {
        onNodeWithContentDescription("Sign out Pixel 10").performScrollTo().performClick()
        onNodeWithText("Pixel 10").assertDoesNotExist()
        onNodeWithText("This device", useUnmergedTree = true).assertExists()
    }

    @Test
    fun `asks before signing out, and warns about unsent changes`() {
        world.server.status(SyncStatus(signed_in = true, unsent = 2))
        screenTest(screen = { Settings(world) }) {
            onNodeWithText("Sign out").performScrollTo().performClick()
            assertTrue(world.server.asked<SignOutRequest>().isEmpty())
            onNodeWithText("Some changes haven't been sent yet. Signing out now loses them.").assertIsDisplayed()
            press("Sign out")
            waitForIdle()
            assertEquals(1, world.server.asked<SignOutRequest>().size)
        }
    }

    @Test
    fun `creates a workspace and goes there`() {
        var members: String? = null
        screenTest(screen = { Settings(world) { members = it } }) {
            onNodeWithText("Only you").performClick()
            press("New workspace")
            onNode(hasSetTextAction()).performTextInput("Garden")
            press("Create")
            onNodeWithText("Garden").assertIsDisplayed()
            onNodeWithText("Members").performClick()
            assertEquals("new", members)
        }
    }

    @Test
    fun `joins a workspace`() = screenTest(screen = { Settings(world) }) {
        press("Join")
        onNodeWithText("You're invited to Book club").assertDoesNotExist()
        onNodeWithText("Book club").assertIsDisplayed()
    }

    @Test
    fun `theme and language are remembered`() {
        val preferences = world.server.driver.preferences
        val appearance = Appearance(preferences)
        appearance.theme(ThemeChoice.Dark)
        appearance.language("id")
        assertEquals(ThemeChoice.Dark to "id", Appearance(preferences).let { it.theme.value to it.language.value })
        appearance.theme(ThemeChoice.System)
        appearance.language(null)
        assertEquals(ThemeChoice.System to null, Appearance(preferences).let { it.theme.value to it.language.value })
    }

    @Test
    fun `the language changes at once`() = screenTest(screen = {
        val scope = rememberCoroutineScope()
        val model = remember { SettingsViewModel(world.server.driver, CurrentWorkspace(world.server.driver, scope), Appearance(world.server.driver.preferences)) }
        val state by model.state.collectAsStateWithLifecycle()
        UiTheme(language = state.language ?: "en") { SettingsRoute({}, model) }
    }) {
        onNodeWithText("Indonesia").performScrollTo().performClick()
        onNodeWithText("Pengaturan").assertExists()
    }

    @Test
    fun `offline it still shows what this device knows`() {
        world.server.on<MeRequest>("accounts/Me") { throw Refused("offline") }
        screenTest(screen = { Settings(world) }) {
            onNodeWithText("You're offline. Check your connection and try again.").assertIsDisplayed()
            onNodeWithText("Only you").assertIsDisplayed()
        }
    }

    @Test
    fun `offline, what needs a connection says so`() {
        world.server.on<InviteRequest>("workspaces/Invite") { throw Refused("offline") }
        screenTest(screen = { Members(world) }) {
            onNodeWithContentDescription("Invite someone").performClick()
            onNode(hasSetTextAction()).performTextInput("dewi@example.com")
            press("Send invitation")
            onNodeWithText("You're offline. Check your connection and try again.").assertIsDisplayed()
        }
    }

    @Test
    fun `members appear when they are known again`() {
        world.server.on<MembersRequest>("workspaces/Members") { throw Refused("offline") }
        screenTest(screen = { Members(world) }) {
            onNodeWithText("You're offline. Check your connection and try again.").assertIsDisplayed()
            world.server.on<MembersRequest>("workspaces/Members") { MemberList(world.members.toList()) }
            world.server.changed()
            onNodeWithText("Budi Santoso").assertIsDisplayed()
            onNodeWithText("Try again").assertDoesNotExist()
        }
    }

    @Test
    fun `an owner removes someone after a question`() = screenTest(screen = { Members(world) }) {
        onNodeWithText("Budi Santoso").performClick()
        press("Remove")
        onNodeWithText("Remove Budi Santoso?").assertIsDisplayed()
        press("Remove")
        onNodeWithText("budi.santoso@example.com").assertDoesNotExist()
        onNodeWithText("Remove Budi Santoso?").assertDoesNotExist()
    }

    @Test
    fun `an owner makes someone else an owner`() = screenTest(screen = { Members(world) }) {
        onNodeWithText("Budi Santoso").performClick()
        press("Owner")
        press("Save")
        waitForIdle()
        assertEquals("2" to Role.ROLE_OWNER, world.server.asked<ChangeRoleRequest>().single().let { it.user_id to it.role })
        onNode(isDialog()).assertDoesNotExist()
    }

    @Test
    fun `an admin can't make owners, or change one`() {
        val world = World(Role.ROLE_ADMIN).apply { members += Member("3", "Citra", "citra.o@example.com", Role.ROLE_OWNER) }
        screenTest(screen = { Members(world) }) {
            onNode(hasClickAction() and hasText("Citra")).assertDoesNotExist()
            onNode(hasClickAction() and hasText("Ayu Lestari")).assertDoesNotExist()
            onNodeWithText("Budi Santoso").performClick()
            onNode(hasClickAction() and hasText("Admin")).assertIsDisplayed()
            onNode(hasClickAction() and hasText("Owner")).assertDoesNotExist()
        }
    }

    @Test
    fun `the last owner can't leave and is told what to do`() {
        var left = false
        screenTest(screen = { Members(world) { left = true } }) {
            press("Leave workspace")
            press("Leave")
            onNodeWithText("A workspace needs an owner. Make someone else the owner first.").assertIsDisplayed()
            assertTrue(!left)
        }
    }

    @Test
    fun `a member can't invite or remove`() = screenTest(screen = { Members(remember { World(Role.ROLE_MEMBER) }) }) {
        onNodeWithText("Budi Santoso").assertIsDisplayed()
        onNodeWithContentDescription("Invite someone").assertDoesNotExist()
        onNode(hasClickAction() and hasText("Budi Santoso")).assertDoesNotExist()
    }

    @Test
    fun `pictures`() {
        pictures("settings", language = "id", screen = { Settings(remember { World() }) })
        pictures("workspaces", screen = { Settings(remember { World() }) }) { onNodeWithText("Only you").performClick() }
        pictures("sign-out", screen = { Settings(remember { World() }) }) {
            onNodeWithText("Sign out").performScrollTo().performClick()
        }
        pictures("members", screen = { Members(remember { World() }) })
        pictures("member", screen = { Members(remember { World() }) }) { onNodeWithText("Budi Santoso").performClick() }
        pictures("invite", language = "id", screen = { Members(remember { World() }) }) {
            onNodeWithContentDescription("Undang seseorang").performClick()
            onNode(hasSetTextAction() and hasContentDescription("Email")).performTextInput("budi.santoso@example.com")
            press("Kirim undangan")
        }
    }
}
