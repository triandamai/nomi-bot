package app.foundation.driver

import app.foundation.proto.ProtoCalls
import app.foundation.proto.Watched
import app.foundation.proto.accounts.AccountsClient
import app.foundation.proto.accounts.NewDevice
import app.foundation.proto.agents.AgentsClient
import app.foundation.proto.approvals.ApprovalsClient
import app.foundation.proto.channels.ChannelsClient
import app.foundation.proto.chat_drafts.ChatDraftsClient
import app.foundation.proto.deliverables.DeliverablesClient
import app.foundation.proto.file_transfers.FileTransfersClient
import app.foundation.proto.messages.MessagesClient
import app.foundation.proto.plugins.PluginsClient
import app.foundation.proto.projects.ProjectsClient
import app.foundation.proto.runtimes.RuntimesClient
import app.foundation.proto.scout.ScoutClient
import app.foundation.proto.sync.SyncClient
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.tasks.TasksClient
import app.foundation.proto.threads.ThreadsClient
import app.foundation.proto.workspaces.WorkspacesClient
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

/**
 * Everything screens can ask for. A command returns once it's saved on this device, or done by the
 * server if it can't wait, and throws [Refused] otherwise. What a screen shows comes from the
 * `watch` functions, which report again after every change.
 *
 * Add a line here for each new feature.
 */
class Driver(
    calls: ProtoCalls,
    private val reported: Events,
    val device: NewDevice,
    val preferences: Preferences,
    val browser: Browser,
    val files: Files,
    val raw: RawCalls = NoRawCalls,
) {
    val accounts = AccountsClient(calls)
    val workspaces = WorkspacesClient(calls)
    val fileTransfers = FileTransfersClient(calls)
    val agents = AgentsClient(calls)
    val approvals = ApprovalsClient(calls)
    val channels = ChannelsClient(calls)
    val chatDrafts = ChatDraftsClient(calls)
    val deliverables = DeliverablesClient(calls)
    val messages = MessagesClient(calls)
    val plugins = PluginsClient(calls)
    val projects = ProjectsClient(calls)
    val runtimes = RuntimesClient(calls)
    val scout = ScoutClient(calls)
    val tasks = TasksClient(calls)
    val threads = ThreadsClient(calls)
    val sync = SyncClient(calls)

    val status: StateFlow<SyncStatus> get() = reported.status
}

/** Raw byte commands and watches against the SDK, used by debug-only tooling. */
interface RawCalls {
    suspend fun send(feature: String, method: String, payload: ByteArray = ByteArray(0)): ByteArray
    fun watch(feature: String, method: String, payload: ByteArray = ByteArray(0)): Flow<Watched<ByteArray>>
}

private object NoRawCalls : RawCalls {
    override suspend fun send(feature: String, method: String, payload: ByteArray): ByteArray = throw Refused("not_found")
    override fun watch(feature: String, method: String, payload: ByteArray): Flow<Watched<ByteArray>> =
        kotlinx.coroutines.flow.flowOf(Watched(problem = "not_found"))
}

/** The request wasn't done. [key] says why, such as `offline`. Never show it: use its text. */
class Refused(val key: String, val details: Map<String, String> = emptyMap()) : Exception(key) {
    /** The input that has to change, if it's about one. */
    val field: String? get() = details["field"]
}

/** Small settings of this device, such as the theme. */
interface Preferences {
    fun read(key: String): String?
    fun write(key: String, value: String?)
    fun all(): Map<String, String> = emptyMap()
    fun clear() {}
}

/** The person's own browser, for what can't be done in the app. */
interface Browser {
    /**
     * Opens a page and waits until it sends the person back. [page] makes its address, and gets
     * what the website has to be told about where "back" is.
     *
     * Gives what came back with them, or null if they gave up.
     */
    suspend fun visit(page: (to: String) -> String): Map<String, String>?
}

/** What is behind the question mark. Our website only sends back plain letters and digits. */
internal fun arrivedWith(address: String): Map<String, String> =
    address.substringAfter('?', "").split('&').filter { '=' in it }.associate { it.substringBefore('=') to it.substringAfter('=') }
