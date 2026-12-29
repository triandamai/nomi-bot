package app.devtools

import androidx.compose.runtime.Composable
import app.devtools.resources.*
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** What happened, in words. Null while it goes well. */
@Composable
internal fun HttpLogItem.problemText(): String? = when {
    !failed -> null
    error in MockErrors -> errorText(error)
    statusCode == 0 -> stringResource(if (mocked) Res.string.no_connection_retry else Res.string.no_connection)
    error == "offline" -> stringResource(Res.string.not_our_server)
    else -> stringResource(Res.string.refused_by_server)
}

@Composable
internal fun errorText(key: String): String = stringResource(
    when (key) {
        "version_conflict" -> Res.string.error_version_conflict
        "not_found" -> Res.string.error_not_found
        "limited" -> Res.string.error_limited
        "internal" -> Res.string.error_internal
        else -> Res.string.error_signed_out
    },
)

/** What the app does when it gets this answer. */
@Composable
internal fun effectText(key: String): String = stringResource(
    when (key) {
        "version_conflict" -> Res.string.effect_version_conflict
        "not_found" -> Res.string.effect_not_found
        "limited" -> Res.string.effect_limited
        "internal" -> Res.string.effect_internal
        else -> Res.string.effect_signed_out
    },
)

private val EDITS = setOf("Create", "Update", "Delete", "Restore")

/** What came of a failed request. Null if there is nothing useful to add. */
@Composable
internal fun HttpLogItem.outcomeText(): String? {
    val edit = path.substringAfter('/') in EDITS
    return when {
        !failed -> null
        edit && error == "version_conflict" -> stringResource(Res.string.outcome_conflict)
        edit && (statusCode == 0 || error in setOf("offline", "limited", "internal", "try_again")) -> stringResource(Res.string.outcome_waiting)
        edit && error == "not_found" -> stringResource(Res.string.outcome_refused)
        else -> null
    }
}

@Composable
internal fun HttpLogItem.statusText(): String = when {
    statusCode > 0 -> "$statusCode"
    else -> stringResource(Res.string.status_none)
}

@Composable
internal fun RealtimeLogItem.titleText(): String = when (kind) {
    "message" -> stringResource(if (topic.startsWith("workspace/")) Res.string.live_workspace else Res.string.live_account)
    "connected" -> {
        val topics = topic.split(", ").size
        pluralStringResource(Res.plurals.live_subscribed, topics, topics)
    }
    "connecting" -> stringResource(Res.string.live_connecting)
    "token_renew" -> stringResource(Res.string.live_renewing)
    else -> stringResource(Res.string.live_lost)
}

@Composable
internal fun RealtimeLogItem.detailText(): String = when (kind) {
    "message" -> "${stringResource(Res.string.live_message)}  ${sizeText(payloadSize)}"
    "connected" -> stringResource(Res.string.live_connected)
    "connecting", "token_renew" -> stringResource(Res.string.live_updates)
    "disconnected" -> stringResource(Res.string.live_paused)
    else -> lostText(reason)
}

/** Everything about a request, for a bug report. Tokens were taken out by the SDK. */
internal fun HttpLogItem.asText(): String = listOf(
    "$method $url",
    "${timeText(timestampMs)}  $statusCode $error  ${durationText(durationMs)}".trimEnd(),
    commandId.takeIf { it.isNotEmpty() }?.let { "command $it" },
    "\nRequest headers\n${requestHeaders.asText()}",
    "\nRequest body\n$requestBody",
    "\nResponse headers\n${responseHeaders.asText()}",
    "\nResponse body\n$responseBody",
).filterNotNull().joinToString("\n")

internal fun List<HeaderItem>.asText() = joinToString("\n") { "${it.name}: ${it.value}" }

/** One line for each entry, oldest first. Without what people wrote. */
internal fun DevToolsState.sessionLog(): String = timeline.asReversed().joinToString("\n") {
    val what = when (it) {
        is HttpLogItem -> listOf(it.method, it.path, it.statusCode, it.error, durationText(it.durationMs), if (it.mocked) "mock" else "")
        is RealtimeLogItem -> listOf("live", it.kind, it.summary)
    }
    "${timeText(it.timestampMs)}  ${what.joinToString(" ").replace(Regex(" +"), " ").trim()}"
}
