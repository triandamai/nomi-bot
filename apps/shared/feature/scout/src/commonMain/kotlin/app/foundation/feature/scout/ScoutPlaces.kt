package app.foundation.feature.scout

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object ScoutPlace : NavKey

fun PolymorphicModuleBuilder<NavKey>.scoutPlaces() {
    subclass(ScoutPlace::class)
}

fun EntryProviderScope<NavKey>.scoutEntries() {
    entry<ScoutPlace> { ScoutRoute() }
}
