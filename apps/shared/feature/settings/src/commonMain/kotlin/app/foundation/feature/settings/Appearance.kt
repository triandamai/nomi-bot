package app.foundation.feature.settings

import app.foundation.designsystem.ThemeChoice
import app.foundation.driver.Preferences
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** How the app looks on this device. */
class Appearance(private val preferences: Preferences) {
    private val chosenTheme = MutableStateFlow(ThemeChoice.entries.find { it.name == preferences.read(THEME) } ?: ThemeChoice.System)
    val theme: StateFlow<ThemeChoice> = chosenTheme.asStateFlow()

    private val chosenLanguage = MutableStateFlow(preferences.read(LANGUAGE))

    /** Null is the language of the device. */
    val language: StateFlow<String?> = chosenLanguage.asStateFlow()

    fun theme(theme: ThemeChoice) {
        preferences.write(THEME, theme.name.takeIf { theme != ThemeChoice.System })
        chosenTheme.value = theme
    }

    fun language(language: String?) {
        preferences.write(LANGUAGE, language)
        chosenLanguage.value = language
    }

    private companion object {
        const val THEME = "theme"
        const val LANGUAGE = "language"
    }
}
