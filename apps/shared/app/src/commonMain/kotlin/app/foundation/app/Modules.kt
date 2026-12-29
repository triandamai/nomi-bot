package app.foundation.app

import app.foundation.driver.CurrentWorkspace
import app.foundation.driver.Driver
import app.foundation.feature.account.accountModule
import app.foundation.feature.crew.crewModule
import app.foundation.feature.home.homeModule
import app.foundation.feature.plugins.pluginsModule
import app.foundation.feature.projects.projectsModule
import app.foundation.feature.scout.scoutModule
import app.foundation.feature.settings.settingsModule
import app.foundation.files.filesModule
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import org.koin.dsl.module

/** Everything the app is made of. Add the module of a new feature here. */
fun appModules(driver: Driver) = listOf(
    module {
        single { driver }
        single { CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate) }
        single { CurrentWorkspace(get(), get()) }
    },
    accountModule(),
    filesModule(),
    homeModule(),
    projectsModule(),
    crewModule(),
    scoutModule(),
    pluginsModule(),
    settingsModule(),
)
