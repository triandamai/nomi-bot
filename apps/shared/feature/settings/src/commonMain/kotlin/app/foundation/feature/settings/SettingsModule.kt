package app.foundation.feature.settings

import app.foundation.driver.Driver
import org.koin.core.module.dsl.viewModel
import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun settingsModule() = module {
    single { Appearance(get<Driver>().preferences) }
    viewModelOf(::SettingsViewModel)
    viewModel { (workspaceId: String) -> MembersViewModel(get(), get(), workspaceId) }
}
