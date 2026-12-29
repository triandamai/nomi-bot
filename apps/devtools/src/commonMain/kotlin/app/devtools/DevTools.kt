package app.devtools

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.DevTheme
import app.devtools.ui.DevToolsTheme
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.stringResource

/** From this width of the app, DevTools floats in it instead of covering it with a sheet. */
private val WideApp = 840.dp

/**
 * Wraps an [app] and lies over it: a button at the edge, and what it opens. For debug builds only.
 *
 * It keeps its state for as long as it is on screen, so put it around everything, sign-in included.
 *
 * @param language Of the app, such as `en`. DevTools speaks the language the app has set, and reads its texts again when this changes.
 * @param ownWindow On a computer DevTools opens in a window of its own. Without, it floats inside the app.
 */
@Composable
fun DevTools(
    connection: DevToolsConnection,
    theme: DevToolsTheme = DevToolsTheme.System,
    language: String? = null,
    ownWindow: Boolean = ownWindows,
    app: @Composable () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val model = remember(connection) { DevToolsModel(connection, scope) }
    val state by model.state.collectAsState()
    /** Someone went on in the app while a window of DevTools is inside it. */
    var left by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize()) {
        Box(
            Modifier.fillMaxSize().pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) if (awaitPointerEvent(PointerEventPass.Initial).type == PointerEventType.Press) left = true
                }
            },
        ) { app() }
        DevTheme(theme, language) {
            if (ownWindow) OwnWindows(state, model) else InsideApp(state, model, left) { left = false }
            if (!state.open && !state.watching && !state.hidden) DevToolsButton(state, model)
        }
    }
}

@Composable
private fun InsideApp(state: DevToolsState, actions: DevToolsActions, left: Boolean, onReturn: () -> Unit) {
    LaunchedEffect(state.open) { onReturn() }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= WideApp
        if (!wide) Sheet(state, actions)
        if (wide && state.open) InAppWindow(state, actions, left, onReturn)
        if (state.watching) FloatingWatcher(state, actions)
        FadeHint(shown = wide && state.open && left)
    }
    Questions(state, actions)
}

@Composable
private fun OwnWindows(state: DevToolsState, actions: DevToolsActions) {
    val title = stringResource(Res.string.devtools_title)
    val inApp = LocalWindowInfo.current.isWindowFocused
    var pointed by remember { mutableStateOf(false) }
    val faded = inApp && !pointed
    if (state.open) {
        OwnWindow(title, state.window, WindowWidth, WindowHeight, resizable = true, actions::moveWindow, actions::close) { bar, corner ->
            WindowContent(
                state,
                actions,
                faded,
                bar,
                corner,
                Modifier.fillMaxSize().pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            when (awaitPointerEvent(PointerEventPass.Initial).type) {
                                PointerEventType.Exit -> pointed = false
                                PointerEventType.Release -> Unit
                                else -> pointed = true
                            }
                        }
                    }
                },
            )
            Questions(state, actions)
        }
    }
    if (state.watching) {
        val watcher = stringResource(Res.string.watcher)
        OwnWindow(watcher, state.watcherWindow, WatcherWidth, WatcherHeight, resizable = false, actions::moveWatcherWindow, actions::stopWatching) { bar, _ ->
            Watcher(state, actions, bar)
        }
    }
    FadeHint(shown = state.open && faded)
}

/** Says once why the window is hard to read now. */
@Composable
private fun FadeHint(shown: Boolean) {
    var told by remember { mutableStateOf(false) }
    if (!shown || told) return
    LaunchedEffect(Unit) {
        delay(4_000)
        told = true
    }
    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(16.dp), contentAlignment = Alignment.TopCenter) {
        Hint(stringResource(Res.string.fades))
    }
}
