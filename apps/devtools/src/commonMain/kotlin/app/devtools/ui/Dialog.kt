package app.devtools.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import app.devtools.resources.Res
import app.devtools.resources.close_this
import org.jetbrains.compose.resources.stringResource

/** A question or a small task: a sheet from below on a phone, a dialog in the middle on a wide screen. */
@Composable
internal fun DevDialog(
    title: String,
    onClose: () -> Unit,
    actions: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val close by rememberUpdatedState(onClose)
    // Drawn over the system bars, so the sheet can reach the edge.
    Dialog(onClose, wholeScreen) {
        NoSystemScrim()
        BoxWithConstraints(
            Modifier.fillMaxSize().background(Dev.colors.scrim)
                // Not `clickable`, which a screen reader would find as a button around everything.
                .pointerInput(Unit) { detectTapGestures { close() } },
        ) {
            val sheet = maxWidth < 600.dp
            val shape = if (sheet) Shapes.sheet else Shapes.large
            Column(
                Modifier
                    .align(if (sheet) Alignment.BottomCenter else Alignment.Center)
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                    .imePadding()
                    .then(if (sheet) Modifier.fillMaxWidth() else Modifier.width(440.dp).padding(16.dp))
                    .shadow(24.dp, shape, ambientColor = Dev.colors.shadow, spotColor = Dev.colors.shadow)
                    .clip(shape)
                    .background(Dev.colors.elevated)
                    .border(1.dp, Dev.colors.border, shape)
                    // So that a tap inside doesn't close it.
                    .pointerInput(Unit) { detectTapGestures {} }
                    .semantics { paneTitle = title }
                    .then(
                        if (sheet) {
                            Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom))
                        } else {
                            Modifier
                        },
                    ),
            ) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    DevText(title, Modifier.weight(1f).semantics { heading() }, style = Dev.large)
                    DevIconButton(Icons.Close, stringResource(Res.string.close_this), onClose)
                }
                Column(
                    Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).fillMaxWidth()
                        .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                    content = content,
                )
                if (actions != null) {
                    DevDivider()
                    DevActions(Modifier.padding(16.dp), actions)
                }
            }
        }
    }
}
