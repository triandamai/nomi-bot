@file:OptIn(ExperimentalTestApi::class)

package app.foundation.files

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.foundation.designsystem.UiPage
import app.foundation.designsystem.UiScreen
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Refused
import app.foundation.proto.file_transfers.AddFile
import app.foundation.proto.file_transfers.TransferRequest
import app.foundation.proto.file_transfers.TransferState.*
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.workspaces.ListRequest
import app.foundation.proto.workspaces.Workspace
import app.foundation.proto.workspaces.WorkspaceList
import app.foundation.testing.FakeServer
import app.foundation.testing.FakeTransfers
import app.foundation.testing.chosen
import app.foundation.testing.pictures
import app.foundation.testing.screenTest
import app.foundation.testing.seen
import app.foundation.testing.transfer
import java.io.ByteArrayOutputStream
import java.awt.Color
import java.awt.image.BufferedImage
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertEquals

@Composable
private fun Screen(server: FakeServer) {
    val scope = rememberCoroutineScope()
    val model = remember { FilesViewModel(server.driver, CurrentWorkspace(server.driver, scope), "projects", "1") }
    UiScreen("Holiday", actions = { AddFilesButton(model) }) {
        UiPage { FileList(model) }
        FilesToast(model)
    }
}

class FilesTest {
    private fun server() = FakeServer().apply {
        on<ListRequest>("workspaces/List") { WorkspaceList(listOf(Workspace(id = "w", personal = true))) }
        status(SyncStatus(signed_in = true, online = true))
    }

    private val server = server()

    @Test
    fun `a screen reader finds each choice by itself, and nothing else to press`() {
        FakeTransfers(server)
        server.files.photosApart = true
        screenTest(screen = { Screen(server) }) {
            onNodeWithContentDescription("Attach files").performClick()
            seen("Photos and videos")
            val inside = onAllNodes(hasClickAction() and hasAnyAncestor(isDialog()))
            inside.assertCountEquals(3)
            onNodeWithText("Attach files").performClick()
            onNodeWithText("Photos and videos").assertIsDisplayed()
        }
    }

    @Test
    fun `files are added, and a bad one doesn't stop the others`() {
        val transfers = FakeTransfers(server)
        server.files.chosen = listOf(chosen("beach.jpg"), chosen("film.mov", size = 51L * 1024 * 1024), chosen("plan.pdf"))
        screenTest(screen = { Screen(server) }) {
            onNodeWithContentDescription("Attach files").performClick()
            seen("beach.jpg").assertIsDisplayed()
            seen("plan.pdf").assertIsDisplayed()
            seen("Files can be up to 50 MB. Choose a smaller one.").assertIsDisplayed()
            onNodeWithText("film.mov").assertDoesNotExist()
            val asked = server.asked<AddFile>()
            assertEquals(listOf("/picked/beach.jpg", "/picked/plan.pdf"), asked.map { it.path })
            assertEquals(setOf("projects" to "1"), asked.map { it.owner_feature to it.owner_id }.toSet())
            transfers.canAdd = false
            server.changed()
            onNodeWithContentDescription("Attach files").assertDoesNotExist()
        }
    }

    @Test
    fun `a phone asks whether it's a photo`() {
        FakeTransfers(server)
        server.files.photosApart = true
        server.files.chosen = listOf(chosen("beach.jpg"))
        screenTest(screen = { Screen(server) }) {
            onNodeWithContentDescription("Attach files").performClick()
            onNodeWithText("Photos and videos").performClick()
            seen("beach.jpg").assertIsDisplayed()
            onNodeWithText("Other files").assertDoesNotExist()
            assertEquals(listOf(true), server.files.askedForPhotos)
        }
    }

    @Test
    fun `a file opens, unless it isn't there yet`() {
        val transfers = FakeTransfers(server, transfer("1", "plan.pdf"), transfer("2", "beach.jpg", TRANSFER_STATE_COMING))
        screenTest(screen = { Screen(server) }) {
            seen("plan.pdf").performClick()
            waitForIdle()
            onNodeWithText("beach.jpg").performClick()
            waitForIdle()
            assertEquals(listOf("/files/plan.pdf"), server.files.shown)
            server.on<TransferRequest>("file_transfers/Open") { throw Refused("offline") }
            onNodeWithText("plan.pdf").performClick()
            seen("You're offline. Check your connection and try again.").assertIsDisplayed()
            transfers.put(transfer("2", "beach.jpg"))
            seen("beach.jpg").assertIsDisplayed()
        }
    }

    @Test
    fun `removing can be undone`() {
        FakeTransfers(server, transfer("1", "plan.pdf"))
        screenTest(screen = { Screen(server) }) {
            seen("plan.pdf")
            onNodeWithContentDescription("Remove plan.pdf").performClick()
            waitForIdle()
            onNodeWithText("plan.pdf").assertDoesNotExist()
            seen("Undo").performClick()
            seen("plan.pdf").assertIsDisplayed()
        }
    }

    @Test
    fun `progress shows`() {
        FakeTransfers(server, transfer("1", "plan.pdf", TRANSFER_STATE_UPLOADING, percent = 45))
        screenTest(screen = { Screen(server) }) { seen("Sending, 45%").assertIsDisplayed() }
    }

    @Test
    fun `a failed file says why and can be sent again`() {
        FakeTransfers(server, transfer("1", "plan.pdf", TRANSFER_STATE_FAILED, problem = "workspace_full"))
        screenTest(screen = { Screen(server) }) {
            seen("The workspace is full. Remove files you no longer need, then try again.").assertIsDisplayed()
            onNodeWithContentDescription("Send plan.pdf again").performClick()
            seen("Sent when you're online").assertIsDisplayed()
        }
    }

    private fun photo() = ByteArrayOutputStream().also {
        val image = BufferedImage(512, 340, BufferedImage.TYPE_INT_RGB)
        image.createGraphics().apply {
            color = Color(120, 180, 220)
            fillRect(0, 0, 512, 200)
            color = Color(230, 200, 140)
            fillRect(0, 200, 512, 140)
        }
        ImageIO.write(image, "jpg", it)
    }.toByteArray()

    private fun every(server: FakeServer) {
        server.files.pictures["/beach"] = photo()
        FakeTransfers(
            server,
            transfer("1", "beach.jpg", preview = "/beach", size = 2_500_000),
            transfer("2", "A plan with a rather long name for the garden behind the house.pdf", TRANSFER_STATE_UPLOADING, percent = 45),
            transfer("3", "recording.m4a", TRANSFER_STATE_WAITING, here = true),
            transfer("4", "list.txt", size = 800),
            transfer("5", "film.mp4", TRANSFER_STATE_FAILED, problem = "workspace_full"),
            transfer("6", "voice.m4a", TRANSFER_STATE_COMING),
            transfer("7", "map.pdf", TRANSFER_STATE_DOWNLOADING, percent = 20),
        )
    }

    /** It is decoded beside the test. */
    private fun pictureLoaded() = Thread.sleep(300)

    @Test
    fun `pictures`() {
        pictures("files", screen = { Screen(remember { server().also(::every) }) }) { pictureLoaded() }
        pictures("files-id", language = "id", screen = { Screen(remember { server().also(::every) }) }) { pictureLoaded() }
        pictures("files-attach", screen = {
            Screen(
                remember {
                    server().also {
                        it.files.photosApart = true
                        FakeTransfers(it)
                    }
                },
            )
        }) { onNodeWithContentDescription("Attach files").performClick() }
    }
}
