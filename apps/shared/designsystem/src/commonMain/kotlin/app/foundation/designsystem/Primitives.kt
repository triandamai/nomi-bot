package app.foundation.designsystem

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
import androidx.compose.foundation.layout.Row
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
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.foundation.designsystem.resources.Res
import app.foundation.designsystem.resources.loading
import org.jetbrains.compose.resources.stringResource

internal val TouchSize = Sizes.touch.dp

@Composable
fun UiText(
    text: String,
    modifier: Modifier = Modifier,
    style: TextStyle = Ui.body,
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
fun UiIcon(icon: ImageVector, modifier: Modifier = Modifier, size: Dp = 16.dp, color: Color = Ui.colors.text2) {
    Image(rememberVectorPainter(icon), null, modifier.size(size), colorFilter = ColorFilter.tint(color))
}

@Composable
fun UiSpinner(modifier: Modifier = Modifier, size: Dp = 16.dp, color: Color = Ui.colors.text2) {
    val angle = if (Ui.reducedMotion) {
        0f
    } else {
        val turn by rememberInfiniteTransition().animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(tween(durationMillis = 800, easing = LinearEasing), RepeatMode.Restart),
        )
        turn
    }
    UiIcon(Icons.Loader, modifier.rotate(angle), size, color)
}

/** A ring around what the keyboard is on. Not shown after a tap or click. */
fun Modifier.focusRing(shape: Shape): Modifier = composed {
    var focused by remember { mutableStateOf(false) }
    val keyboard = LocalInputModeManager.current.inputMode == InputMode.Keyboard
    val color = Ui.colors.accent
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

enum class ButtonKind { Primary, Secondary, Quiet, Danger }

@Composable
fun UiButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Primary,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    /** Something is happening. The button keeps its size and can't be pressed. */
    busy: Boolean = false,
) {
    val colors = Ui.colors
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && !Ui.reducedMotion) 0.97f else 1f,
        animationSpec = tween(Motion.durFast, easing = Motion.easeOut),
    )
    val (fill, ink) = when (kind) {
        ButtonKind.Primary -> (if (hovered) colors.accent.copy(alpha = 0.9f) else colors.accent) to colors.accentInk
        ButtonKind.Secondary -> (if (hovered || pressed) colors.surfaceHover else colors.surface) to colors.text
        ButtonKind.Quiet -> (if (hovered || pressed) colors.surfaceHover else Color.Transparent) to colors.text2
        ButtonKind.Danger -> (if (hovered || pressed) colors.dangerSoft else colors.surface) to colors.danger
    }
    val outlined = kind == ButtonKind.Secondary || kind == ButtonKind.Danger
    val busyText = stringResource(Res.string.loading)
    Box(
        modifier
            .heightIn(min = if (touchDevice) TouchSize else 36.dp)
            .scale(scale)
            .alpha(if (enabled || busy) 1f else 0.4f)
            .focusRing(Shapes.small)
            .clip(Shapes.small)
            .background(fill)
            .then(if (outlined) Modifier.border(1.dp, colors.borderStrong, Shapes.small) else Modifier)
            .clickable(interaction, null, enabled = enabled && !busy, role = Role.Button, onClick = onClick)
            .then(if (busy) Modifier.semantics { stateDescription = busyText } else Modifier)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (busy) UiSpinner(color = ink)
        Row(
            Modifier.alpha(if (busy) 0f else 1f),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) UiIcon(icon, color = ink)
            UiText(text, style = Ui.title, color = ink, align = TextAlign.Center)
        }
    }
}

@Composable
fun UiIconButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    /** For a button that switches something on and off. */
    selected: Boolean? = null,
    enabled: Boolean = true,
) {
    val colors = Ui.colors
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
            .size(if (touchDevice) TouchSize else 36.dp)
            .alpha(if (enabled) 1f else 0.4f)
            .focusRing(Shapes.small)
            .clip(Shapes.small)
            .background(if (hovered || pressed) colors.surfaceHover else Color.Transparent)
            .then(press)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        UiIcon(icon, size = 20.dp, color = if (selected == true) colors.accentText else colors.text2)
    }
}

@Composable
fun UiSwitch(on: Boolean, onChange: (Boolean) -> Unit, label: String, modifier: Modifier = Modifier) {
    val colors = Ui.colors
    val track by animateColorAsState(if (on) colors.accent else colors.surface2, tween(Motion.durFast))
    val thumb by animateDpAsState(
        targetValue = if (on) 20.dp else 4.dp,
        animationSpec = if (Ui.reducedMotion) snap() else tween(Motion.durBase, easing = Motion.easeOut),
    )
    Box(
        modifier
            .size(TouchSize)
            .focusRing(Shapes.small)
            .toggleable(on, remember { MutableInteractionSource() }, null, role = Role.Switch, onValueChange = onChange)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(40.dp, 24.dp).background(track, Shapes.pill)
                .border(1.dp, if (on) Color.Transparent else colors.inputBorder, Shapes.pill),
            contentAlignment = Alignment.CenterStart,
        ) {
            Box(Modifier.offset(x = thumb).size(16.dp).background(if (on) colors.accentInk else colors.text2, CircleShape))
        }
    }
}

/** A few choices of which one is on. */
@Composable
fun <T> UiChoice(options: List<Pair<T, String>>, chosen: T, onChoose: (T) -> Unit, modifier: Modifier = Modifier) {
    val colors = Ui.colors
    Row(
        modifier
            .background(colors.surface2, Shapes.medium)
            .padding(4.dp)
            .selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        options.forEach { (option, text) ->
            val on = option == chosen
            Box(
                Modifier
                    .weight(1f)
                    .heightIn(min = if (touchDevice) TouchSize else 32.dp)
                    .focusRing(Shapes.small)
                    .clip(Shapes.small)
                    .background(if (on) colors.surface else Color.Transparent)
                    .then(if (on) Modifier.border(1.dp, colors.border, Shapes.small) else Modifier)
                    .selectable(on, remember { MutableInteractionSource() }, null, role = Role.RadioButton) { onChoose(option) }
                    .padding(horizontal = 8.dp, vertical = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                UiText(text, style = Ui.title, color = if (on) colors.text else colors.text2, align = TextAlign.Center)
            }
        }
    }
}

enum class Tone { Neutral, Accent, Warn, Danger }

@Composable
internal fun Tone.colors(): Pair<Color, Color> = with(Ui.colors) {
    when (this@colors) {
        Tone.Neutral -> surface2 to text2
        Tone.Accent -> accentSoft to accentText
        Tone.Warn -> warnSoft to warn
        Tone.Danger -> dangerSoft to danger
    }
}

@Composable
fun UiBadge(text: String, modifier: Modifier = Modifier, tone: Tone = Tone.Neutral) {
    val (fill, ink) = tone.colors()
    UiText(
        text,
        modifier.background(fill, Shapes.pill).padding(horizontal = 8.dp, vertical = 4.dp),
        style = Ui.smallTitle,
        color = ink,
        maxLines = 1,
    )
}

/** Where something will be, while it loads. */
@Composable
fun UiSkeleton(modifier: Modifier) {
    val alpha = if (Ui.reducedMotion) {
        1f
    } else {
        val pulse by rememberInfiniteTransition().animateFloat(
            initialValue = 1f,
            targetValue = 0.5f,
            animationSpec = infiniteRepeatable(tween(durationMillis = 900, easing = LinearEasing), RepeatMode.Reverse),
        )
        pulse
    }
    Box(modifier.alpha(alpha).background(Ui.colors.surface2, Shapes.small))
}
