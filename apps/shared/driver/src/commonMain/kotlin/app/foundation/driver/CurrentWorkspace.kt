package app.foundation.driver

import app.foundation.proto.workspaces.Workspace
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn

/** The workspaces of the person signed in, and the one they are looking at. */
@OptIn(ExperimentalCoroutinesApi::class)
class CurrentWorkspace(private val driver: Driver, scope: CoroutineScope) {
    /** Null until they are known. */
    val all: StateFlow<List<Workspace>?> = whileSignedIn { driver.workspaces.watchList().map { it.answer?.items } }
        .stateIn(scope, SharingStarted.Eagerly, null)

    val current: StateFlow<Workspace?> = combine(
        all,
        whileSignedIn { driver.sync.watchHere().map { it.answer?.workspace_id } },
    ) { all, here -> all?.find { it.id == here } }.stateIn(scope, SharingStarted.Eagerly, null)

    suspend fun choose(id: String) {
        driver.sync.choose(id)
    }

    private fun <T> whileSignedIn(watch: () -> Flow<T?>): Flow<T?> =
        driver.status.map { it.signed_in }.distinctUntilChanged().flatMapLatest { if (it) watch() else flowOf(null) }
}
