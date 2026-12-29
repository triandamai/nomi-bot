package app.devtools

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.devtools.ui.Dev
import app.devtools.ui.DevText
import app.devtools.ui.Shapes
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long

/** An app with DevTools, for someone whose edit was refused a moment ago. */
class FakeDevTools : DevToolsConnection {
    private val answers = mutableMapOf<String, (JsonObject) -> String>()
    private val revision = MutableStateFlow(0)
    override val device = "This Mac (desktop)"
    override val status = MutableStateFlow(DevToolsStatus())
    override val preferences = object : DevToolsPreferences {
        private val kept = mutableMapOf<String, String>()
        override fun all() = kept.toMap()
        override fun read(key: String) = kept[key]
        override fun write(key: String, value: String?) {
            if (value == null) kept.remove(key) else kept[key] = value
        }
        override fun clear() = kept.clear()
    }
    val asked = mutableListOf<Pair<String, JsonObject>>()

    private val conflict = """{"id":5,"timestamp_ms":1798600866000,"duration_ms":212,"method":"POST","url":"http://localhost:8090/api/notes/Update","path":"notes/Update","command_id":"019a-77c1","status_code":409,"state":"error","error":"version_conflict","request_headers":[{"name":"authorization","value":"Bearer eyJhbG…"},{"name":"content-type","value":"application/x-protobuf"}],"response_headers":[{"name":"content-type","value":"application/x-protobuf"}],"request_size":642,"response_size":318,"request_body":"1: \"note-9\"\n2: 14\n3: \"Supplier call\"","response_body":"1: \"version_conflict\"","mock_id":0,"links":["notes/note-9"]}"""
    private val pulled = """{"id":7,"timestamp_ms":1798600867000,"duration_ms":84,"method":"POST","url":"http://localhost:8090/api/realtime/Changes","path":"realtime/Changes","command_id":"","status_code":200,"state":"ok","error":"","request_size":40,"response_size":1190,"request_body":"1: \"ws-1\"\n2: 41","response_body":"1 {\n  1: 42\n  2: \"notes\"\n}","mock_id":0,"changed":[{"feature":"notes","id":"note-9","version":15,"deleted":false}],"links":["notes/note-9","ws-1#42"]}"""
    private val listed = """{"id":2,"timestamp_ms":1798600812000,"duration_ms":1400,"method":"POST","url":"http://localhost:8090/api/workspaces/List","path":"workspaces/List","command_id":"","status_code":200,"state":"ok","error":"","request_size":0,"response_size":2202010,"request_body":"","response_body":"1 {\n  1: \"ws-1\"\n  2: \"Toko Melati\"\n}","mock_id":0,"links":[]}"""
    private val offline = """{"id":1,"timestamp_ms":1798600810000,"duration_ms":4,"method":"POST","url":"http://localhost:8090/api/files/Upload","path":"files/Upload","command_id":"","status_code":0,"state":"error","error":"offline","request_size":64,"response_size":0,"request_body":"1: \"file-1\"","response_body":"","mock_id":2,"links":[]}"""

    var requests = listOf(pulled, conflict, listed, offline)
    var live = listOf(
        """{"id":6,"timestamp_ms":1798600866500,"kind":"message","topic":"workspace/ws-1/events","summary":"Incoming publish (38 B)","payload":"1: 42","payload_size":38,"links":["ws-1#42"]}""",
        """{"id":4,"timestamp_ms":1798600818500,"kind":"connected","topic":"users/u-1, workspace/ws-1/events","summary":"Subscribed (2 topics)","payload":"","payload_size":0,"links":[]}""",
        """{"id":3,"timestamp_ms":1798600817000,"kind":"error","topic":"","summary":"Connection lost: timed out","payload":"","payload_size":0,"reason":"timeout","links":[]}""",
    )
    var connection = connected()
    var mocksOn = true
    var mocks = listOf<String>()
    var rows = listOf(
        """{"values":["9","notes","note-9","ws-1","14","15"],"state":"conflict"}""",
        """{"values":["8","notes","note-12","ws-1","0","0"],"state":"waiting"}""",
        """{"values":["7","notes","note-8","ws-1","11","11"],"state":"synced"}""",
    )

