package app.devtools

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// What the SDK answers

/** A line in the timeline: a request or something the broker did. Newer ones have a higher id. */
internal sealed interface ActivityEntry {
    val id: Long
    val timestampMs: Long
    val links: List<String>
    val failed: Boolean
}

@Serializable
internal data class HeaderItem(
    val name: String = "",
    val value: String = "",
)

@Serializable
internal data class HttpLogItem(
    override val id: Long = 0,
    @SerialName("timestamp_ms") override val timestampMs: Long = 0,
    @SerialName("duration_ms") val durationMs: Long = 0,
    val method: String = "",
    val url: String = "",
    val path: String = "",
    @SerialName("command_id") val commandId: String = "",
    @SerialName("status_code") val statusCode: Int = 0,
    val state: String = "",
    val error: String = "",
    @SerialName("request_headers") val requestHeaders: List<HeaderItem> = emptyList(),
    @SerialName("response_headers") val responseHeaders: List<HeaderItem> = emptyList(),
    @SerialName("request_size") val requestSize: Long = 0,
    @SerialName("response_size") val responseSize: Long = 0,
    @SerialName("request_body") val requestBody: String = "",
    @SerialName("response_body") val responseBody: String = "",
    @SerialName("mock_id") val mockId: Long = 0,
    /** The records that a sync brought. */
    val changed: List<ChangedRecord> = emptyList(),
    override val links: List<String> = emptyList(),
) : ActivityEntry {
    override val failed get() = state == "error"
    val inFlight get() = state == "in_flight"
    val mocked get() = mockId != 0L

    /** Files go straight to storage, and faking a refresh would sign someone out. */
    val canMock get() = !path.startsWith("storage/") && path != "accounts/Refresh"
}

@Serializable
internal data class ChangedRecord(val feature: String = "", val id: String = "", val version: Long = 0, val deleted: Boolean = false)

@Serializable
internal data class RealtimeLogItem(
    override val id: Long = 0,
    @SerialName("timestamp_ms") override val timestampMs: Long = 0,
    val kind: String = "",
    val topic: String = "",
    val summary: String = "",
    val payload: String = "",
    @SerialName("payload_size") val payloadSize: Long = 0,
    /** Why it went wrong, for an `error`. */
    val reason: String = "",
    override val links: List<String> = emptyList(),
) : ActivityEntry {
    override val failed get() = kind == "error"
    val isMessage get() = kind == "message"
}

@Serializable
internal enum class LiveState {
    @SerialName("off") Off,
    @SerialName("connecting") Connecting,
    @SerialName("online") Online,
    @SerialName("waiting") Waiting,
}

/** How the connection for live updates is. */
@Serializable
internal data class LiveConnection(
    val state: LiveState = LiveState.Off,
    val address: String = "",
    val topics: List<String> = emptyList(),
    @SerialName("since_ms") val sinceMs: Long = 0,
    @SerialName("renews_at_ms") val renewsAtMs: Long = 0,
    @SerialName("retry_at_ms") val retryAtMs: Long = 0,
    val reason: String = "",
)

@Serializable
internal data class HttpLogListPayload(val items: List<HttpLogItem> = emptyList())

@Serializable
internal data class RealtimeLogListPayload(val connection: LiveConnection = LiveConnection(), val items: List<RealtimeLogItem> = emptyList())

@Serializable
internal data class MockItem(
    val id: Long = 0,
    val path: String = "",
    val reply: MockReply = MockReply.Error,
    val error: String = "",
    val body: String = "",
    @SerialName("delay_ms") val delayMs: Long = 0,
    val on: Boolean = false,
    val used: Int = 0,
)

@Serializable
internal enum class MockReply {
    @SerialName("success") Success,
    @SerialName("error") Error,
    @SerialName("offline") Offline,
}

@Serializable
internal data class MockList(val on: Boolean = true, val items: List<MockItem> = emptyList())

@Serializable
internal data class MockSaved(
    val id: Long = 0,
    val problem: String = "",
    val line: Int = 0,
    @SerialName("needs_confirmation") val needsConfirmation: Boolean = false,
)

@Serializable
internal data class TableSummary(
    val name: String = "",
    @SerialName("row_count") val rowCount: Long = 0,
)

@Serializable
internal data class TableListPayload(
    @SerialName("has_database") val hasDatabase: Boolean = false,
    val path: String = "",
    val tables: List<TableSummary> = emptyList(),
)

