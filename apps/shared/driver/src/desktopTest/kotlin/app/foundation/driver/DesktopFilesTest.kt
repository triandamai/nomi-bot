package app.foundation.driver

import java.io.File
import kotlin.io.path.createTempDirectory
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith

class DesktopFilesTest {
    private val folder = createTempDirectory().toFile()
    private val opened = mutableListOf<File>()
    private val ran = mutableListOf<List<String>>()

    private fun show(name: String, system: String): File {
        val file = folder.resolve(name).apply { writeText("x") }
        showOnDesktop(file, system, opened::add, ran::add)
        return file
    }

    @AfterTest
    fun `clean up`() {
        folder.deleteRecursively()
    }

    @Test
    fun `pictures and documents open`() {
        val files = listOf(show("beach.JPG", "Mac OS X"), show("plan.pdf", "Windows 11"))
        assertEquals(files, opened)
        assertEquals(emptyList(), ran)
    }

    @Test
    fun `what could be a program is only shown`() {
        val onMac = show("setup.command", "Mac OS X")
        val onWindows = show("photo.jpg.exe", "Windows 11")
        show("run.sh", "Linux")
        show("no ending", "Linux")
        assertEquals(listOf(listOf("open", "-R", onMac.path), listOf("explorer.exe", "/select,${onWindows.path}")), ran)
        assertEquals(listOf(folder, folder), opened)
    }

    @Test
    fun `a file that is gone is refused`() {
        assertEquals("file_missing", assertFailsWith<Refused> { showOnDesktop(folder.resolve("gone.pdf")) }.key)
    }
}
