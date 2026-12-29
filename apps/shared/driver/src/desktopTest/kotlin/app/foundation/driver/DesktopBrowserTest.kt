package app.foundation.driver

import java.net.ConnectException
import java.net.HttpURLConnection
import java.net.URI
import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlinx.coroutines.runBlocking

class DesktopBrowserTest {
    private val answers = mutableListOf<Pair<Int, String?>>()

    private fun get(address: String) {
        val connection = URI(address).toURL().openConnection() as HttpURLConnection
        connection.instanceFollowRedirects = false
        answers += connection.responseCode to connection.getHeaderField("Location")
    }

    @Test
    fun `hears what the website sends back, and then stops listening`() = runBlocking<Unit> {
        var port = ""
        val browser = DesktopBrowser { page ->
            port = page.query.substringAfter("to=")
            thread {
                get("http://127.0.0.1:$port/favicon.ico")
                get("http://127.0.0.1:$port/?code=abc-_1")
            }
        }
        assertEquals(mapOf("code" to "abc-_1"), browser.visit { "https://example.com/google?to=$it" })
        assertEquals(listOf(404 to null, 303 to "https://example.com/google/done"), answers)
        assertFailsWith<ConnectException> { get("http://127.0.0.1:$port/?code=late") }
    }

    @Test
    fun `without a browser it says so`() = runBlocking<Unit> {
        val refused = assertFailsWith<Refused> { DesktopBrowser { error("none") }.visit { "https://example.com/" } }
        assertEquals("no_browser", refused.key)
    }
}
