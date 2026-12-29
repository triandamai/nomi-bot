package app.devtools

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

internal interface DevToolsActions {
    fun open()
    fun close()
    fun setFull(full: Boolean)
    fun hide()
    fun moveButton(place: ButtonPlace)
    fun moveWindow(place: WindowPlace)
    fun moveWatcherWindow(place: WindowPlace)
    fun dismissNews()
    fun selectTab(tab: DevToolsTab)

    fun setFilter(filter: ActivityFilter)
    fun setSearch(query: String?)
    fun select(id: Long?)
    fun clearActivity()

    fun watch()
    fun stopWatching()
    /** From the watcher to all live updates. */
    fun expandWatcher()
    fun openMessage(id: Long)
    fun moveWatcher(place: ButtonPlace)
    fun pause(paused: Boolean)
    fun watchTopic(topic: String, on: Boolean)
    fun retryLive()
    /** From a live update to where its records are kept. */
    fun openTable(name: String)

    fun newMock()
    fun mockRequest(request: HttpLogItem)
    fun editMock(id: Long)
    fun changeMock(draft: MockDraft?)
    fun saveMock()
    fun deleteMock(id: Long)
    fun setMock(id: Long, on: Boolean)
    fun setMocks(on: Boolean)

    fun changePreference(draft: PreferenceDraft?)
    fun savePreference()
    fun deletePreference(key: String)
    fun openStorage(page: StoragePage?)
    fun setSql(sql: String)
    fun runSql()

    fun ask(question: Question?)
    fun confirm(question: Question)
}

/** The only one that talks to the app. */
internal class DevToolsModel(private val connection: DevToolsConnection, private val scope: CoroutineScope) : DevToolsActions {
    private val json = Json { ignoreUnknownKeys = true }

    /** Errors that have been shown beside the button. Null before the first list. */
    private var announced: MutableSet<Long>? = null

    private val _state = MutableStateFlow(
        DevToolsState(
            button = readPlace(BUTTON) ?: ButtonPlace(),
            window = readWindow(WINDOW),
            watcher = readPlace(WATCHER) ?: ButtonPlace(height = 0.85f),
            watcherWindow = readWindow(WATCHER_WINDOW),
            deviceLabel = connection.device,
            preferences = readPreferences(),
        ),
    )
    val state: StateFlow<DevToolsState> = _state.asStateFlow()

    init {
        scope.launch {
            connection.status.collect { status ->
                _state.update {
                    it.copy(signedIn = status.signedIn, online = status.online, unsent = status.unsent, problems = status.problems)
                }
            }
        }
        watch<HttpLogListPayload>("ListHttp") { list ->
            val news = newsIn(list.items)
            _state.update { it.copy(httpLogs = list.items, news = if (it.open) null else news ?: it.news) }
        }
        watch<RealtimeLogListPayload>("ListRealtime") { list -> _state.update { it.copy(realtimeLogs = list.items, connection = list.connection) } }
        watch<MockList>("ListMocks") { list -> _state.update { it.copy(mocksOn = list.on, mocks = list.items) } }
        watch<TableListPayload>("ListTables") { list ->
            _state.update {
                val page = it.storagePage
                val gone = !list.hasDatabase || page is StoragePage.Table && list.tables.none { table -> table.name == page.name }
                it.copy(
                    hasDatabase = list.hasDatabase,
                    databasePath = list.path,
                    tables = list.tables,
                    storagePage = if (gone) null else page,
                )
            }
        }
    }

    /** The newest error that wasn't there before. The first list is what happened before DevTools looked. */
    private fun newsIn(items: List<HttpLogItem>): HttpLogItem? {
        val failed = items.filter { it.failed }
        val known = announced ?: return null.also { announced = failed.mapTo(mutableSetOf()) { it.id } }
        return failed.filter { known.add(it.id) }.maxByOrNull { it.id }
    }

    override fun open() {
        _state.update { it.copy(open = true, watching = false, news = null, preferences = readPreferences()) }
    }

    override fun close() {
        _state.update {
            val seen = it.timeline.filter { entry -> entry.failed }.mapTo(mutableSetOf()) { entry -> entry.id }
            it.copy(open = false, full = false, selectedId = null, news = null, seenErrors = seen)
        }
    }

    override fun setFull(full: Boolean) = _state.update { it.copy(full = full) }

    /** This object lasts as long as the app does. */
    override fun hide() = _state.update { it.copy(open = false, hidden = true) }

    override fun moveButton(place: ButtonPlace) {
        writePlace(BUTTON, place)
        _state.update { it.copy(button = place) }
    }

    override fun moveWindow(place: WindowPlace) {
        writeWindow(WINDOW, place)
        _state.update { it.copy(window = place) }
    }

