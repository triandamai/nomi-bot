package app.devtools

/** How far this device's clock is ahead of UTC at that moment, summer time included. */
internal expect fun aheadOfUtcMs(atMs: Long): Long

/** Such as 09:41:07, on this device's clock. */
internal fun timeText(atMs: Long): String {
    val seconds = (atMs + aheadOfUtcMs(atMs)).floorDiv(1000L).mod(24L * 60 * 60)
    return listOf(seconds / 3600, seconds / 60 % 60, seconds % 60).joinToString(":") { it.toString().padStart(2, '0') }
}

internal fun durationText(ms: Long): String = if (ms < 1000) "$ms ms" else "${oneDecimal(ms, 1000)} s"

internal fun sizeText(bytes: Long): String = when {
    bytes < 1024 -> "$bytes B"
    bytes < 1024 * 1024 -> "${oneDecimal(bytes, 1024)} KB"
    else -> "${oneDecimal(bytes, 1024 * 1024)} MB"
}

private fun oneDecimal(amount: Long, unit: Long): String {
    val tenths = amount * 10 / unit
    return if (tenths % 10 == 0L) "${tenths / 10}" else "${tenths / 10}.${tenths % 10}"
}
