@file:OptIn(ExperimentalTestApi::class)

package app.foundation.testing

import androidx.compose.runtime.Composable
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
import app.foundation.designsystem.ThemeChoice
import app.foundation.designsystem.UiTheme
import java.io.File
import org.jetbrains.skia.EncodedImageFormat
import org.jetbrains.skia.Image
import org.jetbrains.skia.Surface

enum class Size(val width: Int, val height: Int) {
    SmallPhone(320, 568),
    Phone(390, 844),
    Tablet(820, 1180),
    Desktop(1280, 800),
}

/** Shows a screen in a window of the given size, in English unless told otherwise. */
fun screenTest(
    size: Size = Size.Phone,
    theme: ThemeChoice = ThemeChoice.Light,
    language: String = "en",
    screen: @Composable () -> Unit,
    test: ComposeUiTest.() -> Unit,
) = runDesktopComposeUiTest(width = size.width, height = size.height) {
    setContent { UiTheme(theme, language) { screen() } }
    test()
}

/**
 * Pictures of a screen in every size and theme, in `build/screens/<name>-<theme>.png`. Look at them.
 *
 * It fails if text is wider than the screen.
 */
fun pictures(name: String, language: String = "en", screen: @Composable () -> Unit, prepare: ComposeUiTest.() -> Unit = {}) {
    for (theme in listOf(ThemeChoice.Light, ThemeChoice.Dark)) {
        val pictures = Size.entries.map { size ->
            lateinit var picture: Image
            screenTest(size, theme, language, screen) {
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
