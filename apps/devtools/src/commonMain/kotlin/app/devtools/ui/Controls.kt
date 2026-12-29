package app.devtools.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.devtools.resources.Res
import app.devtools.resources.sign_busy
import org.jetbrains.compose.resources.stringResource

@Composable
internal fun DevText(
    text: String,
    modifier: Modifier = Modifier,
    style: TextStyle = Dev.body,
    color: Color = style.color,
    maxLines: Int = Int.MAX_VALUE,
    align: TextAlign = TextAlign.Unspecified,
) {
    BasicText(
        text = text,
        modifier = modifier,
        style = style.copy(color = color, textAlign = align),
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

/** Decoration, so screen readers skip it. Give the control around it a name. */
@Composable
internal fun DevIcon(icon: ImageVector, modifier: Modifier = Modifier, size: Dp = 16.dp, color: Color = Dev.colors.text2) {
    Image(rememberVectorPainter(icon), null, modifier.size(size), colorFilter = ColorFilter.tint(color))
}

@Composable
internal fun DevSpinner(modifier: Modifier = Modifier, size: Dp = 16.dp, color: Color = Dev.colors.text2) {
    val angle = if (Dev.reducedMotion) {
        0f
    } else {
        val turn by rememberInfiniteTransition().animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(tween(durationMillis = 800, easing = LinearEasing), RepeatMode.Restart),
        )
        turn
    }
    DevIcon(Icons.Loader, modifier.rotate(angle), size, color)
}

/** A ring around what the keyboard is on. Not shown after a tap or click. */
internal fun Modifier.focusRing(shape: Shape): Modifier = composed {
    var focused by remember { mutableStateOf(false) }
    val keyboard = LocalInputModeManager.current.inputMode == InputMode.Keyboard
    val color = Dev.colors.accent
    onFocusChanged { focused = it.isFocused }.drawWithContent {
        drawContent()
        if (focused && keyboard) {
            val out = 3.dp.toPx()
            translate(-out, -out) {
                val outline = shape.createOutline(Size(size.width + 2 * out, size.height + 2 * out), layoutDirection, this)
                drawOutline(outline, color, style = Stroke(2.dp.toPx()))
            }
        }
    }
}

/** `Destroy` is for the last step before something is gone for good. `Danger` leads to it. */
internal enum class ButtonKind { Primary, Secondary, Quiet, Danger, Destroy }

@Composable
internal fun DevButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Primary,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    /** Something is happening. The button keeps its size and can't be pressed. */
    busy: Boolean = false,
) {
    val colors = Dev.colors
    val shape = if (Dev.touch) Shapes.medium else Shapes.small
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && !Dev.reducedMotion) 0.97f else 1f,
        animationSpec = tween(Motion.FAST, easing = Motion.easeOut),
    )
    val (fill, ink) = when (kind) {
        ButtonKind.Primary -> (if (hovered) colors.accent.copy(alpha = 0.9f) else colors.accent) to colors.accentInk
        ButtonKind.Secondary -> (if (hovered || pressed) colors.surfaceHover else colors.surface) to colors.text
        ButtonKind.Quiet -> (if (hovered || pressed) colors.surfaceHover else Color.Transparent) to colors.text2
        ButtonKind.Danger -> (if (hovered || pressed) colors.dangerSoft else colors.surface) to colors.danger
        ButtonKind.Destroy -> (if (hovered) colors.danger.copy(alpha = 0.9f) else colors.danger) to colors.surface
    }
    val outlined = kind == ButtonKind.Secondary || kind == ButtonKind.Danger
    val busyText = stringResource(Res.string.sign_busy)
    Box(
        modifier
            .heightIn(min = if (Dev.touch) 48.dp else 32.dp)
            .scale(scale)
            .alpha(if (enabled || busy) 1f else 0.4f)
            .focusRing(shape)
            .clip(shape)
            .background(fill)
            .then(if (outlined) Modifier.border(1.dp, colors.borderStrong, shape) else Modifier)
            .clickable(interaction, null, enabled = enabled && !busy, role = Role.Button, onClick = onClick)
            .then(if (busy) Modifier.semantics { stateDescription = busyText } else Modifier)
            .padding(horizontal = if (Dev.touch) 16.dp else 12.dp, vertical = if (Dev.touch) 8.dp else 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (busy) DevSpinner(color = ink)
        Row(
            Modifier.alpha(if (busy) 0f else 1f),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) DevIcon(icon, color = ink)
            DevText(text, style = Dev.title, color = ink, align = TextAlign.Center)
        }
    }
}

@Composable
internal fun DevIconButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    /** For a button that switches something on and off. */
    selected: Boolean? = null,
    enabled: Boolean = true,
) {
    val colors = Dev.colors
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val pressed by interaction.collectIsPressedAsState()
    val press = if (selected == null) {
        Modifier.clickable(interaction, null, enabled, role = Role.Button, onClick = onClick)
    } else {
        Modifier.toggleable(selected, interaction, null, enabled, Role.Checkbox) { onClick() }
    }
    Box(
        modifier
            .size(if (Dev.touch) 44.dp else 32.dp)
            .alpha(if (enabled) 1f else 0.4f)
            .focusRing(Shapes.small)
            .clip(Shapes.small)
            .background(if (hovered || pressed) colors.surfaceHover else Color.Transparent)
            .then(press)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        DevIcon(icon, size = 20.dp, color = if (selected == true) colors.accentText else colors.text2)
    }
}

