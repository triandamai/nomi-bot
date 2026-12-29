package app.foundation.feature.scout

import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun scoutModule() = module {
    viewModelOf(::ScoutViewModel)
}
