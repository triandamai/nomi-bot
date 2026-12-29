package app.devtools

import kotlinx.coroutines.flow.Flow

/** All that DevTools needs of the app it is in. Requests and answers are JSON, see `README.md`. */
interface DevToolsConnection {
    /** Such as `Pixel 9 (android)`. */
    val device: String
    val status: Flow<DevToolsStatus>
    val preferences: DevToolsPreferences

    /** Throws if it couldn't be done. */
    suspend fun ask(method: String, request: String): String

    /** The answer now, and again whenever it is different. */
    fun watch(method: String): Flow<String>
}

/** How syncing stands. */
data class DevToolsStatus(
    val signedIn: Boolean = false,
    val online: Boolean = false,
    val unsent: Int = 0,
    val problems: Int = 0,
)

/** What the app remembers on this device. DevTools keeps the place of its button and window there too. */
interface DevToolsPreferences {
    fun all(): Map<String, String>
    fun read(key: String): String?
    /** Null removes it. */
    fun write(key: String, value: String?)
    fun clear()
}
