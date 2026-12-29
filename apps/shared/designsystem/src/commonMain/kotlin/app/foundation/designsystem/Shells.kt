package app.foundation.designsystem

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import app.foundation.designsystem.resources.Res
import app.foundation.designsystem.resources.back
import app.foundation.designsystem.resources.close
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.stringResource

/** From this width there is room for a list and its detail side by side. */
val WideFrom = 840.dp

/** A bar with a title, and content below it. */
@Composable
fun UiScreen(
    title: String,
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable BoxScope.() -> Unit,
) {
    val edges = WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)
    Column(modifier.fillMaxSize().windowInsetsPadding(edges).imePadding().semantics { paneTitle = title }) {
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = Sizes.topbarH.dp)
                .padding(start = if (onBack == null) 16.dp else 4.dp, end = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) UiIconButton(Icons.Back, stringResource(Res.string.back), onBack)
            UiText(title, Modifier.weight(1f).semantics { heading() }, style = Ui.large, maxLines = 1)
            actions()
        }
        UiDivider()
        Box(Modifier.fillMaxSize(), content = content)
    }
}

/** Content that scrolls, in a column that stays readable on a wide screen. */
@Composable
fun UiPage(modifier: Modifier = Modifier, gap: Dp = 24.dp, content: @Composable ColumnScope.() -> Unit) {
    Box(modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .widthIn(max = 640.dp)
                .fillMaxWidth()
                .padding(16.dp)
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)),
            verticalArrangement = Arrangement.spacedBy(gap),
            content = content,
        )
    }
}

/** One thing to do, in the middle: signing in, for example. */
@Composable
fun UiFocused(title: String, text: String?, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Box(
        modifier
            .fillMaxSize()
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .verticalScroll(rememberScrollState()),
        contentAlignment = Alignment.TopCenter,
    ) {
        Column(
            Modifier.widthIn(max = 400.dp).fillMaxWidth().padding(horizontal = 24.dp, vertical = 64.dp),
            verticalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                UiText(title, Modifier.semantics { heading() }, style = Ui.large)
                if (text != null) UiText(text, color = Ui.colors.text2)
            }
            content()
        }
    }
}

class Tab<T>(val key: T, val text: String, val icon: ImageVector, val badge: Int = 0)

/** The main places of the app: a bar below on a phone, a rail beside on a wide screen. */
@Composable
fun <T> UiTabs(
    tabs: List<Tab<T>>,
    chosen: T,
    onChoose: (T) -> Unit,
    modifier: Modifier = Modifier,
    /** Off while a phone shows a detail. */
    barShown: Boolean = true,
    railTop: @Composable () -> Unit = {},
    content: @Composable () -> Unit,
) {
    val colors = Ui.colors
    BoxWithConstraints(modifier.fillMaxSize()) {
        if (maxWidth >= WideFrom) {
            Row {
                Column(
                    Modifier
                        .width(Sizes.railW.dp)
                        .fillMaxHeight()
                        .background(colors.surface)
                        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical))
                        .padding(12.dp)
                        .selectableGroup(),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    railTop()
                    tabs.forEach { tab -> RailItem(tab, tab.key == chosen) { onChoose(tab.key) } }
                }
                Box(Modifier.width(1.dp).fillMaxHeight().background(colors.border))
                Box(Modifier.weight(1f)) { content() }
            }
        } else {
            Column {
                val bottom = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)
                Box(Modifier.weight(1f).then(if (barShown) Modifier.consumeWindowInsets(bottom) else Modifier)) { content() }
                if (barShown) {
                    UiDivider()
                    Row(
                        Modifier.fillMaxWidth().background(colors.surface)
                            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                            .selectableGroup(),
                    ) {
                        tabs.forEach { tab -> BarItem(tab, tab.key == chosen, Modifier.weight(1f)) { onChoose(tab.key) } }
                    }
                }
            }
        }
    }
}

