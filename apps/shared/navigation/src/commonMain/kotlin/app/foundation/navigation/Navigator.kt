package app.foundation.navigation

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.navigation3.runtime.NavBackStack
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.savedstate.serialization.SavedStateConfiguration
import kotlinx.serialization.modules.SerializersModule

/** Where someone is. The first place is a tab, the last is on screen, and back goes one up. */
class Navigator(val places: NavBackStack<NavKey>) {
    val tab: NavKey get() = places.first()
    val top: NavKey get() = places.last()

    fun tab(place: NavKey) {
        places.clear()
        places += place
    }

    /** Opens it from the tab, instead of what was open there. */
    fun open(place: NavKey) {
        if (place == top) return
        tab(tab)
        places += place
    }

    fun back() {
        if (places.size > 1) places.removeAt(places.lastIndex)
    }
}

/**
 * Survives the system closing the app in the background.
 *
 * @param known how to save the places of every feature.
 */
@Composable
fun rememberNavigator(start: NavKey, known: SerializersModule): Navigator {
    val configuration = remember(known) { SavedStateConfiguration { serializersModule = known } }
    val places = rememberNavBackStack(configuration, start)
    return remember(places) { Navigator(places) }
}