@Composable
internal fun DevSwitch(on: Boolean, onChange: (Boolean) -> Unit, label: String, modifier: Modifier = Modifier) {
    val colors = Dev.colors
    val (width, height) = if (Dev.touch) 44.dp to 24.dp else 36.dp to 20.dp
    val knob = height - 4.dp
    val track by animateColorAsState(if (on) colors.accent else colors.borderStrong, tween(Motion.FAST))
    val at by animateDpAsState(
        targetValue = if (on) width - knob - 2.dp else 2.dp,
        animationSpec = if (Dev.reducedMotion) snap() else tween(Motion.BASE, easing = Motion.easeOut),
    )
    Box(
        modifier
            .size(width, 44.dp)
            .focusRing(Shapes.small)
            .toggleable(on, remember { MutableInteractionSource() }, null, role = Role.Switch, onValueChange = onChange)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(width, height).background(track, Shapes.pill), contentAlignment = Alignment.CenterStart) {
            Box(Modifier.offset(x = at).size(knob).background(colors.knob, CircleShape))
        }
    }
}

/** A few choices of which one is on. */
@Composable
internal fun <T> DevChoice(options: List<Pair<T, String>>, chosen: T, onChoose: (T) -> Unit, modifier: Modifier = Modifier) {
    val colors = Dev.colors
    Row(modifier.background(colors.surface2, Shapes.medium).padding(horizontal = 2.dp).selectableGroup()) {
        options.forEach { (option, text) ->
            val on = option == chosen
            Box(
                Modifier
                    .weight(1f)
                    .heightIn(min = if (Dev.touch) 44.dp else 36.dp)
                    .height(IntrinsicSize.Min)
                    .focusRing(Shapes.small)
                    .selectable(on, remember { MutableInteractionSource() }, null, role = Role.RadioButton) { onChoose(option) }
                    .padding(horizontal = 2.dp, vertical = 4.dp),
            ) {
                // The whole height can be pressed. What is seen is a little smaller.
                Box(
                    Modifier.fillMaxSize().clip(Shapes.small).background(if (on) colors.surface else Color.Transparent)
                        .then(if (on) Modifier.border(1.dp, colors.border, Shapes.small) else Modifier)
                        .padding(horizontal = 4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    DevText(text, style = Dev.title, color = if (on) colors.text else colors.text2, align = TextAlign.Center)
                }
            }
        }
    }
}

internal enum class Tone { Neutral, Accent, Warn, Danger }

/** The surface and the text on it. */
@Composable
internal fun Tone.colors(): Pair<Color, Color> = with(Dev.colors) {
    when (this@colors) {
        Tone.Neutral -> surface2 to text2
        Tone.Accent -> accentSoft to accentText
        Tone.Warn -> warnSoft to warn
        Tone.Danger -> dangerSoft to danger
    }
}

/** Where something will be, while it loads. */
@Composable
internal fun DevSkeleton(modifier: Modifier) {
    val alpha = if (Dev.reducedMotion) {
        1f
    } else {
        val pulse by rememberInfiniteTransition().animateFloat(
            initialValue = 1f,
            targetValue = 0.5f,
            animationSpec = infiniteRepeatable(tween(durationMillis = 900, easing = LinearEasing), RepeatMode.Reverse),
        )
        pulse
    }
    Box(modifier.alpha(alpha).background(Dev.colors.surface2, Shapes.small))
}

@Composable
internal fun DevDivider(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(1.dp).background(Dev.colors.border))
}

/**
 * Buttons that belong together, secondary ones first and the main one last. On a wide surface they stand at the end.
 * On a narrow one they fill it, with the main button of three or more below the others.
 */
@Composable
internal fun DevActions(modifier: Modifier = Modifier, buttons: @Composable () -> Unit) {
    Layout(buttons, modifier.fillMaxWidth()) { measurables, constraints ->
        val gap = 8.dp.roundToPx()
        val width = constraints.maxWidth
        val narrow = width <= 440.dp.roundToPx()
        val rows = when {
            measurables.isEmpty() -> emptyList()
            narrow && measurables.size > 2 -> listOf(measurables.dropLast(1), listOf(measurables.last()))
            else -> listOf(measurables)
        }
        val placed = rows.flatMap { row ->
            val share = (width - gap * (row.size - 1)) / row.size
            // Long words may need more than an equal part. Then each gets its own row.
            val fits = !narrow || row.all { it.maxIntrinsicWidth(Constraints.Infinity) <= share }
            when {
                !narrow -> listOf(row.map { it.measure(Constraints(maxWidth = width)) })
                fits -> {
                    val height = row.maxOf { it.maxIntrinsicHeight(share) }
                    listOf(row.map { it.measure(Constraints.fixed(share, height)) })
                }
                else -> row.map { listOf(it.measure(Constraints(minWidth = width, maxWidth = width))) }
            }
        }
        val height = placed.sumOf { row -> row.maxOf { it.height } } + gap * (placed.size - 1).coerceAtLeast(0)
        layout(width, height) {
            var y = 0
            placed.forEach { row ->
                var x = width - row.sumOf { it.width } - gap * (row.size - 1)
                row.forEach {
                    it.placeRelative(x, y)
                    x += it.width + gap
                }
                y += row.maxOf { it.height } + gap
            }
        }
    }
}

/** Something to know about this screen. */
@Composable
internal fun DevNotice(
    text: String,
    modifier: Modifier = Modifier,
    tone: Tone = Tone.Danger,
    icon: ImageVector = Icons.Alert,
    action: (@Composable () -> Unit)? = null,
) {
    val (fill, ink) = tone.colors()
    Column(
        modifier
            .fillMaxWidth()
            .background(fill, Shapes.medium)
            .semantics { liveRegion = LiveRegionMode.Polite }
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            DevIcon(icon, Modifier.padding(top = 2.dp), color = ink)
            DevText(text, Modifier.weight(1f), color = if (tone == Tone.Neutral) Dev.colors.text2 else ink)
        }
        if (action != null) DevActions(buttons = action)
    }
}
