package app.foundation.testing

import app.foundation.driver.Chosen
import app.foundation.driver.Files
import app.foundation.proto.file_transfers.AddFile
import app.foundation.proto.file_transfers.Done
import app.foundation.proto.file_transfers.ListTransfers
import app.foundation.proto.file_transfers.OpenedFile
import app.foundation.proto.file_transfers.Transfer
import app.foundation.proto.file_transfers.TransferList
import app.foundation.proto.file_transfers.TransferRequest
import app.foundation.proto.file_transfers.TransferState
import app.foundation.proto.files.StoredFile

/** The windows of the system: say what someone chooses, and see what was opened. */
class FakeFiles : Files {
    override var photosApart = false
    var chosen = listOf<Chosen>()
    val askedForPhotos = mutableListOf<Boolean>()
    val shown = mutableListOf<String>()
    val pictures = mutableMapOf<String, ByteArray>()

    override suspend fun choose(photos: Boolean): List<Chosen> {
        askedForPhotos += photos
        return chosen
    }

    override suspend fun show(path: String, type: String) {
        shown += path
    }

    override suspend fun read(path: String) = pictures[path]
}

fun chosen(name: String, size: Long = 1000) = Chosen(name, "", size, isCopy = false) { "/picked/$name" }

/** What the SDK would say about the files of everything on [server]. */
class FakeTransfers(private val server: FakeServer, vararg transfers: Transfer) {
    val items = transfers.associateBy { it.stored!!.id }.toMutableMap()
    private val removed = mutableMapOf<String, Transfer>()
    var canAdd = true

    init {
        server.on<ListTransfers>("file_transfers/List") { TransferList(items.values.toList(), canAdd, 50 * 1024 * 1024) }
        server.on<AddFile>("file_transfers/Add") { put(transfer(it.id, it.name, TransferState.TRANSFER_STATE_WAITING, here = true)) }
        server.on<TransferRequest>("file_transfers/Open") { OpenedFile("/files/${items.getValue(it.id).stored!!.name}") }
        server.on<TransferRequest>("file_transfers/Retry") {
            put(items.getValue(it.id).copy(problem = "", state = TransferState.TRANSFER_STATE_WAITING))
        }
        server.on<TransferRequest>("file_transfers/Remove") {
            removed[it.id] = items.remove(it.id)!!
            Done()
        }
        server.on<TransferRequest>("file_transfers/Restore") { put(removed.getValue(it.id)) }
    }

    fun put(transfer: Transfer): Transfer {
        items[transfer.stored!!.id] = transfer
        server.changed()
        return transfer
    }
}

fun transfer(
    id: String,
    name: String,
    state: TransferState = TransferState.TRANSFER_STATE_READY,
    size: Long = 1_300_000,
    percent: Int = 0,
    problem: String = "",
    here: Boolean = false,
    preview: String = "",
) = Transfer(
    stored = StoredFile(id = id, name = name, size = size, ready = state == TransferState.TRANSFER_STATE_READY),
    state = state,
    percent = percent,
    problem = problem,
    here = here,
    preview_path = preview,
)
