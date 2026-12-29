package app.foundation.driver

import com.sun.net.httpserver.HttpServer
import java.awt.Desktop
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.URI
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull

/** Listens on this computer only, for as long as the visit takes. */
internal class DesktopBrowser(private val open: (URI) -> Unit = { Desktop.getDesktop().browse(it) }) : Browser {
    override suspend fun visit(page: (to: String) -> String): Map<String, String>? {
        val arrived = CompletableDeferred<Map<String, String>>()
        val server = HttpServer.create(InetSocketAddress(InetAddress.getByName("127.0.0.1"), 0), 0)
        val address = page(server.address.port.toString())
        server.createContext("/") { exchange ->
            val with = arrivedWith(exchange.requestURI.toString())
            exchange.use {
                // Browsers also ask for an icon.
                if (with.isEmpty()) {
                    it.sendResponseHeaders(404, -1)
                } else {
                    it.responseHeaders.add("Location", address.substringBefore('?') + "/done")
                    it.sendResponseHeaders(303, -1)
                }
            }
            if (with.isNotEmpty()) arrived.complete(with)
        }
        server.start()
        return try {
            runCatching { open(URI(address)) }.onFailure { throw Refused("no_browser") }
            withTimeoutOrNull(10.minutes) { arrived.await() }
        } finally {
            // A moment for the answer that is still on its way.
            server.stop(1)
        }
    }
}
