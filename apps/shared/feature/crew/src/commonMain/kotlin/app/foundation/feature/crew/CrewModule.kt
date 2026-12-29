package app.foundation.feature.crew

import org.koin.core.module.dsl.viewModel
import org.koin.core.module.dsl.viewModelOf
import org.koin.dsl.module

fun crewModule() = module {
    viewModelOf(::CrewViewModel)
    viewModel { (conversationId: String, threadId: String, title: String) ->
        ChatViewModel(get(), get(), conversationId, threadId, title)
    }
}
