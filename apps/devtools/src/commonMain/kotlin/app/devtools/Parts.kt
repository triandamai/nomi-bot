package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.devtools.resources.*
import app.devtools.ui.Dev
import app.devtools.ui.DevActions
import app.devtools.ui.DevDialog
import app.devtools.ui.DevDivider
import app.devtools.ui.DevIcon
import app.devtools.ui.DevIconButton
import app.devtools.ui.DevText
import app.devtools.ui.Icons
import app.devtools.ui.Shapes
import app.devtools.ui.Tone
import app.devtools.ui.code
import app.devtools.ui.colors
import app.devtools.ui.focusRing
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.stringResource

/** Puts text on the clipboard. */
@Composable
internal fun rememberCopy(): (String) -> Unit {
    @Suppress("DEPRECATION") // Its successor can't make a plain text entry in shared code yet.
    val clipboard = LocalClipboardManager.current
    return { clipboard.setText(AnnotatedString(it)) }
}

/** True for a moment after [times] changes, to say that something was copied. */
@Composable
internal fun justCopied(times: Int): Boolean {
    var just by remember { mutableStateOf(false) }
    LaunchedEffect(times) {
        just = times > 0
        delay(1_500)
        just = false
    }
    return just
}

@Composable
internal fun CopyIconButton(text: String, label: String, modifier: Modifier = Modifier) {
    val copy = rememberCopy()
    var times by remember { mutableStateOf(0) }
    val done = justCopied(times)
    DevIconButton(
        if (done) Icons.Check else Icons.Copy,
        if (done) stringResource(Res.string.copied) else label,
        onClick = { copy(text); times++ },
        modifier,
    )
}

/** An action written as a word, beside a title. */
@Composable
internal fun TextAction(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, tone: Tone = Tone.Accent) {
    Box(
        modifier
            .focusRing(Shapes.small)
            .clip(Shapes.small)
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 44.dp)
            .padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        DevText(text, style = Dev.smallTitle, color = tone.colors().second, maxLines = 1)
    }
}

/** Something a computer reads, with a button to copy it. */
@Composable
internal fun CodeBlock(title: String, text: String) {
    Column(Modifier.fillMaxWidth().background(Dev.colors.surface2, Shapes.medium)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(start = 12.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            DevText(title, Modifier.weight(1f).semantics { heading() }, style = Dev.smallTitle, color = Dev.colors.text2)
            if (text.isNotEmpty()) CopyIconButton(text, stringResource(Res.string.copy_what, title))
        }
        Box(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp)) {
            if (text.isEmpty()) {
                DevText(stringResource(Res.string.no_body), style = Dev.small, color = Dev.colors.text3)
            } else {
                SelectionContainer { DevText(text, style = Dev.small.code) }
            }
        }
    }
}

/** A name and what belongs to it. */
@Composable
internal fun Fact(name: String, value: String, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        DevText(name, style = Dev.small, color = Dev.colors.text3)
        DevText(value, style = Dev.small.code)
    }
}

/** A title above a list, with what can be done to it. */
@Composable
internal fun GroupHead(title: String, modifier: Modifier = Modifier, actions: @Composable () -> Unit = {}) {
    Row(modifier.fillMaxWidth().heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
        DevText(title, Modifier.weight(1f).semantics { heading() }, style = Dev.smallTitle, color = Dev.colors.text2)
        // Their own padding would end them short of what is below.
        Row(Modifier.offset(x = 8.dp)) { actions() }
    }
}

/** One of several small filters. */
@Composable
internal fun FilterChip(text: String, on: Boolean, onClick: () -> Unit, count: Int = 0) {
    val label = if (count > 0) "$text, $count" else text
    Box(
        Modifier
            .focusRing(Shapes.pill)
            .clip(Shapes.pill)
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 44.dp)
            .semantics(mergeDescendants = true) {
                contentDescription = label
                selected = on
            },
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .background(if (on) Dev.colors.text else Color.Transparent, Shapes.pill)
                .border(1.dp, if (on) Color.Transparent else Dev.colors.borderStrong, Shapes.pill)
                .padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            DevText(text, style = Dev.smallTitle, color = if (on) Dev.colors.surface else Dev.colors.text2, maxLines = 1)
            if (count > 0) DevText("$count", style = Dev.smallTitle, color = if (on) Dev.colors.surface else Dev.colors.danger)
        }
    }
}