@Serializable
internal data class SqlRowItem(
    val values: List<String> = emptyList(),
    /** For a record: `synced`, `waiting`, `conflict` or `refused`. */
    val state: String = "",
)

@Serializable
internal data class DbQueryResult(
    val columns: List<String> = emptyList(),
    val rows: List<SqlRowItem> = emptyList(),
    @SerialName("affected_rows") val affectedRows: Long = 0,
    val error: String = "",
    @SerialName("duration_ms") val durationMs: Long = 0,
    @SerialName("needs_confirmation") val needsConfirmation: Boolean = false,
)

// What the SDK is asked

@Serializable
internal data class SaveMockBody(
    val id: Long,
    val path: String,
    val reply: MockReply,
    val error: String,
    val body: String,
    @SerialName("delay_ms") val delayMs: Long,
    val confirmed: Boolean,
)

@Serializable
internal data class SetMockBody(val id: Long, val on: Boolean)

@Serializable
internal data class SetMocksBody(val on: Boolean)

@Serializable
internal data class DeleteMockBody(val id: Long)

@Serializable
internal data class ReadTableBody(val table: String, val limit: Int = 100, val offset: Int = 0)

@Serializable
internal data class RunSqlBody(val sql: String, val confirmed: Boolean)

@Serializable
internal data class ClearTableBody(val table: String)

@Serializable
internal data class DeleteRowBody(val table: String, val rowid: Long)

// What is on screen

internal enum class DevToolsTab { Activity, Mocks, Storage }

internal enum class ActivityFilter { All, Requests, Live, Errors }

internal enum class Side {
    Left, Right;

    val other get() = if (this == Left) Right else Left
}

/** Where the button sticks to the edge. [height] is from 0 at the top to 1 at the bottom. */
internal data class ButtonPlace(val side: Side = Side.Right, val height: Float = 0.7f)

/** Where a window is and how big, in dp. On the computer's screen, or in the app if it stays inside. */
internal data class WindowPlace(val x: Int, val y: Int, val width: Int = WindowWidth, val height: Int = WindowHeight)

internal const val WindowWidth = 710
internal const val WindowHeight = 660

internal data class PersistEntry(val key: String, val value: String)

/** A preference being written. A new one can get another key. */
internal data class PreferenceDraft(val key: String = "", val value: String = "", val isNew: Boolean = true)

/** The refusals that can be faked, by the server's own names. */
internal val MockErrors = listOf("version_conflict", "not_found", "limited", "internal", "signed_out")

internal data class MockDraft(
    /** 0 for a new one. */
    val id: Long = 0,
    val path: String = "",
    val reply: MockReply = MockReply.Error,
    val error: String = MockErrors.first(),
    val body: String = "",
    val delayMs: Long = 0,
    /** When the request was sent that this was copied from. */
    val copiedAtMs: Long? = null,
    /** What is wrong: `path` or `body`. */
    val problem: String = "",
    /** Where in the body, counted from 1. */
    val line: Int = 0,
)

internal sealed interface StoragePage {
    data class Table(val name: String) : StoragePage
    data object Query : StoragePage
}

/** Asked before something that can't be undone. */
internal sealed interface Question {
    data class ClearTable(val table: String, val rows: Long) : Question
    data class DeleteRow(val table: String, val rowid: Long) : Question
    data class ClearPreferences(val count: Int) : Question
    data class RunSql(val sql: String) : Question
    data object FakeSave : Question
}

