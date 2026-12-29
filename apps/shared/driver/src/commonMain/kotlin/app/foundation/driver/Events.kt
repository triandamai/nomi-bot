package app.foundation.driver

import app.foundation.proto.sync.CommandUpdate
import app.foundation.proto.sync.Event
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.sync.WatchUpdate
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.update

/**
 * Brings what the SDK reports to whoever waits for it. [tell] is called on the SDK's threads, and
 * only hands over: the waiting coroutine goes on where it belongs.
 */
class Events {
    private val lastStatus = MutableStateFlow(SyncStatus())
    private val commands = MutableStateFlow(emptyMap<String, CompletableDeferred<CommandUpdate>>())
    private val watches = MutableStateFlow(emptyMap<String, Channel<WatchUpdate>>())

    internal val status = lastStatus.asStateFlow()

    fun tell(event: Event) {
        event.status?.let { lastStatus.value = it }
        // The first report says that it's done, on this device or on the server. Nobody waits longer.
        event.command?.let { commands.value[it.id]?.complete(it) }
        event.watch?.let { watches.value[it.id]?.trySend(it) }
    }

    /** Sends the command [id], and gives the first thing that is reported about it. */
    internal suspend fun first(id: String, send: () -> Unit): CommandUpdate {
        val report = CompletableDeferred<CommandUpdate>()
        commands.update { it + (id to report) }
        try {
            send()
            return report.await()
        } finally {
            commands.update { it - id }
        }
    }

    /** Everything that is reported to the watch [id]. Who is slow gets only the newest. */
    internal fun all(id: String, start: () -> Unit, stop: () -> Unit): Flow<WatchUpdate> = flow {
        val reports = Channel<WatchUpdate>(Channel.CONFLATED)
        watches.update { it + (id to reports) }
        try {
            start()
            for (report in reports) emit(report)
        } finally {
            stop()
            watches.update { it - id }
        }
    }
}
