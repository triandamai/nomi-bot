package app.foundation.feature.crew

import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.foundation.navigation.DetailPane
import app.foundation.navigation.ListPane
import app.foundation.navigation.Navigator
import kotlinx.serialization.Serializable
import kotlinx.serialization.modules.PolymorphicModuleBuilder
import kotlinx.serialization.modules.subclass

@Serializable
data object CrewPlace : NavKey

@Serializable
data class ChatPlace(
    val conversationId: String,
    val threadId: String,
    val title: String,
) : NavKey

fun PolymorphicModuleBuilder<NavKey>.crewPlaces() {
    subclass(CrewPlace::class)
    subclass(ChatPlace::class)
}

fun EntryProviderScope<NavKey>.crewEntries(navigator: Navigator, crew: CrewViewModel, beside: Boolean) {
    entry<CrewPlace>(metadata = ListPane) {
        CrewRoute(
            model = crew,
            onOpenAgent = { agent ->
                navigator.open(ChatPlace(conversationId = agent.id, threadId = "main", title = agent.name))
            },
            onOpenChannel = { channel ->
                navigator.open(ChatPlace(conversationId = channel.id, threadId = "main", title = channel.name))
            },
            openConversationId = (navigator.top as? ChatPlace)?.conversationId,
        )
    }
    entry<ChatPlace>(metadata = DetailPane) { place ->
        ChatRoute(
            conversationId = place.conversationId,
            threadId = place.threadId,
            title = place.title,
            onBack = if (beside) null else navigator::back,
        )
    }
}
