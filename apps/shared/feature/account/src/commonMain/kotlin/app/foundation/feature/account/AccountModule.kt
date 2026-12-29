package app.foundation.feature.account

import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun accountModule() = module {
    viewModelOf(::SignInViewModel)
}