    override fun moveWatcherWindow(place: WindowPlace) {
        writeWindow(WATCHER_WINDOW, place)
        _state.update { it.copy(watcherWindow = place) }
    }

    override fun dismissNews() = _state.update { it.copy(news = null) }

    override fun selectTab(tab: DevToolsTab) = _state.update { it.copy(tab = tab, preferences = readPreferences()) }

    // Activity

    override fun setFilter(filter: ActivityFilter) = _state.update { it.copy(filter = filter) }

    override fun setSearch(query: String?) = _state.update { it.copy(search = query, full = it.full || query != null) }

    override fun select(id: Long?) = _state.update { it.copy(selectedId = id, full = it.full || id != null) }

    override fun clearActivity() = work {
        send("ClearHttp")
        send("ClearRealtime")
        _state.update { it.copy(selectedId = null) }
    }

    // Live updates

    override fun watch() = _state.update { it.copy(open = false, full = false, selectedId = null, news = null, watching = true) }

    override fun stopWatching() = _state.update { it.copy(watching = false) }

    override fun expandWatcher() {
        open()
        _state.update { it.copy(tab = DevToolsTab.Activity, filter = ActivityFilter.Live, search = null, selectedId = null, full = true) }
    }

    override fun openMessage(id: Long) {
        expandWatcher()
        select(id)
    }

    override fun moveWatcher(place: ButtonPlace) {
        writePlace(WATCHER, place)
        _state.update { it.copy(watcher = place) }
    }

    override fun pause(paused: Boolean) = _state.update { it.copy(pausedAt = if (paused) it.realtimeLogs.maxOfOrNull { entry -> entry.id } ?: 0 else null) }

    override fun watchTopic(topic: String, on: Boolean) =
        _state.update { it.copy(ignoredTopics = if (on) it.ignoredTopics - topic else it.ignoredTopics + topic) }

    override fun retryLive() = work { send("RetryRealtime") }

    override fun openTable(name: String) {
        selectTab(DevToolsTab.Storage)
        openStorage(StoragePage.Table(name))
    }

    // Mocks

    override fun newMock() = edit(MockDraft())

    override fun mockRequest(request: HttpLogItem) {
        val known = request.error in MockErrors
        edit(
            MockDraft(
                // There is one for each path, so this one changes it.
                id = _state.value.mocks.find { it.path == request.path }?.id ?: 0,
                path = request.path,
                reply = when {
                    !request.failed -> MockReply.Success
                    request.error == "offline" -> MockReply.Offline
                    else -> MockReply.Error
                },
                error = if (known) request.error else MockErrors.first(),
                body = if (request.failed) _state.value.realReply(request.path).orEmpty() else request.responseBody,
                copiedAtMs = request.timestampMs,
            ),
        )
    }

    override fun editMock(id: Long) {
        val mock = _state.value.mocks.find { it.id == id } ?: return
        edit(
            MockDraft(
                id = mock.id,
                path = mock.path,
                reply = mock.reply,
                error = mock.error.ifEmpty { MockErrors.first() },
                body = mock.body,
                delayMs = mock.delayMs,
            ),
        )
    }

    private fun edit(draft: MockDraft) =
        _state.update { it.copy(tab = DevToolsTab.Mocks, draft = draft, full = true) }

    override fun changeMock(draft: MockDraft?) = _state.update { it.copy(draft = draft) }

    override fun saveMock() = saveMock(confirmed = false)

    private fun saveMock(confirmed: Boolean) = work {
        val draft = _state.value.draft ?: return@work
        val body = SaveMockBody(
            id = draft.id,
            path = draft.path.trim(),
            reply = draft.reply,
            error = if (draft.reply == MockReply.Error) draft.error else "",
            body = if (draft.reply == MockReply.Success) draft.body else "",
            delayMs = draft.delayMs,
            confirmed = confirmed,
        )
        val saved = json.decodeFromString<MockSaved>(send("SaveMock", json.encodeToString(body)))
        _state.update {
            when {
                saved.needsConfirmation -> it.copy(question = Question.FakeSave)
                saved.problem.isNotEmpty() -> it.copy(draft = draft.copy(problem = saved.problem, line = saved.line))
                else -> it.copy(draft = null)
            }
        }
    }

    override fun deleteMock(id: Long) = work {
        send("DeleteMock", json.encodeToString(DeleteMockBody(id)))
        _state.update { it.copy(draft = null) }
    }

    override fun setMock(id: Long, on: Boolean) = work { send("SetMock", json.encodeToString(SetMockBody(id, on))) }

    override fun setMocks(on: Boolean) = work { send("SetMocks", json.encodeToString(SetMocksBody(on))) }

