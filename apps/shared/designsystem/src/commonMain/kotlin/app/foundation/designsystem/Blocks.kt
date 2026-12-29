package app.foundation.designsystem

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp

@Composable
fun UiDivider(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(1.dp).background(Ui.colors.border))
}

/**
 * Buttons that belong together, secondary ones first and the main one last. On a wide surface they stand at the end.
 * On a narrow one they fill it, with the main button of three or more below the others.
 */
@Composable
fun UiActions(modifier: Modifier = Modifier, buttons: @Composable () -> Unit) {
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

@Composable
fun UiCard(modifier: Modifier = Modifier, title: String? = null, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (title != null) UiText(title, Modifier.semantics { heading() }, style = Ui.title)
        Column(
            Modifier
                .fillMaxWidth()
                .clip(Shapes.large)
                .background(Ui.colors.surface)
                .border(1.dp, Ui.colors.border, Shapes.large),
            content = content,
        )
    }
}

/** A line in a list or a card. */
@Composable
fun UiRow(
    title: String,
    modifier: Modifier = Modifier,
    detail: String? = null,
    /** Danger for a line that went wrong. */
    detailTone: Tone = Tone.Neutral,
    icon: ImageVector? = null,
    /** Instead of an icon, such as a small picture. */
    start: (@Composable () -> Unit)? = null,
    chosen: Boolean = false,
    onClick: (() -> Unit)? = null,
    end: @Composable RowScope.() -> Unit = {},
) {
    val colors = Ui.colors
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val pressed by interaction.collectIsPressedAsState()
    val fill = when {
        chosen -> colors.accentSoft
        onClick != null && (hovered || pressed) -> colors.surfaceHover
        else -> Color.Transparent
    }
    val press = if (onClick == null) {
        Modifier.semantics(mergeDescendants = true) { }
    } else {
        Modifier.focusRing(Shapes.small).clickable(interaction, null, role = Role.Button, onClick = onClick)
    }
    Row(
        modifier
            .fillMaxWidth()
            .background(fill)
            .then(press)
            .semantics { if (chosen) selected = true }
            .heightIn(min = 56.dp)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (start != null) start() else if (icon != null) UiIcon(icon, size = 20.dp)
        Column(Modifier.weight(1f)) {
            UiText(title, style = Ui.title, maxLines = 2)
            if (detail != null) UiText(detail, style = Ui.small, color = detailTone.colors().second, maxLines = if (detailTone == Tone.Neutral) 2 else Int.MAX_VALUE)
        }
        end()
    }
}

/** Something to know about this screen. */
@Composable
fun UiNotice(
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
            UiIcon(icon, Modifier.padding(top = 2.dp), color = ink)
            UiText(text, Modifier.weight(1f), color = if (tone == Tone.Neutral) Ui.colors.text2 else ink)
        }
        if (action != null) UiActions(buttons = action)
    }
}

/** For a screen without anything to show: nothing yet, nothing found, or something went wrong. */
@Composable
fun UiEmpty(icon: ImageVector, title: String, text: String?, modifier: Modifier = Modifier, action: @Composable () -> Unit = {}) {
    Column(
        modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 48.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(
            Modifier.size(48.dp).background(Ui.colors.surface2, Shapes.medium),
            contentAlignment = Alignment.Center,
        ) { UiIcon(icon, size = 20.dp) }
        Column(
            Modifier.widthIn(max = 320.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            UiText(title, Modifier.semantics { heading() }, style = Ui.title, align = TextAlign.Center)
            if (text != null) UiText(text, color = Ui.colors.text2, align = TextAlign.Center)
        }
        action()
    }
}
