package app.foundation.feature.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.designsystem.ThemeChoice
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class Me(val name: String, val email: String)

data class DeviceItem(val id: String, val name: String, val phone: Boolean, val current: Boolean)

data class InvitationItem(val id: String, val workspaceName: String)

data class WorkspaceItem(val id: String, val name: String, val personal: Boolean)

data class SettingsUiState(
    /** Null while loading, or if this device doesn't know. */
    val me: Me? = null,
    val devices: List<DeviceItem>? = null,
    val invitations: List<InvitationItem> = emptyList(),
    val workspaces: List<WorkspaceItem> = emptyList(),
    /** The one they are looking at. */
    val workspace: WorkspaceItem? = null,
    /** Some changes only exist on this device. */
    val unsent: Boolean = false,
    val theme: ThemeChoice = ThemeChoice.System,
    /** Null is the language of the device. */
    val language: String? = null,
    /** The key of why something is missing. */
    val problem: String? = null,
    val busy: Boolean = false,
    /** The key of why something couldn't be done. */
    val failed: String? = null,
)

/** What someone can do in the settings. */
interface SettingsActions {
    fun tryAgain()
    fun forgetFailure()
    fun rename(name: String, done: () -> Unit)
    fun theme(theme: ThemeChoice)
    fun language(language: String?)
    fun chooseWorkspace(id: String)
    fun createWorkspace(name: String, done: () -> Unit)
    fun join(invitationId: String)
    fun signOutDevice(id: String)
    fun signOut()
}

@OptIn(ExperimentalCoroutinesApi::class, ExperimentalUuidApi::class)
class SettingsViewModel(
    private val driver: Driver,
    private val workspace: CurrentWorkspace,
    private val appearance: Appearance,
) : ViewModel(), SettingsActions {
    private val mutable = MutableStateFlow(SettingsUiState(theme = appearance.theme.value, language = appearance.language.value))
    val state: StateFlow<SettingsUiState> = mutable.asStateFlow()

    private val attempts = MutableStateFlow(0)
    private val task = Task(viewModelScope) { busy, failed -> mutable.update { it.copy(busy = busy, failed = failed) } }

    init {
        viewModelScope.launch {
            combine(workspace.all, workspace.current) { all, current ->
                val items = all.orEmpty().map { WorkspaceItem(it.id, it.name, it.personal) }
                items to items.find { it.id == current?.id }
            }.collect { (all, current) -> mutable.update { it.copy(workspaces = all, workspace = current) } }
        }
        viewModelScope.launch { driver.status.collect { status -> mutable.update { it.copy(unsent = status.unsent > 0) } } }
        viewModelScope.launch { attempts.flatMapLatest { account() }.collect { change -> mutable.update(change) } }
    }

    override fun tryAgain() {
        attempts.value++
    }

    override fun forgetFailure() = task.forget()

    override fun rename(name: String, done: () -> Unit) = task.run {
        driver.accounts.updateMe(name)
        done()
    }

    override fun theme(theme: ThemeChoice) {
        appearance.theme(theme)
        mutable.update { it.copy(theme = theme) }
    }

    override fun language(language: String?) {
        appearance.language(language)
        mutable.update { it.copy(language = language) }
    }

    override fun chooseWorkspace(id: String) = task.run { workspace.choose(id) }

    override fun createWorkspace(name: String, done: () -> Unit) = task.run {
        workspace.choose(driver.workspaces.create(name, Uuid.generateV7().toString()).id)
        done()
    }

    override fun join(invitationId: String) = task.run {
        workspace.choose(driver.workspaces.acceptInvitation(invitationId).id)
    }

    override fun signOutDevice(id: String) = task.run { driver.accounts.signOutDevice(id) }

    override fun signOut() = task.run { driver.accounts.signOut() }

    private fun account() = combine(
        driver.accounts.watchMe(),
        driver.accounts.watchListDevices(),
        driver.workspaces.watchMyInvitations(),
    ) { me, devices, invitations ->
        { now: SettingsUiState ->
            now.copy(
                me = me.answer?.let { Me(it.name, it.email) },
                devices = devices.answer?.items?.sortedByDescending { it.current }
                    ?.map { DeviceItem(it.id, it.name, phone = it.platform == "android" || it.platform == "ios", it.current) },
                invitations = invitations.answer?.items.orEmpty().map { InvitationItem(it.id, it.workspace_name) },
                problem = me.problem ?: devices.problem ?: invitations.problem,
            )
        }
    }
}