    init {
        preferences.write("theme", "dark")
        preferences.write("language", "en")
        status(online = true)
        answer("ListHttp") { list(requests) }
        answer("ClearHttp") { requests = emptyList(); "{}" }
        answer("ListRealtime") { """{"connection":$connection,"items":[${live.joinToString()}]}""" }
        answer("RetryRealtime") { connection = connected(); "{}" }
        answer("ClearRealtime") { live = emptyList(); "{}" }
        answer("ListTables") {
            """{"has_database":true,"path":"/data/user-1.db","tables":[{"name":"records","row_count":42},{"name":"outbox","row_count":1},{"name":"places","row_count":2}]}"""
        }
        answer("ReadTable") {
            if (it.text("table") == "outbox") {
                """{"columns":["rowid","id","command_id","feature","method","workspace_id","entity_id","payload","attempts"],"rows":[{"values":["1","1","019a-77c4","notes","Create","ws-1","note-12","96 B","2"],"state":""}]}"""
            } else {
                """{"columns":["rowid","feature","id","workspace_id","version","foreign_version"],"rows":[${rows.joinToString()}]}"""
            }
        }
        answer("ClearTable") { rows = emptyList(); "{}" }
        answer("DeleteRow") { rows = rows.drop(1); "{}" }
        answer("RunSql") {
            when {
                it.text("sql").startsWith("SELEC ") -> """{"error":"near SELEC: syntax error"}"""
                it.text("sql").startsWith("SELECT") -> """{"columns":["id","version"],"rows":[{"values":["note-9","14"]},{"values":["note-12","0"]}],"duration_ms":4}"""
                it.flag("confirmed") -> """{"affected_rows":3}"""
                else -> """{"needs_confirmation":true}"""
            }
        }
        answer("ListMocks") { """{"on":$mocksOn,"items":[${mocks.joinToString()}]}""" }
        answer("SaveMock") {
            when {
                it.text("path") == "notes" -> """{"problem":"path"}"""
                it.text("body") == "broken" -> """{"problem":"body","line":1}"""
                it.text("reply") == "success" && it.text("path") == "notes/Update" && !it.flag("confirmed") -> """{"needs_confirmation":true}"""
                else -> {
                    val id = it.number("id").takeIf { id -> id > 0 } ?: 9
                    mocks = listOf(mock(id, it.text("path"), it.text("reply"), it.text("error"), body = it.text("body"), delay = it.number("delay_ms")))
                    """{"id":$id}"""
                }
            }
        }
        answer("SetMock") { "{}" }
        answer("SetMocks") { mocksOn = it.flag("on"); "{}" }
        answer("DeleteMock") { mocks = emptyList(); "{}" }
    }

    fun withMocks() = apply {
        mocks = listOf(
            mock(1, "notes/Update", "error", "version_conflict", used = 3),
            mock(2, "files/Upload", "offline", used = 1),
            mock(3, "workspaces/List", "success", body = "1: \"ws-1\"", delay = 3000, on = false),
        )
    }

    fun nothingYet() = apply {
        requests = emptyList()
        live = emptyList()
        connection = "{}"
        status(online = false)
    }

    fun status(online: Boolean) {
        status.value = DevToolsStatus(signedIn = true, online = online, unsent = 1, problems = 1)
    }

    /** Something changed that wasn't asked for here. */
    fun changed() = revision.update { it + 1 }

    fun lost() = apply {
        val now = System.currentTimeMillis()
        connection = """{"state":"waiting","address":"localhost:1883","topics":$TOPICS,"retry_at_ms":${now + 60_000},"reason":"timeout"}"""
        status(online = false)
    }

    /** A message that just came in. */
    fun message(id: Long) {
        live = listOf(live.last { "Incoming" in it }.replace("\"id\":6", "\"id\":$id")) + live
        changed()
    }

    private fun connected(): String {
        val now = System.currentTimeMillis()
        return """{"state":"online","address":"localhost:1883","topics":$TOPICS,"since_ms":${now - 200_000},"renews_at_ms":${now + 750_000}}"""
    }

    fun last(method: String) = asked.last { it.first == method }.second

    private fun mock(id: Long, path: String, reply: String, error: String = "", body: String = "", delay: Long = 0, used: Int = 0, on: Boolean = true) =
        """{"id":$id,"path":"$path","reply":"$reply","error":"$error","body":${Json.encodeToString(body)},"delay_ms":$delay,"on":$on,"used":$used}"""

    private fun list(items: List<String>) = """{"items":[${items.joinToString()}]}"""

    private fun answer(method: String, answer: (JsonObject) -> String) {
        answers[method] = answer
    }

    override suspend fun ask(method: String, request: String): String {
        val fields = if (request.isEmpty()) JsonObject(emptyMap()) else Json.parseToJsonElement(request).jsonObject
        asked += method to fields
        return answers.getValue(method)(fields).also { changed() }
    }

    override fun watch(method: String): Flow<String> = revision.map { answers.getValue(method)(JsonObject(emptyMap())) }

    /** A small app, to see that it can still be used. */
    @Composable
    fun App() = Column(Modifier.fillMaxSize().padding(16.dp)) {
        DevText("Notes", style = Dev.large)
        Column(Modifier.padding(top = 16.dp).fillMaxWidth().border(1.dp, Dev.colors.border, Shapes.medium).clickable { taps++ }.padding(16.dp)) {
            DevText("Shelf labels", style = Dev.title)
            DevText("Print 40 more before the weekend rush", style = Dev.small)
        }
    }

    var taps = 0
}

fun JsonObject.text(name: String) = getValue(name).jsonPrimitive.content
fun JsonObject.number(name: String) = getValue(name).jsonPrimitive.long
fun JsonObject.flag(name: String) = get(name)?.jsonPrimitive?.boolean ?: false

private const val TOPICS = """["workspace/ws-1/events","users/u-1"]"""
