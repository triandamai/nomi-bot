package app.foundation.driver

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import kotlinx.coroutines.CompletableDeferred

/** The website sends people back to an address only this app opens. See the manifest. */
internal class AndroidBrowser(private val context: Context) : Browser {
    private var arrived: CompletableDeferred<Map<String, String>>? = null

    override suspend fun visit(page: (to: String) -> String): Map<String, String>? {
        val arrival = CompletableDeferred<Map<String, String>>().also { arrived = it }
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page("app"))).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            throw Refused("no_browser")
        }
        return arrival.await()
    }

    fun cameBack(address: String) {
        arrived?.complete(arrivedWith(address))
    }
}

/** Call it with every intent the activity gets. */
fun RunningDriver.cameBack(intent: Intent) {
    if (intent.action == Intent.ACTION_VIEW) intent.dataString?.let { (driver.browser as AndroidBrowser).cameBack(it) }
}
