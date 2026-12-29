package app.foundation.feature.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.proto.workspaces.Role
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What someone may do in a workspace. Each may do more than the one before. */
enum class MemberRole { Member, Admin, Owner }

data class MemberItem(val id: String, val name: String, val email: String, val role: MemberRole)

/** Someone who hasn't joined yet. */
data class InvitedItem(val id: String, val email: String, val role: MemberRole)

data class MembersUiState(
    val workspaceName: String = "",
    /** What this person is. */
    val role: MemberRole = MemberRole.Member,
    val myId: String? = null,
    /** Null while loading, or if this device doesn't know. */
    val members: List<MemberItem>? = null,
    val invited: List<InvitedItem> = emptyList(),
    /** The key of why something is missing. */
    val problem: String? = null,
    val busy: Boolean = false,
    /** The key of why something couldn't be done. */
    val failed: String? = null,
) {
    val manages get() = role >= MemberRole.Admin

    /** An owner can only be changed by another owner, and nobody changes themself. */
    fun canChange(member: MemberItem) = manages && member.id != myId && (role == MemberRole.Owner || member.role != MemberRole.Owner)
}

/** What someone can do with the members. */
interface MembersActions {
    fun tryAgain()
    fun forgetFailure()
    fun invite(email: String, role: MemberRole, language: String, done: () -> Unit)
    fun cancelInvitation(id: String)
    fun remove(member: MemberItem, done: () -> Unit)
    fun changeRole(member: MemberItem, role: MemberRole, done: () -> Unit)
    fun leave(done: () -> Unit)
}

@OptIn(ExperimentalCoroutinesApi::class)
class MembersViewModel(
    private val driver: Driver,
    workspaces: CurrentWorkspace,
    private val workspaceId: String,
) : ViewModel(), MembersActions {
    private val mutable = MutableStateFlow(MembersUiState())
    val state: StateFlow<MembersUiState> = mutable.asStateFlow()

    private val attempts = MutableStateFlow(0)
    private val task = Task(viewModelScope) { busy, failed -> mutable.update { it.copy(busy = busy, failed = failed) } }

    init {
        viewModelScope.launch {
            workspaces.all.filterNotNull().collect { all ->
                // Not there when it is gone, or this person was removed from it.
                val workspace = all.find { it.id == workspaceId }
                mutable.update { it.copy(workspaceName = workspace?.name.orEmpty(), role = workspace?.role.shown()) }
            }
        }
        viewModelScope.launch { attempts.flatMapLatest { members() }.collect { change -> mutable.update(change) } }
    }

    override fun tryAgain() {
        attempts.value++
    }

    override fun forgetFailure() = task.forget()

    override fun invite(email: String, role: MemberRole, language: String, done: () -> Unit) = task.run {
        driver.workspaces.invite(workspaceId, email, role.sent(), language)
        done()
    }

    override fun cancelInvitation(id: String) = task.run { driver.workspaces.cancelInvitation(workspaceId, id) }

    override fun remove(member: MemberItem, done: () -> Unit) = task.run {
        driver.workspaces.removeMember(workspaceId, member.id)
        done()
    }

    override fun changeRole(member: MemberItem, role: MemberRole, done: () -> Unit) = task.run {
        if (role != member.role) driver.workspaces.changeRole(workspaceId, member.id, role.sent())
        done()
    }

    override fun leave(done: () -> Unit) = task.run {
        driver.workspaces.leave(workspaceId)
        done()
    }

    private fun members() = combine(driver.workspaces.watchMembers(workspaceId), driver.accounts.watchMe()) { members, me ->
        { now: MembersUiState ->
            now.copy(
                myId = me.answer?.id,
                members = members.answer?.items?.map { MemberItem(it.user_id, it.name, it.email, it.role.shown()) },
                invited = members.answer?.invitations.orEmpty().map { InvitedItem(it.id, it.email, it.role.shown()) },
                problem = members.problem ?: me.problem,
            )
        }
    }
}

private fun Role?.shown() = when (this) {
    Role.ROLE_OWNER -> MemberRole.Owner
    Role.ROLE_ADMIN -> MemberRole.Admin
    else -> MemberRole.Member
}

private fun MemberRole.sent() = when (this) {
    MemberRole.Owner -> Role.ROLE_OWNER
    MemberRole.Admin -> Role.ROLE_ADMIN
    MemberRole.Member -> Role.ROLE_MEMBER
}
