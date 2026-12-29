package app.foundation.feature.account

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.Driver
import app.foundation.driver.Refused
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okio.ByteString.Companion.encodeUtf8

enum class Step {
    /** Email and password. */
    SignIn,

    /** Email, to get a code for a new account. */
    Create,

    /** The code from the email, and nothing else. */
    SignInCode,

    /** The code, a name and maybe a password. */
    CreateCode,

    /** The code and a new password. */
    ResetCode,
}

enum class Button { Main, Google, Code, Reset }

data class SignInUiState(
    val step: Step = Step.SignIn,
    val email: String = "",
    val password: String = "",
    val name: String = "",
    val code: String = "",
    /** The button that was pressed, while it works. */
    val busy: Button? = null,
    /** The key of what went wrong. */
    val problem: String? = null,
    /** The input it is about, such as `email`. */
    val problemField: String? = null,
    /** Before a new code can be sent. */
    val waitSeconds: Int = 0,
    /** The website's page for signing in with Google. Null when the server can't do that. */
    val googlePage: String? = null,
) {
    val codeStep get() = step == Step.SignInCode || step == Step.CreateCode || step == Step.ResetCode
}

/** What someone can do while signing in. Emails are written in the given language. */
interface SignInActions {
    fun email(value: String)
    fun password(value: String)
    fun name(value: String)
    fun code(value: String)

    /** The main button of the step. */
    fun go(language: String)
    fun google()
    fun stopGoogle()
    fun signInWithCode(language: String)
    fun resetPassword(language: String)
    fun sendAgain(language: String)
    fun createAccount()
    fun back()
}

/** When it works, the driver's status says someone is signed in, and the app moves on. */
@OptIn(ExperimentalUuidApi::class)
class SignInViewModel(private val driver: Driver) : ViewModel(), SignInActions {
    private val mutable = MutableStateFlow(SignInUiState())
    val state: StateFlow<SignInUiState> = mutable.asStateFlow()
    private var countdown: Job? = null
    private var visit: Job? = null

    init {
        viewModelScope.launch {
            driver.accounts.watchOptions().collect { report ->
                report.answer?.let { options -> mutable.update { it.copy(googlePage = options.google_page.ifEmpty { null }) } }
            }
        }
    }

    override fun email(value: String) = edit { copy(email = value) }
    override fun password(value: String) = edit { copy(password = value) }
    override fun name(value: String) = edit { copy(name = value) }
    override fun code(value: String) = edit { copy(code = value.filter(Char::isDigit).take(CODE_LENGTH)) }

    override fun go(language: String) {
        val now = state.value
        when (now.step) {
            Step.SignIn -> run { driver.accounts.signInWithPassword(now.email, now.password, driver.device) }
            Step.Create -> sendCode(Step.CreateCode, language)
            Step.SignInCode -> run {
                try {
                    driver.accounts.signInWithCode(now.email, now.code, driver.device)
                } catch (refused: Refused) {
                    if (refused.key != "no_account") throw refused
                    // The code still works, so only the name is missing.
                    mutable.update { it.copy(step = Step.CreateCode) }
                }
            }
            Step.CreateCode -> run {
                try {
                    driver.accounts.signUp(now.email, now.code, now.name, now.password.ifEmpty { null }, driver.device)
                } catch (refused: Refused) {
                    if (refused.key != "account_exists") throw refused
                    // The code proves the address is theirs.
                    driver.accounts.signInWithCode(now.email, now.code, driver.device)
                }
            }
            Step.ResetCode -> run {
                driver.accounts.resetPassword(now.email, now.code, now.password, driver.device)
            }
        }
    }

    /** In the browser. The code it comes back with only works with the secret that stays here. */
    override fun google() {
        val page = state.value.googlePage ?: return
        visit = run(Button.Google) {
            val secret = "${Uuid.random()}${Uuid.random()}"
            val challenge = secret.encodeUtf8().sha256().base64Url().trimEnd('=')
            val back = driver.browser.visit { to -> "$page?to=$to&challenge=$challenge" } ?: return@run
            val problem = back["problem"]
            if (problem == "cancelled") return@run
            if (problem != null) throw Refused(problem)
            driver.accounts.signInWithGoogle(back["code"].orEmpty(), secret, driver.device)
        }
    }

    override fun stopGoogle() {
        visit?.cancel()
    }

    override fun signInWithCode(language: String) {
        sendCode(Step.SignInCode, language, Button.Code)
    }

    override fun resetPassword(language: String) {
        sendCode(Step.ResetCode, language, Button.Reset)
    }

    override fun sendAgain(language: String) {
        sendCode(state.value.step, language, Button.Code)
    }

    override fun createAccount() = edit { copy(step = Step.Create, password = "") }

    override fun back() = edit { copy(step = Step.SignIn, code = "", password = "", name = "") }

    private fun sendCode(next: Step, language: String, button: Button = Button.Main) = run(button) {
        val sent = driver.accounts.sendCode(state.value.email, language)
        mutable.update { it.copy(step = next, code = "", password = "", waitSeconds = sent.next_code_in_seconds) }
        countdown?.cancel()
        countdown = viewModelScope.launch {
            while (state.value.waitSeconds > 0) {
                delay(1_000)
                mutable.update { it.copy(waitSeconds = it.waitSeconds - 1) }
            }
        }
    }

    private fun edit(change: SignInUiState.() -> SignInUiState) = mutable.update { it.change().copy(problem = null, problemField = null) }

    private fun run(button: Button = Button.Main, work: suspend () -> Unit): Job? {
        if (state.value.busy != null) return null
        mutable.update { it.copy(busy = button, problem = null, problemField = null) }
        return viewModelScope.launch {
            try {
                work()
            } catch (refused: Refused) {
                mutable.update { it.copy(problem = refused.key, problemField = refused.field) }
            } finally {
                mutable.update { it.copy(busy = null) }
            }
        }
    }

    private companion object {
        const val CODE_LENGTH = 6
    }
}
