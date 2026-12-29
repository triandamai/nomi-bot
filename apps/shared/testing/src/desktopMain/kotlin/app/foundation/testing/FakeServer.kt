package app.foundation.testing

import app.foundation.driver.Browser
import app.foundation.driver.Driver
import app.foundation.driver.Events
import app.foundation.driver.Preferences
import app.foundation.driver.RawCalls
import app.foundation.driver.Refused
import app.foundation.proto.ProtoCalls
import app.foundation.proto.Watched
import app.foundation.proto.accounts.NewDevice
import app.foundation.proto.sync.ChooseRequest
import app.foundation.proto.sync.Event
import app.foundation.proto.sync.HereRequest
import app.foundation.proto.sync.Place
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.workspaces.ListRequest
import app.foundation.proto.workspaces.WorkspaceList
import com.squareup.wire.ProtoAdapter
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

/** Stands in for the SDK. Tell it what to answer with [on], and see what was asked in [requests]. */
class FakeServer : ProtoCalls, RawCalls {
    val requests = mutableListOf<Any>()
    private val answers = mutableMapOf<String, suspend (Any) -> Any>()
    private val rawAnswers = mutableMapOf<String, suspend (ByteArray) -> ByteArray>()
    private val events = Events()
    private val changes = MutableStateFlow(0)
    private val stored = mutableMapOf<String, String>()
    private var chosen: String? = null

    /** Gets the address that was opened, and gives what it sends back. */
    var website: suspend (address: String) -> Map<String, String>? = { null }

    val files = FakeFiles()

    val driver = Driver(
        calls = this,
        reported = events,
        device = NewDevice(name = "Test computer", platform = "macos"),
        preferences = object : Preferences {
            override fun read(key: String) = stored[key]
            override fun write(key: String, value: String?) {
                if (value == null) stored.remove(key) else stored[key] = value
            }
            override fun all(): Map<String, String> = stored.toMap()
            override fun clear() {
                stored.clear()
            }
        },
        browser = object : Browser {
            override suspend fun visit(page: (to: String) -> String) = website(page("app"))
        },
        files = files,
        raw = this,
    )

    init {
        on<ChooseRequest>("sync/Choose") {
            chosen = it.workspace_id
            Place(it.workspace_id)
        }
        on<HereRequest>("sync/Here") {
            val all = (answer("workspaces/List", ListRequest()) as WorkspaceList).items
            Place((all.find { it.id == chosen } ?: all.first { it.personal }).id)
        }
    }

    fun onRaw(path: String, answer: suspend (ByteArray) -> ByteArray) {
        rawAnswers[path] = answer
    }

    override suspend fun send(feature: String, method: String, payload: ByteArray): ByteArray {
        val path = "$feature/$method"
        val handler = rawAnswers[path] ?: throw Refused("no_answer_for_$path")
        return try {
            handler(payload)
        } finally {
            changed()
        }
    }

    override fun watch(feature: String, method: String, payload: ByteArray): Flow<Watched<ByteArray>> = changes.map {
        val path = "$feature/$method"
        try {
            val handler = rawAnswers[path] ?: throw Refused("no_answer_for_$path")
            Watched(handler(payload))
        } catch (refused: Refused) {
            Watched(problem = refused.key)
        }
    }.distinctUntilChanged()

    /** [path] is such as `notes/Create`. Throw [Refused] to refuse. */
    @Suppress("UNCHECKED_CAST")
    fun <Q : Any> on(path: String, answer: suspend (Q) -> Any) {
        answers[path] = { answer(it as Q) }
    }

    fun status(status: SyncStatus) {
        events.tell(Event(status = status))
        changed()
    }

    /** Something changed on another device. Whoever watches is told. */
    fun changed() = changes.update { it + 1 }

    /** What the app would get, without counting as asked by it. */
    suspend fun answer(path: String, request: Any): Any = (answers[path] ?: throw Refused("no_answer_for_$path"))(request)

    inline fun <reified Q : Any> asked(): List<Q> = requests.filterIsInstance<Q>()

    @Suppress("UNCHECKED_CAST")
    override suspend fun <Q : Any, R : Any> call(
        feature: String,
        method: String,
        request: Q,
        encode: ProtoAdapter<Q>,
        decode: ProtoAdapter<R>,
    ): R {
        requests += request
        return try {
            answer("$feature/$method", request) as R
        } finally {
            changed()
        }
    }

    /** Like the SDK, it only reports what is different, and keeps trying while it's offline. */
    @Suppress("UNCHECKED_CAST")
    override fun <Q : Any, R : Any> watch(
        feature: String,
        method: String,
        request: Q,
        encode: ProtoAdapter<Q>,
        decode: ProtoAdapter<R>,
    ): Flow<Watched<R>> = changes.map {
        try {
            Watched(answer("$feature/$method", request) as R)
        } catch (refused: Refused) {
            Watched(problem = refused.key)
        }
    }.distinctUntilChanged()
}
