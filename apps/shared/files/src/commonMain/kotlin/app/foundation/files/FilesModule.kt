package app.foundation.files

import org.koin.core.module.dsl.viewModel
import org.koin.dsl.module

fun filesModule() = module {
    viewModel { (feature: String, ownerId: String) -> FilesViewModel(get(), get(), feature, ownerId) }
}
