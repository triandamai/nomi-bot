package app.foundation.designsystem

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
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import app.foundation.designsystem.resources.Res
import app.foundation.designsystem.resources.hide_password
import app.foundation.designsystem.resources.show_password
import org.jetbrains.compose.resources.stringResource

/** What goes in a field: which keyboard it opens, and what a password manager may fill in. */
enum class FieldKind(internal val keyboard: KeyboardOptions, internal val content: ContentType? = null) {
    Text(KeyboardOptions(capitalization = KeyboardCapitalization.Sentences)),
    Name(KeyboardOptions(capitalization = KeyboardCapitalization.Words), ContentType.PersonFullName),
    Email(KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Email), ContentType.EmailAddress),
    Password(KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password), ContentType.Password),
    NewPassword(KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password), ContentType.NewPassword),
    Code(KeyboardOptions(keyboardType = KeyboardType.NumberPassword), ContentType.SmsOtpCode),
}

@Composable
fun UiField(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    kind: FieldKind = FieldKind.Text,
    hint: String? = null,
    /** What is wrong and how to fix it. Keyboard focus moves here when it appears. */
    error: String? = null,
    lines: IntRange = 1..1,
    last: Boolean = true,
    onDone: () -> Unit = {},
) {
    val colors = Ui.colors
    val secret = kind == FieldKind.Password || kind == FieldKind.NewPassword
    var shown by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(error) { if (error != null) focus.requestFocus() }

    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        // The input itself already says it to a screen reader.
        UiText(label, Modifier.clearAndSetSemantics { }, style = Ui.smallTitle, color = colors.text2)
        Input(
            value = value,
            onChange = onChange,
            label = label,
            modifier = Modifier.focusRequester(focus).semantics {
                kind.content?.let { contentType = it }
                if (error != null) error(error)
            },
            keyboard = if (lines.last > 1) kind.keyboard else kind.keyboard.copy(imeAction = if (last) ImeAction.Done else ImeAction.Next),
            onDone = onDone,
            lines = lines,
            wrong = error != null,
            transformation = if (secret && !shown) PasswordVisualTransformation() else VisualTransformation.None,
            end = {
                if (secret) {
                    UiIconButton(
                        icon = if (shown) Icons.Hide else Icons.Show,
                        label = stringResource(if (shown) Res.string.hide_password else Res.string.show_password),
                        onClick = { shown = !shown },
                    )
                }
            },
        )
        val below = error ?: hint
        if (below != null) {
            UiText(
                below,
                if (error != null) Modifier.semantics { liveRegion = LiveRegionMode.Polite } else Modifier,
                style = Ui.small,
                color = if (error != null) colors.danger else colors.text3,
            )
        }
    }
}

@Composable
fun UiSearch(label: String, value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier) {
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

/** Text without a box, for writing. */
@Composable
fun UiWriting(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    large: Boolean = false,
) {
    val style = if (large) Ui.large else Ui.input
    BasicTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth().semantics { contentDescription = label },
        textStyle = style,
        cursorBrush = SolidColor(Ui.colors.accent),
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.Sentences,
            imeAction = if (large) ImeAction.Next else ImeAction.Default,
        ),
        decorationBox = { text ->
            Box {
                if (value.isEmpty()) UiText(label, Modifier.clearAndSetSemantics { }, style = style, color = Ui.colors.text3)
                text()
            }
        },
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
    transformation: VisualTransformation = VisualTransformation.None,
    icon: ImageVector? = null,
    end: @Composable () -> Unit = {},
) {
    val colors = Ui.colors
    var focused by remember { mutableStateOf(false) }
    BasicTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.onFocusChanged { focused = it.isFocused }.semantics { contentDescription = label },
        textStyle = Ui.input,
        cursorBrush = SolidColor(colors.accent),
        singleLine = lines.last == 1,
        minLines = lines.first,
        maxLines = lines.last,
        visualTransformation = transformation,
        keyboardOptions = keyboard,
        keyboardActions = KeyboardActions(onDone = { onDone() }),
        decorationBox = { text ->
            Row(
                Modifier
                    .heightIn(min = if (touchDevice) TouchSize else 36.dp)
                    .background(colors.surface, Shapes.small)
                    .border(
                        width = if (focused) 2.dp else 1.dp,
                        color = if (wrong) colors.danger else if (focused) colors.accent else colors.inputBorder,
                        shape = Shapes.small,
                    )
                    .padding(start = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (icon != null) UiIcon(icon, Modifier.padding(end = 8.dp), color = colors.text3)
                Box(Modifier.weight(1f).padding(vertical = 8.dp)) {
                    if (value.isEmpty()) UiText(placeholder, Modifier.clearAndSetSemantics { }, style = Ui.input, color = colors.text3, maxLines = 1)
                    text()
                }
                Box(Modifier.padding(end = 4.dp)) { end() }
            }
        },
    )
}
