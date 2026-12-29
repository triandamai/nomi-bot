package app.foundation.feature.projects

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.foundation.navigation.DetailPane
import app.foundation.navigation.ListPane
import app.foundation.navigation.Navigator
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object ProjectsPlace : NavKey

@Serializable
data class ProjectPlace(val id: String) : NavKey

fun PolymorphicModuleBuilder<NavKey>.projectsPlaces() {
    subclass(ProjectsPlace::class)
    subclass(ProjectPlace::class)
}

fun EntryProviderScope<NavKey>.projectsEntries(navigator: Navigator, projects: ProjectsViewModel, beside: Boolean) {
    entry<ProjectsPlace>(metadata = ListPane) {
        ProjectsRoute(
            model = projects,
            onOpen = { navigator.open(ProjectPlace(it)) },
            openId = (navigator.top as? ProjectPlace)?.id,
        )
    }
    entry<ProjectPlace>(metadata = DetailPane) { place ->
        ProjectDetailRoute(
            projectId = place.id,
            onDelete = {
                projects.delete(place.id)
                navigator.back()
            },
            onBack = if (beside) null else navigator::back,
        )
    }
}
