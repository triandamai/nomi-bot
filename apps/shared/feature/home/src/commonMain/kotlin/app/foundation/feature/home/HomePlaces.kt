package app.foundation.feature.home

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object HomePlace : NavKey

fun PolymorphicModuleBuilder<NavKey>.homePlaces() {
    subclass(HomePlace::class)
}

fun EntryProviderScope<NavKey>.homeEntries(onOpenProjects: () -> Unit, onOpenCrew: () -> Unit) {
    entry<HomePlace> {
        HomeRoute(onOpenProjects = onOpenProjects, onOpenCrew = onOpenCrew)
    }
}
