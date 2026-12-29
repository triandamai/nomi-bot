package app.foundation.feature.account

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.foundation.designsystem.AppLanguage
import app.foundation.designsystem.ButtonKind
import app.foundation.designsystem.FieldKind
import app.foundation.designsystem.UiButton
import app.foundation.designsystem.UiField
import app.foundation.designsystem.UiFocused
import app.foundation.designsystem.UiNotice
import app.foundation.designsystem.reasonText
import app.foundation.feature.account.resources.*
import org.jetbrains.compose.resources.stringResource
import org.koin.compose.viewmodel.koinViewModel

private val FIELDS = mapOf(
    Step.SignIn to setOf("email", "password"),
    Step.Create to setOf("email"),
    Step.SignInCode to setOf("code"),
    Step.CreateCode to setOf("code", "name", "password"),
    Step.ResetCode to setOf("code", "password"),
)

@Composable
fun SignInRoute(viewModel: SignInViewModel = koinViewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    SignInScreen(state, viewModel)
}

@Composable
fun SignInScreen(state: SignInUiState, actions: SignInActions) {
    val language = AppLanguage.current
    val go = { actions.go(language) }
    val shown = FIELDS.getValue(state.step)

    // Beside its input if it has one here, otherwise above the button.
    @Composable
    fun wrong(field: String) = state.problem?.takeIf { state.problemField == field }?.let { reasonText(it) }

    UiFocused(
        title = stringResource(
            when (state.step) {
                Step.SignIn -> Res.string.sign_in
                Step.Create -> Res.string.create_account
                Step.SignInCode, Step.CreateCode -> Res.string.check_email
                Step.ResetCode -> Res.string.new_password_title
            },
        ),
        text = when {
            state.codeStep -> stringResource(Res.string.code_sent_to, state.email.trim())
            state.step == Step.Create -> stringResource(Res.string.create_text)
            else -> null
        },
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
            if ("email" in shown) {
                UiField(
                    stringResource(Res.string.email), state.email, actions::email,
                    kind = FieldKind.Email, error = wrong("email"), last = state.step == Step.Create, onDone = go,
                )
            }
            if ("code" in shown) {
                UiField(
                    stringResource(Res.string.code), state.code, actions::code,
                    kind = FieldKind.Code, error = wrong("code"), last = state.step == Step.SignInCode, onDone = go,
                )
            }
            if ("name" in shown) {
                UiField(
                    stringResource(Res.string.name), state.name, actions::name,
                    kind = FieldKind.Name, error = wrong("name"), last = false,
                )
            }
            if ("password" in shown) {
                val label = when (state.step) {
                    Step.SignIn -> Res.string.password
                    Step.CreateCode -> Res.string.password_optional
                    else -> Res.string.new_password
                }
                UiField(
                    stringResource(label), state.password, actions::password,
                    kind = if (state.step == Step.SignIn) FieldKind.Password else FieldKind.NewPassword,
                    hint = if (state.step == Step.SignIn) null else stringResource(Res.string.password_hint),
                    error = wrong("password"), onDone = go,
                )
            }
        }
        state.problem?.let { if (state.problemField !in shown) UiNotice(reasonText(it)) }

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val wide = Modifier.fillMaxWidth()
            UiButton(
                text = stringResource(
                    when (state.step) {
                        Step.SignIn, Step.SignInCode -> Res.string.sign_in
                        Step.Create -> Res.string.send_code
                        Step.CreateCode -> Res.string.create_account
                        Step.ResetCode -> Res.string.save_password
                    },
                ),
                onClick = go,
                modifier = wide,
                enabled = state.busy == null,
                busy = state.busy == Button.Main,
            )
            if (state.googlePage != null && !state.codeStep) {
                UiButton(
                    stringResource(Res.string.google), actions::google, wide,
                    ButtonKind.Secondary, enabled = state.busy == null, busy = state.busy == Button.Google,
                )
            }
            when {
                // Nothing tells the app that they closed the browser.
                state.busy == Button.Google -> UiButton(stringResource(Res.string.cancel), actions::stopGoogle, wide, ButtonKind.Quiet)
                state.step == Step.SignIn -> {
                    UiButton(
                        stringResource(Res.string.email_code), { actions.signInWithCode(language) }, wide,
                        ButtonKind.Secondary, enabled = state.busy == null, busy = state.busy == Button.Code,
                    )
                    UiButton(
                        stringResource(Res.string.forgot_password), { actions.resetPassword(language) }, wide,
                        ButtonKind.Quiet, enabled = state.busy == null, busy = state.busy == Button.Reset,
                    )
                    UiButton(stringResource(Res.string.create_account), actions::createAccount, wide, ButtonKind.Quiet)
                }
                state.codeStep -> {
                    val wait = state.waitSeconds
                    UiButton(
                        if (wait > 0) stringResource(Res.string.new_code_in, wait) else stringResource(Res.string.new_code),
                        { actions.sendAgain(language) }, wide, ButtonKind.Secondary, enabled = wait == 0 && state.busy == null, busy = state.busy == Button.Code,
                    )
                    UiButton(stringResource(Res.string.other_email), actions::back, wide, ButtonKind.Quiet)
                }
                else -> UiButton(stringResource(Res.string.have_account), actions::back, wide, ButtonKind.Quiet)
            }
        }
    }
}
