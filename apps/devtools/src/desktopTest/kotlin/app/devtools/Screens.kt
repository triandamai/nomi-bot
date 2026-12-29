@file:OptIn(ExperimentalTestApi::class)

package app.devtools

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asSkiaBitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.v2.runDesktopComposeUiTest
import app.devtools.ui.Dev
import app.devtools.ui.DevTheme
import app.devtools.ui.DevToolsTheme
import app.devtools.ui.LocalTouch
import java.io.File
import java.util.Locale
import org.jetbrains.skia.EncodedImageFormat
import org.jetbrains.skia.Image
import org.jetbrains.skia.Surface

enum class Size(val width: Int, val height: Int, val touch: Boolean) {
    SmallPhone(320, 568, true),
    Phone(390, 844, true),
    Tablet(820, 1180, true),
    Desktop(1280, 800, false),
}

/** DevTools over an [app], in a window of the given size. */
fun screenTest(
    connection: DevToolsConnection,
    size: Size = Size.Phone,
    theme: DevToolsTheme = DevToolsTheme.Light,
    language: String = "en",
    around: @Composable (@Composable () -> Unit) -> Unit = { it() },
    app: @Composable () -> Unit,
    test: ComposeUiTest.() -> Unit,
) = runDesktopComposeUiTest(width = size.width, height = size.height) {
    // What the app does when someone chooses a language.
    Locale.setDefault(Locale.forLanguageTag(language))
    setContent {
        CompositionLocalProvider(LocalTouch provides size.touch) {
            around {
                DevTools(connection, theme, language, ownWindow = false) {
                    DevTheme(theme, language) { Box(Modifier.fillMaxSize().background(Dev.colors.surface)) { app() } }
                }
            }
        }
    }
    test()
}

/** Pictures in every size and theme, in `build/screens/<name>-<theme>.png`. Look at them. It fails if text is wider than the screen. */
fun pictures(
    name: String,
    connection: DevToolsConnection,
    language: String = "en",
    around: @Composable (@Composable () -> Unit) -> Unit = { it() },
    app: @Composable () -> Unit,
    prepare: ComposeUiTest.() -> Unit = {},
) {
    for (theme in listOf(DevToolsTheme.Light, DevToolsTheme.Dark)) {
        val pictures = Size.entries.map { size ->
            lateinit var picture: Image
            screenTest(connection, size, theme, language, around, app) {
                prepare()
                waitForIdle()
                onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Text)).fetchSemanticsNodes().forEach {
                    val box = it.boundsInWindow
                    check(box.left >= 0 && box.right <= size.width) { "$name, $size: too wide: ${it.config}" }
                }
                // The last root is the dialog, if there is one.
                val roots = onAllNodes(isRoot())
                picture = Image.makeFromBitmap(roots[roots.fetchSemanticsNodes().lastIndex].captureToImage().asSkiaBitmap())
            }
            picture
        }
        save("$name-$theme".lowercase(), pictures)
    }
}

private fun save(name: String, pictures: List<Image>) {
    val gap = 16
    val sheet = Surface.makeRasterN32Premul(pictures.sumOf { it.width + gap } + gap, pictures.maxOf { it.height } + 2 * gap)
    sheet.canvas.clear(0xFF7878A0.toInt())
    var x = gap
    pictures.forEach {
        sheet.canvas.drawImage(it, x.toFloat(), gap.toFloat())
        x += it.width + gap
    }
    val file = File("build/screens", "$name.png").apply { parentFile.mkdirs() }
    file.writeBytes(sheet.makeImageSnapshot().encodeToData(EncodedImageFormat.PNG)!!.bytes)
}

/** The text, once it is there: loading happens beside the test. */
fun ComposeUiTest.seen(text: String): SemanticsNodeInteraction {
    waitUntil("\"$text\" is on screen", 5_000) { onAllNodes(hasText(text)).fetchSemanticsNodes().size == 1 }
    return onNodeWithText(text)
}
