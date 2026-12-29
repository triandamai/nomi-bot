package app.devtools.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp

/** Everything here is read by a computer, such as a path or a query, so nothing is corrected. */
private val AsTyped = KeyboardOptions(autoCorrectEnabled = false, capitalization = KeyboardCapitalization.None)

@Composable
internal fun DevField(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    hint: String? = null,
    /** What is wrong and how to fix it. Keyboard focus moves here when it appears. */
    error: String? = null,
    lines: IntRange = 1..1,
    last: Boolean = true,
    onDone: () -> Unit = {},
    /** Something to do with the whole text, on the line of the label. */
    action: (@Composable () -> Unit)? = null,
) {
    val colors = Dev.colors
    val focus = remember { FocusRequester() }
    LaunchedEffect(error) { if (error != null) focus.requestFocus() }

    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        // The input itself already says it to a screen reader.
        Row(verticalAlignment = Alignment.CenterVertically) {
            DevText(label, Modifier.weight(1f).clearAndSetSemantics { }, style = Dev.smallTitle, color = colors.text2)
            action?.invoke()
        }
        Input(
            value = value,
            onChange = onChange,
            label = label,
            modifier = Modifier.focusRequester(focus).semantics {
                if (error != null) error(error)
            },
            keyboard = if (lines.last > 1) AsTyped else AsTyped.copy(imeAction = if (last) ImeAction.Done else ImeAction.Next),
            onDone = onDone,
            lines = lines,
            wrong = error != null,
            style = Dev.input.code,
        )
        val below = error ?: hint
        if (below != null) {
            DevText(
                below,
                if (error != null) Modifier.semantics { liveRegion = LiveRegionMode.Polite } else Modifier,
                style = Dev.small,
                color = if (error != null) colors.danger else colors.text3,
            )
        }
    }
}

@Composable
internal fun DevSearch(label: String, value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier) {
    Input(
        value = value,
        onChange = onChange,
        label = label,
        placeholder = label,
        modifier = modifier.fillMaxWidth(),
        keyboard = KeyboardOptions(imeAction = ImeAction.Search),
        icon = Icons.Search,
    )
}

@Composable
private fun Input(
    value: String,
    onChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    keyboard: KeyboardOptions = KeyboardOptions.Default,
    onDone: () -> Unit = {},
    lines: IntRange = 1..1,
    wrong: Boolean = false,
    style: TextStyle = Dev.input,
    icon: ImageVector? = null,
) {
    val colors = Dev.colors
    var focused by remember { mutableStateOf(false) }
    BasicTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.onFocusChanged { focused = it.isFocused }.semantics { contentDescription = label },
        textStyle = style,
        cursorBrush = SolidColor(colors.accent),
        singleLine = lines.last == 1,
        minLines = lines.first,
        maxLines = lines.last,
        keyboardOptions = keyboard,
        keyboardActions = KeyboardActions(onDone = { onDone() }),
        decorationBox = { text ->
            Row(
                Modifier
                    .heightIn(min = if (Dev.touch) 44.dp else 32.dp)
                    .background(colors.surface, Shapes.small)
                    .border(
                        width = if (focused) 2.dp else 1.dp,
                        color = if (wrong) colors.danger else if (focused) colors.accent else colors.borderStrong,
                        shape = Shapes.small,
                    )
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (icon != null) DevIcon(icon, Modifier.padding(end = 8.dp), color = colors.text3)
                Box(Modifier.weight(1f).padding(vertical = if (Dev.touch) 8.dp else 4.dp)) {
                    if (value.isEmpty()) DevText(placeholder, Modifier.clearAndSetSemantics { }, style = Dev.input, color = colors.text3, maxLines = 1)
                    text()
                }
            }
        },
    )
}
