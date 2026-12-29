@file:OptIn(ExperimentalTestApi::class)

package app.devtools

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.Density
import java.awt.Rectangle
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class DevToolsScreenTest {
    private val fake = FakeDevTools()

    private fun shown(size: Size = Size.Phone, test: ComposeUiTest.() -> Unit) = screenTest(fake, size, app = { fake.App() }, test = test)

    private fun ComposeUiTest.press(label: String) = onNodeWithContentDescription(label).performClick()
    private fun ComposeUiTest.open(tab: String? = null) {
        press("Open DevTools")
        if (tab != null) seen(tab).performClick()
    }
    private fun ComposeUiTest.field(label: String) = onNode(hasSetTextAction() and hasContentDescription(label))
    private fun ComposeUiTest.gone(text: String) =
        waitUntil("\"$text\" is gone", 5_000) { onAllNodes(hasText(text)).fetchSemanticsNodes().isEmpty() }
    private val SemanticsNodeInteraction.left get() = fetchSemanticsNode().boundsInRoot.left

    private fun SemanticsNodeInteraction.says(state: String) =
        fetchSemanticsNode().config.getOrElse(SemanticsProperties.StateDescription) { "" } == state

    // The button

    @Test
    fun `the button says how things are`() = shown {
        val button = onNodeWithContentDescription("Open DevTools")
        waitUntil { button.says("3 errors") }
        fake.withMocks().changed()
        waitUntil { button.says("2 mocks on") }
    }

    @Test
    fun `the button sticks to the nearer edge and stays there`() {
        shown {
            val button = onNodeWithContentDescription("Open DevTools")
            assertTrue(button.left > 300)
            button.performTouchInput {
                down(center)
                repeat(10) { moveBy(Offset(-30f, -20f)) }
            }
            seen("Release to stick to the left edge").assertIsDisplayed()
            button.performTouchInput { up() }
            waitForIdle()
            assertEquals(0f, button.left)
        }
        // The app is opened again.
        shown { assertEquals(0f, onNodeWithContentDescription("Open DevTools").left) }
    }

    @Test
    fun `a new error shows beside the button and opens`() = shown {
        waitForIdle()
        onNodeWithText("POST notes/Delete 404").assertDoesNotExist()
        fake.requests = listOf(fake.requests[1].replace("\"id\":5", "\"id\":20").replace("notes/Update", "notes/Delete").replace("409", "404")) + fake.requests
        fake.changed()
        seen("POST notes/Delete 404").performClick()
        seen("Response body").assertIsDisplayed()
    }

    @Test
    fun `holding the button offers more`() = shown {
        val button = onNodeWithContentDescription("Open DevTools")
        button.performTouchInput { longClick() }
        seen("Clear activity").performClick()
        waitUntil { fake.requests.isEmpty() && fake.live.isEmpty() }
        button.performTouchInput { longClick() }
        seen("Hide until next launch").performClick()
        button.assertDoesNotExist()
    }

    // Activity

    @Test
    fun `the app can be used behind the half sheet`() = shown {
        open()
        seen("realtime/Changes").assertIsDisplayed()
        onNodeWithText("Shelf labels").performClick()
        assertEquals(1, fake.taps)
        press("Close DevTools")
        gone("realtime/Changes")
    }

    @Test
    fun `requests and live updates are one timeline`() = shown {
        open()
        press("Fill the screen")
        seen("POST  212 ms  Newer version on server").assertIsDisplayed()
        seen("Workspace changed").assertIsDisplayed()
        seen("Subscribed to 2 topics").assertIsDisplayed()
        seen("Connection lost").assertIsDisplayed()

        onNodeWithText("Requests").performClick()
        gone("Workspace changed")
        press("Live")
        seen("Workspace changed")
        gone("notes/Update")
        // Only what was received, not the connection's ups and downs.
        gone("Subscribed to 2 topics")
        onNodeWithContentDescription("Errors, 3").performClick()
        seen("notes/Update")
        gone("realtime/Changes")
        onNodeWithText("All").performClick()

        press("Search")
        field("Filter by path, status or text").performTextInput("409")
        gone("realtime/Changes")
        field("Filter by path, status or text").performTextInput("99")
        seen("Nothing matches").assertIsDisplayed()
    }

    @Test
    fun `a request explains itself and leads to the rest of its change`() = shown {
        open()
        seen("notes/Update").performClick()
        seen("Newer version on server").assertIsDisplayed()
        seen("The edit is kept in sync problems. Nothing was lost.").assertIsDisplayed()
        seen("authorization: Bearer eyJhbG… (hidden)\ncontent-type: application/x-protobuf").performScrollTo().assertIsDisplayed()
        onNodeWithText("Workspace changed").performScrollTo().performClick()
        seen("Payload").assertIsDisplayed()
        press("Back")
        seen("Requests").assertIsDisplayed()
    }

    @Test
    fun `nothing yet`() {
        fake.nothingYet()
        shown {
            open()
            seen("No activity yet").assertIsDisplayed()
            seen("Offline").assertIsDisplayed()
            onNodeWithText("Back to the app").performScrollTo().performClick()
            gone("No activity yet")
        }
    }

    // Mocks

    @Test
    fun `a request becomes a mock`() = shown {
        open()
        seen("notes/Update").performClick()
        seen("Mock this request").performClick()
        seen("Edit moves to sync problems").assertIsDisplayed()
        onNodeWithText("Too many requests").performClick()
        onNodeWithText("3 s").performScrollTo().performClick()
        onNodeWithText("Save mock").performClick()
        seen("1 mock is answering").assertIsDisplayed()
        with(fake.last("SaveMock")) {
            assertEquals(listOf("notes/Update", "error", "limited"), listOf(text("path"), text("reply"), text("error")))
            assertEquals(3000, number("delay_ms"))
        }
    }

    @Test
    fun `a mock starts from the real reply`() = shown {
        open()
        seen("workspaces/List").performClick()
        seen("Mock this request").performClick()
        val body = field("Response body")
        val real = "1 {\n  1: \"ws-1\"\n  2: \"Toko Melati\"\n}"
        fun text() = body.fetchSemanticsNode().config[SemanticsProperties.EditableText].text
        assertEquals(real, text())
        body.performTextClearance()
        body.performTextInput("broken")
        onNodeWithText("Save mock").performClick()
        seen("Line 1 can't be read. Write a number, a colon and a value.").assertIsDisplayed()
        onNodeWithText("Reset to real reply").performClick()
        assertEquals(real, text())
        onNodeWithText("Save mock").performClick()
        seen("1 mock is answering").assertIsDisplayed()
        assertEquals(real, fake.last("SaveMock").text("body"))
    }

    @Test
    fun `faking a save asks first`() = shown {
        open("Mocks")
        seen("No mocks yet").assertIsDisplayed()
        onNodeWithText("New mock").performClick()
        field("Request").performTextInput("notes")
        onNodeWithText("Save mock").performClick()
        seen("Write a path such as notes/Update, or notes/* for every method.").assertIsDisplayed()
        field("Request").performTextInput("/Update")
        onNodeWithText("Success").performClick()
        onNodeWithText("Save mock").performClick()
        seen("Fake a successful save?").assertIsDisplayed()
        onNodeWithText("Cancel").performClick()
        assertTrue(fake.mocks.isEmpty())
        onNodeWithText("Save mock").performClick()
        seen("Turn on mock").performClick()
        seen("1 mock is answering").assertIsDisplayed()
    }

    @Test
    fun `mocks are switched and deleted`() {
        fake.withMocks()
        shown {
            open("Mocks")
            seen("2 mocks are answering").assertIsDisplayed()
            seen("Used 3 times").assertIsDisplayed()
            seen("Success after 3 s").assertIsDisplayed()
            press("Mock notes/Update")
            waitUntil { fake.asked.any { it.first == "SetMock" } }
            assertEquals(1, fake.last("SetMock").number("id"))
            press("All mocks")
            seen("Mocks are off").assertIsDisplayed()
            onNodeWithText("files/Upload").performClick()
            seen("Edit mock").assertIsDisplayed()
            press("Delete mock")
            seen("No mocks yet").assertIsDisplayed()
            assertEquals(2, fake.last("DeleteMock").number("id"))
        }
    }

    @Test
    fun `a mocked request says so`() {
        fake.withMocks()
        shown {
            open()
            press("Fill the screen")
            seen("Mock").assertIsDisplayed()
            onNodeWithText("files/Upload").performClick()
            seen("Answered by a mock").assertIsDisplayed()
            onNodeWithText("Turn off mock").performClick()
            waitUntil { fake.asked.any { it.first == "SetMock" } }
            assertEquals(false, fake.last("SetMock").flag("on"))
        }
    }

    // Storage

    @Test
    fun `preferences can be added, changed and removed`() = shown {
        val preferences = fake.preferences
        open("Storage")
        seen("Unsent").assertIsDisplayed()
        onNodeWithText("Add").performClick()
        field("Key").performTextInput("debug_flag")
        field("Value").performTextInput("on")
        onNodeWithText("Save").performClick()
        seen("debug_flag").performClick()
        assertEquals("on", preferences.read("debug_flag"))
        seen("Delete").performClick()
        gone("debug_flag")
        assertNull(preferences.read("debug_flag"))
        onNodeWithText("Clear all").performClick()
        seen("Clear preferences?").assertIsDisplayed()
        onNodeWithText("Keep them").performClick()
        assertEquals("dark", preferences.read("theme"))
        onNodeWithText("Clear all").performClick()
        seen("Delete 2 preferences").performClick()
        gone("theme")
        assertNull(preferences.read("theme"))
    }

    @Test
    fun `a table asks before it loses anything`() = shown {
        open("Storage")
        seen("records").performScrollTo().performClick()
        seen("42 rows, newest first").assertIsDisplayed()
        seen("Edit conflicts with version 15").assertIsDisplayed()
        seen("Waiting to be sent").assertIsDisplayed()
        onNodeWithContentDescription("Delete note-9").performClick()
        seen("Delete 1 row").performClick()
        gone("note-9")
        assertEquals(9, fake.last("DeleteRow").number("rowid"))
        press("More")
        seen("Clear table").performClick()
        seen("Clear records?").assertIsDisplayed()
        onNodeWithText("Keep it").performClick()
        seen("note-12").assertIsDisplayed()
        press("More")
        seen("Clear table").performClick()
        seen("Delete 42 rows").performClick()
        seen("This table has no rows.").assertIsDisplayed()
    }

    @Test
    fun `a query runs, and one that changes something asks first`() = shown {
        open("Storage")
        seen("Run a query").performScrollTo().performClick()
        val sql = field("Query")
        sql.performTextInput("SELECT id, version FROM records")
        onNodeWithText("Run query").performClick()
        seen("2 rows in 4 ms").assertIsDisplayed()
        seen("note-12").assertIsDisplayed()

        sql.performTextClearance()
        sql.performTextInput("DELETE FROM outbox")
        onNodeWithText("Run query").performClick()
        seen("Change data on this device?").assertIsDisplayed()
        onNodeWithText("Run it").performClick()
        seen("3 rows changed").assertIsDisplayed()

        sql.performTextClearance()
        sql.performTextInput("SELEC 1")
        onNodeWithText("Run query").performClick()
        seen("near SELEC: syntax error").assertIsDisplayed()

        press("Earlier queries")
        seen("SELECT id, version FROM records").performClick()
        assertEquals("SELECT id, version FROM records", sql.fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
    }

    // Live updates

    private fun ComposeUiTest.live() {
        open()
        press("Fill the screen")
        press("Live")
    }

    @Test
    fun `live updates say how the connection is`() = shown {
        live()
        seen("Connected for 3 min").assertIsDisplayed()
        seen("localhost:1883, token renews in 12 min").assertIsDisplayed()
        seen("1 message").assertIsDisplayed()
        press("Watch workspace/ws-1/events")
        gone("Workspace changed")
        seen("No messages yet").assertIsDisplayed()
        press("Watch workspace/ws-1/events")
        seen("Workspace changed").assertIsDisplayed()
    }

    @Test
    fun `a lost connection can be tried again now`() {
        fake.lost()
        shown {
            live()
            seen("Connection lost").assertIsDisplayed()
            waitUntil { onAllNodes(hasText("Timed out. Trying again in", substring = true)).fetchSemanticsNodes().size == 1 }
            onNodeWithText("Retry now").performClick()
            seen("Connected for 3 min").assertIsDisplayed()
            fake.last("RetryRealtime")
        }
    }

    @Test
    fun `a message shows what it led to`() = shown {
        live()
        seen("Workspace changed").performClick()
        onNodeWithText("received", substring = true, ignoreCase = true).assertIsDisplayed()
        seen("workspace/ws-1/events").assertIsDisplayed()
        seen("What it led to").assertIsDisplayed()
        seen("200 after 84 ms").assertIsDisplayed()
        seen("note-9 updated to version 15").performClick()
        seen("42 rows, newest first").assertIsDisplayed()
    }

    @Test
    fun `the watcher floats over the app`() = shown {
        live()
        seen("Float over the app").performClick()
        seen("Watching").assertIsDisplayed()
        onNodeWithContentDescription("Open DevTools").assertDoesNotExist()
        onNodeWithText("Shelf labels").performClick()
        assertEquals(1, fake.taps)

        fake.message(30)
        waitUntil { onAllNodes(hasText("Workspace changed")).fetchSemanticsNodes().size == 2 }

        // While paused, what comes in stays out.
        press("Pause")
        seen("Paused").assertIsDisplayed()
        fake.message(31)
        waitForIdle()
        assertEquals(2, onAllNodes(hasText("Workspace changed")).fetchSemanticsNodes().size)
        press("Resume")
        waitUntil { onAllNodes(hasText("Workspace changed")).fetchSemanticsNodes().size == 3 }

        press("Stop watching")
        gone("Watching")
        onNodeWithContentDescription("Open DevTools").assertIsDisplayed()
    }

    @Test
    fun `the watcher keeps its height when messages arrive`() = shown {
        live()
        seen("Float over the app").performClick()
        val title = seen("Watching")
        waitForIdle()
        val top = title.fetchSemanticsNode().boundsInRoot.top
        fake.message(30)
        fake.message(31)
        waitUntil { onAllNodes(hasText("Workspace changed")).fetchSemanticsNodes().size == 3 }
        assertEquals(top, title.fetchSemanticsNode().boundsInRoot.top)
    }

    @Test
    fun `the watcher leads to a message and back`() = shown {
        live()
        seen("Float over the app").performClick()
        seen("Workspace changed").performClick()
        seen("Payload").assertIsDisplayed()
        onNodeWithText("Keep watching").performClick()
        seen("Watching").assertIsDisplayed()
        press("Open live updates")
        seen("Topics to watch").assertIsDisplayed()
    }

    @Test
    fun `the watcher says when the connection is lost`() = shown {
        live()
        seen("Float over the app").performClick()
        fake.lost().changed()
        seen("Reconnecting").assertIsDisplayed()
        seen("Connection lost").assertIsDisplayed()
        onNodeWithText("Retry now").performClick()
        seen("Watching").assertIsDisplayed()
    }

    @Test
    fun `the watcher sticks to the nearer edge and stays there`() {
        shown {
            live()
            seen("Float over the app").performClick()
            val title = seen("Watching")
            assertTrue(title.left > 130)
            title.performTouchInput {
                down(center)
                repeat(10) { moveBy(Offset(-20f, -30f)) }
                up()
            }
            waitForIdle()
            assertTrue(title.left < 60)
        }
        shown {
            live()
            seen("Float over the app").performClick()
            assertTrue(seen("Watching").left < 60)
        }
    }

    // A wide window

    @Test
    fun `a wide window shows the list and the detail together`() = shown(Size.Desktop) {
        open()
        // Nothing is chosen yet, so there is room for how the connection is.
        seen("Connected for 3 min").assertIsDisplayed()
        seen("notes/Update").performClick()
        seen("Response body").assertIsDisplayed()
        seen("workspaces/List").assertIsDisplayed()
        press("Clear activity")
        seen("No activity yet").assertIsDisplayed()
    }

    @Test
    fun `the window is moved and stays there`() {
        var moved = 0f
        shown(Size.Desktop) {
            open()
            val title = seen("DevTools")
            val start = title.left
            // From the outside, since the title goes along with the finger.
            val finger = title.fetchSemanticsNode().boundsInRoot.center
            val window = onAllNodes(isRoot())[0]
            window.performTouchInput { down(finger) }
            repeat(10) { step ->
                window.performTouchInput { moveTo(finger + Offset(-20f, -5f) * (step + 1f)) }
                waitForIdle()
            }
            window.performTouchInput { up() }
            waitForIdle()
            moved = title.left
            assertEquals(start - 200, moved, 24f)
        }
        shown(Size.Desktop) {
            open()
            assertEquals(moved, seen("DevTools").left, 1f)
        }
    }

    @Test
    fun `the window fades while the app is used`() = shown(Size.Desktop) {
        open()
        gone("Fades while you work in the app")
        onNodeWithText("Shelf labels").performClick()
        assertEquals(1, fake.taps)
        seen("Fades while you work in the app").assertIsDisplayed()
        seen("notes/Update").performClick()
        gone("Fades while you work in the app")
    }

    @Test
    fun `the window shrinks to the watcher`() = shown(Size.Desktop) {
        open()
        press("Shrink to the watcher")
        seen("Watching").assertIsDisplayed()
        gone("notes/Update")
        press("Open live updates")
        seen("Connected for 3 min").assertIsDisplayed()
    }

    @Test
    fun `a window of its own starts beside the app and on the screen`() {
        val screen = Rectangle(0, 0, 1600, 1000)
        val beside = besideApp(Rectangle(100, 100, 1000, 700), screen, 710, 660)
        assertTrue(beside.x + beside.width > 1100 && screen.contains(beside))
        // The app fills the screen, which isn't the first one.
        val second = Rectangle(1600, 0, 1200, 700)
        assertTrue(second.contains(besideApp(second, second, 710, 660)))
    }

    // Look at these.

    private fun draw(name: String, prepare: ComposeUiTest.() -> Unit) = pictures("devtools-$name", fake, app = { fake.App() }, prepare = prepare)

    @Test
    fun `draws the button`() = draw("button") { waitForIdle() }

    @Test
    fun `draws the button's menu`() = draw("menu") { onNodeWithContentDescription("Open DevTools").performTouchInput { longClick() } }

    @Test
    fun `draws dragging`() = draw("drag") {
        onNodeWithContentDescription("Open DevTools").performTouchInput {
            down(center)
            repeat(5) { moveBy(Offset(-40f, -20f)) }
        }
    }

    @Test
    fun `draws the half sheet`() = draw("peek") { open() }

    @Test
    fun `draws large text`() {
        fake.withMocks()
        val large: @Composable (@Composable () -> Unit) -> Unit = {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale = 2f)) { it() }
        }
        fun draw(name: String, prepare: ComposeUiTest.() -> Unit) = pictures("devtools-large-$name", fake, around = large, app = { fake.App() }, prepare = prepare)
        draw("list") { open() }
        draw("mocks") { open("Mocks") }
        draw("watcher") {
            open()
            watch()
        }
    }

    @Test
    fun `draws Indonesian`() {
        fake.withMocks()
        pictures("devtools-indonesian", fake, language = "id", app = { fake.App() }) {
            press("Buka DevTools")
            seen("notes/Update").performClick()
        }
    }

    @Test
    fun `draws a request`() = draw("request") {
        open()
        seen("notes/Update").performClick()
    }

    /** However it is done in this size. */
    private fun ComposeUiTest.watch() {
        if (onAllNodes(hasContentDescription("Shrink to the watcher")).fetchSemanticsNodes().isEmpty()) {
            press("Fill the screen")
            onNodeWithContentDescription("Live").performScrollTo().performClick()
            seen("Float over the app").performClick()
        } else {
            press("Shrink to the watcher")
        }
        waitForIdle()
    }

    private fun ComposeUiTest.openLive() {
        open()
        if (onAllNodes(hasContentDescription("Fill the screen")).fetchSemanticsNodes().isNotEmpty()) {
            press("Fill the screen")
            onNodeWithContentDescription("Live").performScrollTo().performClick()
        }
    }

    @Test
    fun `draws live updates`() {
        draw("live") {
            openLive()
            seen("Connected for 3 min")
        }
        draw("message") {
            openLive()
            onAllNodes(hasText("Workspace changed"))[0].performScrollTo().performClick()
            seen("Payload")
        }
        fake.lost()
        draw("live-lost") { openLive() }
    }

    @Test
    fun `draws the watcher`() {
        var id = 100L
        draw("watcher") {
            open()
            watch()
        }
        draw("watcher-new") {
            open()
            watch()
            mainClock.autoAdvance = false
            fake.message(++id)
            mainClock.advanceTimeBy(500)
        }
        fake.lost()
        draw("watcher-lost") {
            open()
            watch()
        }
    }

    @Test
    fun `draws the faded window`() = draw("faded") {
        open()
        seen("notes/Update").performClick()
        if (onAllNodes(hasContentDescription("Shrink to the watcher")).fetchSemanticsNodes().isNotEmpty()) onNodeWithText("Shelf labels").performClick()
    }

    @Test
    fun `draws nothing yet`() {
        fake.nothingYet()
        draw("empty") { open() }
    }

    @Test
    fun `draws mocks`() {
        fake.withMocks()
        draw("mocks") {
            open("Mocks")
            seen("Success after 3 s")
        }
        draw("mocked") {
            open()
            val errors = onAllNodes(hasContentDescription("Errors, 3"))
            if (errors.fetchSemanticsNodes().isNotEmpty()) errors[0].performScrollTo().performClick()
            seen("files/Upload").performClick()
        }
        draw("mock-error") {
            open("Mocks")
            seen("notes/Update").performClick()
        }
        draw("mock-success") {
            open("Mocks")
            seen("workspaces/List").performScrollTo().performClick()
        }
    }

    @Test
    fun `draws storage`() {
        draw("storage") { open("Storage") }
        draw("table") {
            open("Storage")
            seen("records").performScrollTo().performClick()
            seen("note-12")
        }
        draw("query") {
            open("Storage")
            seen("Run a query").performScrollTo().performClick()
            field("Query").performTextInput("SELECT id, version FROM records")
            onNodeWithText("Run query").performClick()
            seen("2 rows in 4 ms")
        }
        draw("confirm") {
            open("Storage")
            seen("outbox").performScrollTo().performClick()
            press("More")
            seen("Clear table").performClick()
            seen("Clear outbox?")
        }
    }
}
