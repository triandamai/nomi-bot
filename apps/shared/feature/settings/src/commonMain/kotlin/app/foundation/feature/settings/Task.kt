package app.foundation.feature.settings

import app.foundation.driver.Refused
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * Something a person asked for that takes a moment. One at a time.
 *
 * @param show gets whether it's busy, and the key of what went wrong.
 */
internal class Task(private val scope: CoroutineScope, private val show: (busy: Boolean, failed: String?) -> Unit) {
    private var busy = false

    fun run(work: suspend () -> Unit) {
        if (busy) return
        tell(busy = true)
        scope.launch {
            try {
                work()
                tell(busy = false)
            } catch (refused: Refused) {
                tell(busy = false, refused.key)
            }
        }
    }

    fun forget() = show(busy, null)

    private fun tell(busy: Boolean, failed: String? = null) {
        this.busy = busy
        show(busy, failed)
    }
}
