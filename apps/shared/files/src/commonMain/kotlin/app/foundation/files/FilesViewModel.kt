@file:OptIn(ExperimentalUuidApi::class)

package app.foundation.files

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import app.foundation.proto.file_transfers.Transfer
import app.foundation.proto.file_transfers.TransferList
import app.foundation.proto.file_transfers.TransferState
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Something to tell someone about the files. */
sealed interface FilesNews {
    data class Removed(val id: String) : FilesNews
    data class Failed(val key: String) : FilesNews
}

enum class FileStatus { Waiting, Sending, Coming, Fetching, Failed, Ready }

data class FileItem(
    val id: String,
    val name: String,
    /** Such as `image/jpeg`. */
    val type: String,
    val size: Long,
    val status: FileStatus,
    val percent: Int,
    /** The key of why it failed. */
    val problem: String?,
    /** Where the small picture is on this device. */
    val preview: String?,
)

data class FilesUiState(
    val files: List<FileItem> = emptyList(),
    val canAdd: Boolean = false,
    /** Photos have a picker of their own, so ask what someone wants to add. */
    val photosApart: Boolean = false,
    /** In bytes. */
    val largest: Long = 0,
    val news: FilesNews? = null,
)

/**
 * The files of one record. The SDK copies, sends and fetches them. This only passes on what someone does.
 *
 * @param feature of the record, such as `notes`.
 */
class FilesViewModel(
    private val driver: Driver,
    private val workspace: CurrentWorkspace,
    private val feature: String,
    private val ownerId: String,
) : ViewModel() {
    private val mutable = MutableStateFlow(FilesUiState(photosApart = driver.files.photosApart))
    val state: StateFlow<FilesUiState> = mutable.asStateFlow()

    private var choosing = false
    private val opening = mutableSetOf<String>()

    init {
        viewModelScope.launch {
            // The list only fails for a moment, such as while the workspaces are still loading.
            driver.fileTransfers.watchList(workspaceId(), ownerId).mapNotNull { it.answer }.collect(::show)
        }
    }

    /** Lets someone choose files and adds them. One that can't be added doesn't stop the others. */
    fun add(photos: Boolean) {
        if (choosing) return
        choosing = true
        attempt {
            val chosen = try {
                driver.files.choose(photos)
            } finally {
                choosing = false
            }
            for (file in chosen) {
                attempt {
                    // Before it's copied, which takes long for a very large one.
                    if (file.size > state.value.largest) throw Refused("file_too_large")
                    val id = Uuid.generateV7().toString()
                    driver.fileTransfers.add(id, workspaceId(), feature, ownerId, file.path(), file.name, file.type, take = file.isCopy)
                }.join()
            }
        }
    }

    fun open(id: String) {
        if (!opening.add(id)) return
        attempt {
            try {
                val file = driver.fileTransfers.open(id)
                driver.files.show(file.path, file.type)
            } finally {
                opening -= id
            }
        }
    }

    fun retry(id: String) {
        attempt { driver.fileTransfers.retry(id) }
    }

    fun remove(id: String) {
        attempt {
            val failed = state.value.files.any { it.id == id && it.problem != null }
            driver.fileTransfers.remove(id)
            // One that never arrived is gone for good.
            if (!failed) tell(FilesNews.Removed(id))
        }
    }

    fun undoRemove(id: String) {
        attempt { driver.fileTransfers.restore(id) }
    }

    fun forgetNews() = tell(null)

    suspend fun picture(path: String): ByteArray? = driver.files.read(path)

    private fun show(list: TransferList) =
        mutable.update { it.copy(files = list.items.mapNotNull(Transfer::shown), canAdd = list.can_add, largest = list.largest_file) }

    private fun tell(news: FilesNews?) = mutable.update { it.copy(news = news) }

    private suspend fun workspaceId() = workspace.current.filterNotNull().first().id

    private fun attempt(work: suspend () -> Unit) = viewModelScope.launch {
        try {
            work()
        } catch (refused: Refused) {
            tell(FilesNews.Failed(refused.key))
        }
    }
}

private fun Transfer.shown(): FileItem? {
    val file = stored ?: return null
    val status = when (state) {
        TransferState.TRANSFER_STATE_WAITING -> FileStatus.Waiting
        TransferState.TRANSFER_STATE_UPLOADING -> FileStatus.Sending
        TransferState.TRANSFER_STATE_COMING -> FileStatus.Coming
        TransferState.TRANSFER_STATE_DOWNLOADING -> FileStatus.Fetching
        TransferState.TRANSFER_STATE_FAILED -> FileStatus.Failed
        else -> FileStatus.Ready
    }
    return FileItem(file.id, file.name, file.type, file.size, status, percent, problem.ifEmpty { null }, preview_path.ifEmpty { null })
}