internal data class DevToolsState(
    val open: Boolean = false,
    /** On a phone: the sheet covers the screen instead of half of it. */
    val full: Boolean = false,
    val hidden: Boolean = false,
    val button: ButtonPlace = ButtonPlace(),
    /** Where the window was left. Null until it is moved. */
    val window: WindowPlace? = null,
    /** The small watcher floats over the app. */
    val watching: Boolean = false,
    val watcher: ButtonPlace = ButtonPlace(height = 0.85f),
    val watcherWindow: WindowPlace? = null,
    /** An error from a moment ago, shown beside the button. */
    val news: HttpLogItem? = null,
    /** The errors that were there when DevTools was last closed. */
    val seenErrors: Set<Long> = emptySet(),
    val tab: DevToolsTab = DevToolsTab.Activity,

    val signedIn: Boolean = false,
    val online: Boolean = false,
    val unsent: Int = 0,
    val problems: Int = 0,
    val deviceLabel: String = "",

    val httpLogs: List<HttpLogItem> = emptyList(),
    val realtimeLogs: List<RealtimeLogItem> = emptyList(),
    val connection: LiveConnection = LiveConnection(),
    /** The newest message when watching was paused. Null while it isn't. */
    val pausedAt: Long? = null,
    /** Topics whose messages aren't shown. */
    val ignoredTopics: Set<String> = emptySet(),
    val filter: ActivityFilter = ActivityFilter.All,
    /** Null while nothing is being searched. */
    val search: String? = null,
    val selectedId: Long? = null,

    val mocksOn: Boolean = true,
    val mocks: List<MockItem> = emptyList(),
    val draft: MockDraft? = null,

    val preferences: List<PersistEntry> = emptyList(),
    val preference: PreferenceDraft? = null,
    val hasDatabase: Boolean = false,
    val databasePath: String = "",
    val tables: List<TableSummary> = emptyList(),
    val storagePage: StoragePage? = null,
    /** Null while it loads. */
    val tableResult: DbQueryResult? = null,
    val sql: String = "",
    val sqlResult: DbQueryResult? = null,
    /** Newest first. */
    val earlierSql: List<String> = emptyList(),

    /** The last thing that was asked of the SDK didn't work. */
    val failed: Boolean = false,
    val question: Question? = null,
) {
    /** Newest first. */
    val timeline: List<ActivityEntry> by lazy { (httpLogs + realtimeLogs).sortedByDescending { it.id } }

    /** Which entries belong to the same change. */
    val changes: Map<Long, Long> by lazy { groupChanges(timeline) }

    val shownTimeline: List<ActivityEntry> by lazy { found.filter { it.isIn(filter) } }

    /** What matches the search. A window has no other filters. */
    val found: List<ActivityEntry> by lazy {
        val query = search.orEmpty().trim()
        timeline.filter { query.isEmpty() || it.contains(query) }
    }

    /** Messages of the watched topics, newest first. While paused, those from before. */
    val messages: List<RealtimeLogItem> by lazy {
        realtimeLogs.filter { it.isMessage && it.topic !in ignoredTopics && (pausedAt == null || it.id <= pausedAt) }.sortedByDescending { it.id }
    }

    val errorCount: Int by lazy { timeline.count { it.failed } }

    val newErrors: Int by lazy { timeline.count { it.failed && it.id !in seenErrors } }

    val selected: ActivityEntry? get() = selectedId?.let { id -> timeline.find { it.id == id } }

    val answeringMocks: Int get() = if (mocksOn) mocks.count { it.on } else 0

    /** The last real answer, to write a mock from. */
    fun realReply(path: String): String? =
        httpLogs.firstOrNull { it.path == path && it.state == "ok" && !it.mocked && it.responseBody.isNotEmpty() }?.responseBody

    /** The others of the same change, newest first. */
    fun sameChange(entry: ActivityEntry): List<ActivityEntry> {
        val change = changes[entry.id] ?: return emptyList()
        return timeline.filter { it.id != entry.id && changes[it.id] == change }
    }
}

private fun ActivityEntry.isIn(filter: ActivityFilter) = when (filter) {
    ActivityFilter.All -> true
    ActivityFilter.Requests -> this is HttpLogItem
    ActivityFilter.Live -> this is RealtimeLogItem
    ActivityFilter.Errors -> failed
}

private fun ActivityEntry.contains(query: String): Boolean {
    val texts = when (this) {
        is HttpLogItem -> listOf(path, url, method, statusCode.toString(), state, error, commandId, requestBody, responseBody)
        is RealtimeLogItem -> listOf(kind, topic, summary, payload)
    }
    return texts.any { it.contains(query, ignoreCase = true) }
}

/** The same record may be changed again later. That is another change. */
private const val SAME_CHANGE_MS = 10_000

/** Gives each entry that isn't alone the id of its change. */
internal fun groupChanges(entries: List<ActivityEntry>): Map<Long, Long> {
    val parents = mutableMapOf<Long, Long>()
    fun top(id: Long): Long {
        var at = id
        while (parents.getValue(at) != at) at = parents.getValue(at)
        return at
    }
    val lastWith = mutableMapOf<String, ActivityEntry>()
    for (entry in entries.sortedBy { it.id }) {
        parents[entry.id] = entry.id
        for (link in entry.links) {
            val before = lastWith.put(link, entry) ?: continue
            if (entry.timestampMs - before.timestampMs <= SAME_CHANGE_MS) parents[top(entry.id)] = top(before.id)
        }
    }
    return parents.keys.groupBy(::top).filterValues { it.size > 1 }.flatMap { (change, ids) -> ids.map { it to change } }.toMap()
}
