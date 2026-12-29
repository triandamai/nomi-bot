package app.foundation.feature.settings

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.foundation.navigation.Navigator
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object SettingsPlace : NavKey

@Serializable
data class MembersPlace(val workspaceId: String) : NavKey

/** So that they can be saved. */
fun PolymorphicModuleBuilder<NavKey>.settingsPlaces() {
    subclass(SettingsPlace::class)
    subclass(MembersPlace::class)
}

fun EntryProviderScope<NavKey>.settingsEntries(navigator: Navigator, onPlugins: (() -> Unit)? = null) {
    entry<SettingsPlace> { SettingsRoute(onMembers = { navigator.open(MembersPlace(it)) }, onPlugins = onPlugins) }
    entry<MembersPlace> { place -> MembersRoute(place.workspaceId, navigator::back) }
}
