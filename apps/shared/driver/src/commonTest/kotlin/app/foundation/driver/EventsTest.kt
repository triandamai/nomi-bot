package app.foundation.driver

import app.foundation.proto.sync.CommandState
import app.foundation.proto.sync.CommandUpdate
import app.foundation.proto.sync.Event
import app.foundation.proto.sync.Refusal
import app.foundation.proto.sync.SyncStatus
import app.foundation.proto.sync.WatchUpdate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest

class EventsTest {
    private val events = Events()

    private fun command(id: String, state: CommandState) = events.tell(Event(command = CommandUpdate(id = id, state = state)))
    private fun watched(id: String, problem: String) = events.tell(Event(watch = WatchUpdate(id = id, refusal = Refusal(key = problem))))

    @Test
    fun a_command_is_answered_by_the_first_report_about_it() = runTest {
        val answer = async {
            events.first("1") {
                // Even one that comes before sending has returned.
                command("2", CommandState.COMMAND_STATE_REFUSED)
                command("1", CommandState.COMMAND_STATE_SAVED)
                command("1", CommandState.COMMAND_STATE_DONE)
            }
        }
        assertEquals(CommandState.COMMAND_STATE_SAVED, answer.await().state)
        command("1", CommandState.COMMAND_STATE_DONE)
    }

    @Test
    fun a_busy_screen_gets_only_the_newest_and_then_stops_watching() = runTest {
        val seen = mutableListOf<String?>()
        var stopped = false
        val screen = launch {
            events.all("1", start = { watched("1", "first") }, stop = { stopped = true }).collect {
                seen += it.refusal?.key
                delay(100)
            }
        }
        runCurrent()
        watched("1", "second")
        watched("2", "other")
        watched("1", "third")
        advanceTimeBy(1_000)
        assertEquals(listOf<String?>("first", "third"), seen)
        screen.cancel()
        runCurrent()
        assertTrue(stopped)
        watched("1", "late")
        assertEquals(2, seen.size)
    }

    @Test
    fun a_screen_that_closes_before_the_first_answer_stops_watching() = runTest {
        var stopped = false
        val screen = launch {
            launch { events.all("1", start = {}, stop = { stopped = true }).collect {} }
            awaitCancellation()
        }
        runCurrent()
        screen.cancel()
        runCurrent()
        assertTrue(stopped)
    }

    @Test
    fun the_last_status_is_kept() {
        assertEquals(false, events.status.value.signed_in)
        events.tell(Event(status = SyncStatus(signed_in = true, unsent = 2)))
        assertEquals(2, events.status.value.unsent)
    }
}
