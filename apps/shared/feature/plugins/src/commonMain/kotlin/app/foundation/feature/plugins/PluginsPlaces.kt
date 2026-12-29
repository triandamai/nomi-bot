package app.foundation.feature.plugins

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.foundation.navigation.Navigator
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object PluginsPlace : NavKey

fun PolymorphicModuleBuilder<NavKey>.pluginsPlaces() {
    subclass(PluginsPlace::class)
}

fun EntryProviderScope<NavKey>.pluginsEntries(navigator: Navigator) {
    entry<PluginsPlace> { PluginsRoute(onBack = navigator::back) }
}
