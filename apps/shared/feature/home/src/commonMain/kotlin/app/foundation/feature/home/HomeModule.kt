package app.foundation.feature.home

import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun homeModule() = module {
    viewModelOf(::HomeViewModel)
}