    // Storage

    override fun changePreference(draft: PreferenceDraft?) = _state.update { it.copy(preference = draft) }

    override fun savePreference() {
        val draft = _state.value.preference ?: return
        val key = draft.key.trim()
        if (key.isEmpty()) return
        connection.preferences.write(key, draft.value)
        _state.update { it.copy(preference = null, preferences = readPreferences()) }
    }

    override fun deletePreference(key: String) {
        connection.preferences.write(key, null)
        _state.update { it.copy(preference = null, preferences = readPreferences()) }
    }

    override fun openStorage(page: StoragePage?) {
        _state.update { it.copy(storagePage = page, tableResult = null, failed = false, full = it.full || page != null) }
        if (page is StoragePage.Table) loadTable(page.name)
    }

    override fun setSql(sql: String) = _state.update { it.copy(sql = sql) }

    override fun runSql() = runSql(_state.value.sql.trim(), confirmed = false)

    private fun runSql(sql: String, confirmed: Boolean) {
        if (sql.isEmpty()) return
        work {
            val result = json.decodeFromString<DbQueryResult>(send("RunSql", json.encodeToString(RunSqlBody(sql, confirmed))))
            _state.update {
                if (result.needsConfirmation) {
                    it.copy(question = Question.RunSql(sql))
                } else {
                    it.copy(sqlResult = result, earlierSql = (listOf(sql) + (it.earlierSql - sql)).take(EARLIER))
                }
            }
        }
    }

    private fun loadTable(name: String) = work {
        val result = json.decodeFromString<DbQueryResult>(send("ReadTable", json.encodeToString(ReadTableBody(name))))
        // Another table may have been opened meanwhile.
        _state.update { if (it.storagePage == StoragePage.Table(name)) it.copy(tableResult = result) else it }
    }

    override fun ask(question: Question?) = _state.update { it.copy(question = question) }

    override fun confirm(question: Question) {
        _state.update { it.copy(question = null) }
        when (question) {
            Question.FakeSave -> saveMock(confirmed = true)
            is Question.RunSql -> runSql(question.sql, confirmed = true)
            is Question.ClearPreferences -> {
                connection.preferences.clear()
                _state.update { it.copy(preferences = readPreferences()) }
            }
            is Question.ClearTable -> work {
                send("ClearTable", json.encodeToString(ClearTableBody(question.table)))
                loadTable(question.table)
            }
            is Question.DeleteRow -> work {
                send("DeleteRow", json.encodeToString(DeleteRowBody(question.table, question.rowid)))
                loadTable(question.table)
            }
        }
    }

    // The SDK and what is remembered

    private suspend fun send(method: String, body: String = ""): String =
        connection.ask(method, body)

    private fun work(work: suspend () -> Unit) {
        scope.launch {
            _state.update { it.copy(failed = false) }
            try {
                work()
            } catch (stopped: CancellationException) {
                throw stopped
            } catch (_: Exception) {
                _state.update { it.copy(failed = true) }
            }
        }
    }

    private inline fun <reified T> watch(method: String, crossinline show: (T) -> Unit) {
        scope.launch {
            connection.watch(method).collect { answer -> runCatching { json.decodeFromString<T>(answer) }.onSuccess { show(it) } }
        }
    }

    private fun readPreferences(): List<PersistEntry> =
        connection.preferences.all().entries.sortedBy { it.key }.map { (key, value) -> PersistEntry(key, value) }

    private fun readPlace(key: String): ButtonPlace? {
        val parts = connection.preferences.read(key)?.split(' ') ?: return null
        val side = Side.entries.find { it.name == parts[0] } ?: return null
        return ButtonPlace(side, parts.getOrNull(1)?.toFloatOrNull()?.coerceIn(0f, 1f) ?: return null)
    }

    private fun writePlace(key: String, place: ButtonPlace) = connection.preferences.write(key, "${place.side.name} ${place.height}")

    private fun readWindow(key: String): WindowPlace? {
        val numbers = connection.preferences.read(key)?.split(' ')?.mapNotNull { it.toIntOrNull() }
        return if (numbers?.size == 4) WindowPlace(numbers[0], numbers[1], numbers[2], numbers[3]) else null
    }

    private fun writeWindow(key: String, place: WindowPlace) =
        connection.preferences.write(key, "${place.x} ${place.y} ${place.width} ${place.height}")

    private companion object {
        const val BUTTON = "devtools_button"
        const val WINDOW = "devtools_window"
        const val WATCHER = "devtools_watcher"
        const val WATCHER_WINDOW = "devtools_watcher_window"
        const val EARLIER = 10
    }
}
