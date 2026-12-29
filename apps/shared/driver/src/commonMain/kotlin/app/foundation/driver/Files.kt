package app.foundation.driver

import io.github.vinceglb.filekit.FileKit
import io.github.vinceglb.filekit.PlatformFile
import io.github.vinceglb.filekit.copyTo
import io.github.vinceglb.filekit.createDirectories
import io.github.vinceglb.filekit.delete
import io.github.vinceglb.filekit.dialogs.FileKitDialogSettings
import io.github.vinceglb.filekit.dialogs.FileKitMode
import io.github.vinceglb.filekit.dialogs.FileKitType
import io.github.vinceglb.filekit.dialogs.openFilePicker
import io.github.vinceglb.filekit.mimeType
import io.github.vinceglb.filekit.name
import io.github.vinceglb.filekit.path
import io.github.vinceglb.filekit.readBytes
import io.github.vinceglb.filekit.size
import io.github.vinceglb.filekit.startAccessingSecurityScopedResource
import io.github.vinceglb.filekit.stopAccessingSecurityScopedResource
import kotlin.coroutines.cancellation.CancellationException
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext

/** The system's own windows for files. */
interface Files {
    /** Photos have a picker of their own, so ask what someone wants to add. */
    val photosApart: Boolean

    /** Lets someone choose. Empty if they changed their mind. */
    suspend fun choose(photos: Boolean): List<Chosen>

    /** Opens a file in whatever this device has for it. */
    suspend fun show(path: String, type: String)

    /** A small file on this device, or null if it's gone. */
    suspend fun read(path: String): ByteArray?
}

/** A file someone chose. */
class Chosen(
    val name: String,
    /** Such as `image/jpeg`, or empty. */
    val type: String,
    val size: Long,
    /** The path is a copy made for the app, which it may move. */
    val isCopy: Boolean,
    /** Where it is. On a phone it's copied from the other app first. */
    val path: suspend () -> String,
)

/** @param copies where files of other apps are copied to, on a system where a path to them isn't enough. */
internal class SystemFiles(
    private val background: CoroutineDispatcher,
    override val photosApart: Boolean,
    private val settings: FileKitDialogSettings = FileKitDialogSettings.createDefault(),
    private val copies: String? = null,
    private val opener: suspend (path: String, type: String) -> Unit,
) : Files {
    override suspend fun choose(photos: Boolean): List<Chosen> = orRefuse("file_unreadable") {
        val type = if (photos) FileKitType.ImageAndVideo else FileKitType.File()
        val files = FileKit.openFilePicker(type, FileKitMode.Multiple(), dialogSettings = settings).orEmpty()
        withContext(background) { files.map { file -> file.allowed { describe(file) } } }
    }

    override suspend fun show(path: String, type: String) = orRefuse("no_app") { opener(path, type) }

    override suspend fun read(path: String): ByteArray? = try {
        PlatformFile(path).readBytes()
    } catch (stopped: CancellationException) {
        throw stopped
    } catch (_: Exception) {
        null
    }

    private fun describe(file: PlatformFile) = Chosen(
        name = file.name,
        type = file.mimeType()?.toString().orEmpty(),
        size = file.size(),
        isCopy = copies != null,
        path = { if (copies == null) file.path else orRefuse("file_unreadable") { copy(file, copies) } },
    )

    @OptIn(ExperimentalUuidApi::class)
    private suspend fun copy(file: PlatformFile, folder: String): String = withContext(background) {
        PlatformFile(folder).createDirectories()
        val copy = PlatformFile("$folder/${Uuid.random()}")
        try {
            file.allowed { file.copyTo(copy) }
        } catch (failed: Throwable) {
            runCatching { copy.delete(mustExist = false) }
            throw failed
        }
        copy.path
    }

    /** iOS only allows reading a file of another app between these two. */
    private suspend fun <T> PlatformFile.allowed(work: suspend () -> T): T {
        startAccessingSecurityScopedResource()
        return try {
            work()
        } finally {
            stopAccessingSecurityScopedResource()
        }
    }

    /** What the systems throw differs, and none of it says more than that it didn't work. */
    private suspend fun <T> orRefuse(key: String, work: suspend () -> T): T = try {
        work()
    } catch (stopped: CancellationException) {
        throw stopped
    } catch (refused: Refused) {
        throw refused
    } catch (_: Exception) {
        throw Refused(key)
    }
}
