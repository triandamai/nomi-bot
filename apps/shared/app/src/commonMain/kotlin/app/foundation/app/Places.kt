package app.foundation.app

import androidx.navigation3.runtime.NavKey
import app.foundation.feature.crew.crewPlaces
import app.foundation.feature.home.homePlaces
import app.foundation.feature.plugins.pluginsPlaces
import app.foundation.feature.projects.projectsPlaces
import app.foundation.feature.scout.scoutPlaces
import app.foundation.feature.settings.settingsPlaces
import kotlinx.serialization.modules.SerializersModule
import kotlinx.serialization.modules.polymorphic

/** The places of every feature, so that the open ones can be saved. Add those of a new feature here. */
val places = SerializersModule {
    polymorphic(NavKey::class) {
        homePlaces()
        projectsPlaces()
        crewPlaces()
        scoutPlaces()
        pluginsPlaces()
        settingsPlaces()
    }
}
