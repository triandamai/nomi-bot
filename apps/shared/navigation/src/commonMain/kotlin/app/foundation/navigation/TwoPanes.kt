package app.foundation.navigation

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.navigation3.runtime.NavEntry
import androidx.navigation3.scene.Scene
import androidx.navigation3.scene.SceneStrategy
import androidx.navigation3.scene.SceneStrategyScope
import app.foundation.designsystem.Ui

/** Marks a list whose items open beside it on a wide screen, and what opens there. */
val ListPane = mapOf<String, Any>("pane" to "list")
val DetailPane = mapOf<String, Any>("pane" to "detail")

private val NavEntry<*>.pane get() = metadata["pane"]

/** Shows a list and what was opened from it side by side. Everything else fills the screen. */
class TwoPanes<T : Any>(private val nothingOpen: @Composable () -> Unit) : SceneStrategy<T> {
    override fun SceneStrategyScope<T>.calculateScene(entries: List<NavEntry<T>>): Scene<T>? {
        val top = entries.last()
        val below = entries.getOrNull(entries.lastIndex - 1)
        return when {
            top.pane == "list" -> TwoPaneScene(top, null, entries.dropLast(1), nothingOpen)
            top.pane == "detail" && below?.pane == "list" -> TwoPaneScene(below, top, entries.dropLast(1), nothingOpen)
            else -> null
        }
    }
}

private class TwoPaneScene<T : Any>(
    private val list: NavEntry<T>,
    private val detail: NavEntry<T>?,
    override val previousEntries: List<NavEntry<T>>,
    private val nothingOpen: @Composable () -> Unit,
) : Scene<T> {
    // The same while another item opens, so the list stays where it is.
    override val key: Any = "two panes" to list.contentKey
    override val entries = listOfNotNull(list, detail)
    override val content: @Composable () -> Unit = {
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(320.dp).fillMaxHeight()) { list.Content() }
            Box(Modifier.width(1.dp).fillMaxHeight().background(Ui.colors.border))
            Box(Modifier.weight(1f).fillMaxHeight()) { detail?.Content() ?: nothingOpen() }
        }
    }
}
