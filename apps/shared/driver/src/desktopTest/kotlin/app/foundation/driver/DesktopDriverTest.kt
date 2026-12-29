package app.foundation.driver

import app.foundation.proto.accounts.NewDevice
import java.io.File
import java.nio.file.Files
import java.nio.file.attribute.AclFileAttributeView
import java.nio.file.attribute.PosixFilePermissions
import kotlin.io.path.createTempDirectory
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest

class DesktopDriverTest {
    private val folder = createTempDirectory().toFile()

    @Test
    fun `refusals from the SDK arrive with their reason`() = runTest {
        val secrets = FileSecrets(folder.resolve("secrets"))
        val running = startDriver(
            "http://localhost:1", folder.path, secrets, NewDevice(), FilePreferences(folder.resolve("p")), DesktopBrowser(), desktopFiles(),
        )
        running.use {
            assertEquals(false, it.driver.status.value.signed_in)
            assertEquals("signed_out", assertFailsWith<Refused> { it.driver.projects.list(workspaceId = "x") }.key)
            assertEquals("offline", assertFailsWith<Refused> { it.driver.accounts.sendCode("a@example.com", "en") }.key)
            assertEquals("signed_out", it.driver.projects.watchList(workspaceId = "x").first().problem)
        }
    }

    @Test
    fun `secrets are only readable by this user`() {
        val secrets = FileSecrets(folder)
        assertNull(secrets.read("session"))
        secrets.write("session", "one")
        secrets.write("session", "two")
        assertEquals("two", secrets.read("session"))
        val file = folder.resolve("session").toPath()
        val windows = Files.getFileAttributeView(file, AclFileAttributeView::class.java)
        if (windows == null) {
            assertEquals("rw-------", PosixFilePermissions.toString(Files.getPosixFilePermissions(file)))
        } else {
            // Windows itself and its administrators can always read everything.
            val me = System.getProperty("user.name")
            val others = windows.acl.map { it.principal().name.substringAfter('\\') } - setOf(me, "SYSTEM", "Administrators")
            assertEquals(emptyList(), others)
        }
        secrets.remove("session")
        assertTrue(folder.list().orEmpty().isEmpty())
    }

    @Test
    fun `preferences survive a restart`() {
        val file = folder.resolve("preferences.properties")
        FilePreferences(file).apply {
            write("theme", "dark")
            write("language", "id")
            write("language", null)
        }
        assertEquals("dark", FilePreferences(file).read("theme"))
        assertNull(FilePreferences(file).read("language"))
    }

    @Test
    fun `every system has its own folder`() {
        fun on(system: String, environment: Map<String, String> = emptyMap()) = appFolder("Shop", system, "/me", environment)
        assertEquals(File("/me/Library/Application Support/Shop"), on("Mac OS X"))
        assertEquals(File("/data/Shop"), on("Windows 11", mapOf("LOCALAPPDATA" to "/data")))
        assertEquals(File("/me/.local/share/shop"), on("Linux", mapOf("XDG_DATA_HOME" to "")))
    }
}