/**
 * One thing in full: its name on top, what can be done below. In [beside] a list it has no way back,
 * and its actions are next to the name if [actionsOnTop].
 */
@Composable
internal fun Detail(
    title: String,
    subtitle: String,
    beside: Boolean,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    isCode: Boolean = true,
    actionsOnTop: Boolean = false,
    end: @Composable RowScope.() -> Unit = {},
    actions: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val titles = @Composable { place: Modifier ->
        Column(place, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            DevText(title, Modifier.semantics { heading() }, style = (if (beside) Dev.large else Dev.title).let { if (isCode) it.code else it }, maxLines = 2)
            DevText(subtitle, style = Dev.small, color = Dev.colors.text3, maxLines = 1)
        }
    }
    Column(modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = if (beside) 16.dp else 8.dp, end = if (beside && actionsOnTop) 16.dp else 8.dp, top = if (beside) 12.dp else 0.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (!beside) DevIconButton(Icons.Back, stringResource(Res.string.back), onBack)
            titles(Modifier.weight(1f))
            if (beside && actionsOnTop) actions?.invoke()
            end()
        }
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())
                .then(if (actions == null) Modifier.bottomEdge() else Modifier)
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            content = content,
        )
        if (actions != null && !(beside && actionsOnTop)) {
            DevDivider()
            DevActions(Modifier.bottomEdge().padding(16.dp), actions)
        }
    }
}

/** Keeps content above the system's bar at the bottom. */
@Composable
internal fun Modifier.bottomEdge() = windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom))

/** Like `DevEmpty`, but it leaves scrolling to the list around it. */
@Composable
internal fun Nothing(icon: ImageVector, title: String, text: String?, modifier: Modifier = Modifier, small: Boolean = false, action: @Composable () -> Unit = {}) {
    Column(
        modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = if (small) 8.dp else 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // Leaves the room there is to the words.
        if (!small) Box(Modifier.size(56.dp).background(Dev.colors.surface2, Shapes.large), contentAlignment = Alignment.Center) { DevIcon(icon, size = 24.dp) }
        Column(
            Modifier.widthIn(max = 320.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            DevText(title, Modifier.semantics { heading() }, style = Dev.large, align = TextAlign.Center)
            if (text != null) DevText(text, color = Dev.colors.text2, align = TextAlign.Center)
        }
        action()
    }
}

internal class MenuItem(val text: String, val icon: ImageVector? = null, val danger: Boolean = false, val onClick: () -> Unit)

@Composable
internal fun MenuRow(item: MenuItem, onClose: () -> Unit, isCode: Boolean = false) {
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val ink = if (item.danger) Dev.colors.danger else Dev.colors.text
    Row(
        Modifier
            .fillMaxWidth()
            .focusRing(Shapes.small)
            .clip(Shapes.small)
            .background(if (hovered) Dev.colors.surfaceHover else Color.Transparent)
            .clickable(interaction, null, role = Role.Button) { onClose(); item.onClick() }
            .heightIn(min = 44.dp)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (item.icon != null) DevIcon(item.icon, color = if (item.danger) ink else Dev.colors.text2)
        DevText(item.text, style = if (isCode) Dev.small.code else Dev.title, color = ink, maxLines = 3)
    }
}

/** A few things to choose from: a sheet on a phone, a dialog on a wide screen. */
@Composable
internal fun Menu(title: String, items: List<MenuItem>, onClose: () -> Unit, isCode: Boolean = false) {
    DevDialog(title, onClose) { Column { items.forEach { MenuRow(it, onClose, isCode) } } }
}

/** A few words over the app, for a moment. */
@Composable
internal fun Hint(text: String, modifier: Modifier = Modifier) = DevText(
    text,
    modifier
        .background(Dev.colors.text, Shapes.small)
        .padding(horizontal = 12.dp, vertical = 8.dp)
        .semantics { liveRegion = LiveRegionMode.Polite },
    style = Dev.smallTitle,
    color = Dev.colors.surface,
)
