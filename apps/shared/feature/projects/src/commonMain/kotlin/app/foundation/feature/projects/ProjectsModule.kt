package app.foundation.feature.projects

import org.koin.core.module.dsl.viewModel
import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun projectsModule() = module {
    viewModelOf(::ProjectsViewModel)
    viewModel { (id: String) -> ProjectDetailViewModel(get(), get(), id) }
}
