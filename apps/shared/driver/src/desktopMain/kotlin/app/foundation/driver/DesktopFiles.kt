package app.foundation.driver

import java.awt.Desktop
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal fun desktopFiles(): Files = SystemFiles(
    background = Dispatchers.IO,
    photosApart = false,
    opener = { path, _ -> withContext(Dispatchers.IO) { showOnDesktop(File(path)) } },
)

/**
 * Opening a program would run it, and the file may be from someone else. So only what is known to be harmless opens.
 * Everything else is shown in its folder.
 */
internal fun showOnDesktop(
    file: File,
    system: String = System.getProperty("os.name"),
    open: (File) -> Unit = { Desktop.getDesktop().open(it) },
    run: (List<String>) -> Unit = { ProcessBuilder(it).start() },
) = when {
    !file.isFile -> throw Refused("file_missing")
    file.extension.lowercase() in HARMLESS -> open(file)
    system.startsWith("Mac") -> run(listOf("open", "-R", file.path))
    system.startsWith("Windows") -> run(listOf("explorer.exe", "/select,${file.path}"))
    else -> open(file.parentFile)
}

private val HARMLESS = setOf(
    "jpg", "jpeg", "png", "gif", "webp", "heic", "bmp", "tif", "tiff",
    "mp3", "m4a", "aac", "wav", "ogg", "flac", "mp4", "mov", "m4v", "webm", "mkv", "avi",
    "pdf", "txt", "md", "csv", "rtf", "docx", "xlsx", "pptx", "odt", "ods", "odp",
)