@Composable
private fun <T> RailItem(tab: Tab<T>, on: Boolean, onClick: () -> Unit) {
    val ink = if (on) Ui.colors.text else Ui.colors.text2
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 40.dp)
            .focusRing(Shapes.small)
            .clip(Shapes.small)
            .background(if (on) Ui.colors.surface2 else Color.Transparent)
            .selectable(on, role = Role.Tab, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        UiIcon(tab.icon, color = ink)
        UiText(tab.text, Modifier.weight(1f), style = Ui.title, color = ink, maxLines = 1)
        if (tab.badge > 0) UiBadge("${tab.badge}", tone = Tone.Warn)
    }
}

@Composable
private fun <T> BarItem(tab: Tab<T>, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val ink = if (on) Ui.colors.accentText else Ui.colors.text2
    Column(
        modifier
            .heightIn(min = 56.dp)
            .selectable(on, remember { MutableInteractionSource() }, null, role = Role.Tab, onClick = onClick)
            .padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
    ) {
        Box {
            UiIcon(tab.icon, size = 20.dp, color = ink)
            if (tab.badge > 0) UiBadge("${tab.badge}", Modifier.align(Alignment.TopEnd).padding(start = 24.dp), Tone.Warn)
        }
        UiText(tab.text, style = Ui.smallTitle, color = ink, maxLines = 1)
    }
}

/** A question or a small task: a sheet from below on a phone, a dialog in the middle on a wide screen. */
@Composable
fun UiDialog(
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
            Modifier.fillMaxSize().background(Ui.colors.scrim)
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
                    .shadow(24.dp, shape, ambientColor = Ui.colors.shadow, spotColor = Ui.colors.shadow)
                    .clip(shape)
                    .background(Ui.colors.elevated)
                    .border(1.dp, Ui.colors.border, shape)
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
                    UiText(title, Modifier.weight(1f).semantics { heading() }, style = Ui.large)
                    UiIconButton(Icons.Close, stringResource(Res.string.close), onClose)
                }
                Column(
                    Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).fillMaxWidth()
                        .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                    content = content,
                )
                if (actions != null) {
                    UiDivider()
                    UiActions(Modifier.padding(16.dp), actions)
                }
            }
        }
    }
}

/** Something that just happened, with a few seconds to undo it. */
class Toast(val text: String, val action: String? = null, val onAction: () -> Unit = {})

@Composable
fun BoxScope.UiToast(toast: Toast?, onGone: () -> Unit) {
    // Kept while it fades out.
    var shown by remember { mutableStateOf(toast) }
    if (toast != null) shown = toast
    LaunchedEffect(toast) {
        if (toast != null) {
            delay(if (toast.action == null) 4_000 else 8_000)
            onGone()
        }
    }
    val slide = if (Ui.reducedMotion) 0 else 1
    AnimatedVisibility(
        visible = toast != null,
        modifier = Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.safeDrawing).padding(16.dp),
        enter = fadeIn(tween(Motion.durBase)) + slideInVertically(tween(Motion.durBase, easing = Motion.easeOut)) { it / 2 * slide },
        exit = fadeOut(tween(Motion.durFast)) + slideOutVertically(tween(Motion.durFast, easing = Motion.easeOut)) { it / 2 * slide },
    ) {
        val now = shown ?: return@AnimatedVisibility
        Row(
            Modifier
                .widthIn(max = 440.dp)
                .shadow(12.dp, Shapes.medium, ambientColor = Ui.colors.shadow, spotColor = Ui.colors.shadow)
                .background(Ui.colors.elevated, Shapes.medium)
                .border(1.dp, Ui.colors.borderStrong, Shapes.medium)
                .semantics { liveRegion = LiveRegionMode.Polite }
                .heightIn(min = 56.dp)
                .padding(start = 16.dp, end = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            UiText(now.text, Modifier.weight(1f, fill = false).padding(end = 8.dp, top = 8.dp, bottom = 8.dp))
            if (now.action != null) {
                UiButton(now.action, { onGone(); now.onAction() }, kind = ButtonKind.Quiet)
            }
        }
    }
}
