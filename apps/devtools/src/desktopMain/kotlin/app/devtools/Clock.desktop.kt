package app.devtools

import java.util.TimeZone

internal actual fun aheadOfUtcMs(atMs: Long): Long = TimeZone.getDefault().getOffset(atMs).toLong()
