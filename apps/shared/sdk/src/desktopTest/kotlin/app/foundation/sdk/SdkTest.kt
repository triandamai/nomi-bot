package app.foundation.sdk

import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.io.path.createTempDirectory
import kotlin.test.Test
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

private class NoSecrets : SecretStore {
    override fun read(key: String): String? = null
    override fun write(key: String, value: String) = Unit
    override fun remove(key: String) = Unit
}

class SdkTest {
    private val events = LinkedBlockingQueue<String>()

    private fun sees(text: String) {
        while (true) {
            val event = assertNotNull(events.poll(10, TimeUnit.SECONDS), "nothing about $text")
            if (text in event) return
        }
    }

    @Test
    fun `commands and watches go in, and events come out`() {
        val listener = object : EventListener {
            override fun onEvent(event: ByteArray) {
                events += event.decodeToString()
            }
        }
        Sdk("http://localhost:1", createTempDirectory().toString(), NoSecrets(), listener).use { sdk ->
            sdk.send("command-1", "projects", "List", byteArrayOf())
            sees("command-1")
            sdk.watch("watch-1", "sync", "Status", byteArrayOf())
            sees("watch-1")
            sdk.unwatch("watch-1")
            sdk.send("command-2", "projects", "Nothing", byteArrayOf())
            sees("command-2")
            assertTrue(events.none { "watch-1" in it })
        }
    }
}
