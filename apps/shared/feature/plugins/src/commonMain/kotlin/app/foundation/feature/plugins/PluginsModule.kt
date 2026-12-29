package app.foundation.feature.plugins

import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun pluginsModule() = module {
    viewModelOf(::PluginsViewModel)
}
