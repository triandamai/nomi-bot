package app.foundation.app

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.devtools.DevTools
import app.devtools.DevToolsConnection
import app.devtools.DevToolsPreferences
import app.devtools.DevToolsStatus
import app.devtools.ui.DevToolsTheme
import app.foundation.designsystem.AppLanguage
import app.foundation.designsystem.ThemeChoice
import app.foundation.driver.Driver
import app.foundation.driver.Preferences
import app.foundation.feature.settings.Appearance
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapNotNull
import org.koin.compose.koinInject

/** The app with DevTools over it. This file is all that knows both. */
@Composable
internal fun WithDevTools(app: @Composable () -> Unit) {
    val driver = koinInject<Driver>()
    val appearance = koinInject<Appearance>()
    val theme by appearance.theme.collectAsStateWithLifecycle()
    val language by appearance.language.collectAsStateWithLifecycle()
    val connection = remember(driver) { SdkConnection(driver) }
    CompositionLocalProvider(AppLanguage provides language) {
        DevTools(
            connection,
            theme = when (theme) {
                ThemeChoice.System -> DevToolsTheme.System
                ThemeChoice.Light -> DevToolsTheme.Light
                ThemeChoice.Dark -> DevToolsTheme.Dark
            },
            language = language,
            app = app,
        )
    }
}

private class SdkConnection(private val driver: Driver) : DevToolsConnection {
    override val device = "${driver.device.name} (${driver.device.platform})"
    override val status = driver.status.map { DevToolsStatus(it.signed_in, it.online, it.unsent.toInt(), it.problems.toInt()) }
    override val preferences: DevToolsPreferences = object : DevToolsPreferences, Preferences by driver.preferences {}

    override suspend fun ask(method: String, request: String) =
        driver.raw.send("devtools", method, request.encodeToByteArray()).decodeToString()

    override fun watch(method: String) = driver.raw.watch("devtools", method).mapNotNull { it.answer?.decodeToString() }
}
