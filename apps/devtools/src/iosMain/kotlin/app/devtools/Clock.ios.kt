package app.devtools

import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.alloc
import kotlinx.cinterop.convert
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.value
import platform.posix.localtime_r
import platform.posix.time_tVar
import platform.posix.tm

@OptIn(ExperimentalForeignApi::class)
internal actual fun aheadOfUtcMs(atMs: Long): Long = memScoped {
    val seconds = alloc<time_tVar>()
    seconds.value = (atMs / 1000).convert()
    val local = alloc<tm>()
    localtime_r(seconds.ptr, local.ptr)
    local.tm_gmtoff * 1000L
}
