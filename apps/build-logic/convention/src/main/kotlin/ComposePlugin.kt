import com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget
import org.gradle.api.Plugin
import org.gradle.api.Project
import org.gradle.api.plugins.ExtensionAware
import org.gradle.kotlin.dsl.configure
import org.jetbrains.compose.ComposeExtension
import org.jetbrains.compose.resources.ResourcesExtension
import org.jetbrains.kotlin.gradle.dsl.KotlinMultiplatformExtension

/** A [LibraryPlugin] library with Compose, and screen tests that run on the desktop. */
class ComposePlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("foundation.library")
        pluginManager.apply("org.jetbrains.compose")
        pluginManager.apply("org.jetbrains.kotlin.plugin.compose")

        val extension = extensions.getByName("compose") as ComposeExtension
        val compose = extension.dependencies
        // Texts and fonts, as `app.foundation.feature.notes.resources.Res`.
        (extension as ExtensionAware).extensions.configure<ResourcesExtension> {
            packageOfResClass = "app.foundation." + path.removePrefix(":shared:").replace(':', '.') + ".resources"
            publicResClass = path == ":shared:designsystem"
        }
        extensions.configure<KotlinMultiplatformExtension> {
            // Packs the texts and fonts into the Android app.
            (this as ExtensionAware).extensions.configure<KotlinMultiplatformAndroidLibraryTarget>("android") {
                androidResources { enable = true }
            }
            sourceSets.commonMain.dependencies {
                implementation(libs.findLibrary("compose-runtime").get())
                implementation(libs.findLibrary("compose-foundation").get())
                implementation(libs.findLibrary("compose-ui").get())
                implementation(libs.findLibrary("compose-resources").get())
            }
            sourceSets.getByName("desktopTest").dependencies {
                implementation(compose.desktop.currentOs)
                implementation(libs.findLibrary("compose-ui-test").get())
                implementation(libs.findLibrary("junit4").get())
                implementation(libs.findLibrary("coroutines-swing").get())
            }
        }
    }
}
