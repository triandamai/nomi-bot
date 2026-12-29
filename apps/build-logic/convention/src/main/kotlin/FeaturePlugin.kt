import org.gradle.api.Plugin
import org.gradle.api.Project
import org.gradle.kotlin.dsl.configure
import org.jetbrains.kotlin.gradle.dsl.KotlinMultiplatformExtension

/** A feature: screens and their view models. It may not depend on other features. */
class FeaturePlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("foundation.compose")
        // For the places of Navigation 3, which are saved.
        pluginManager.apply("org.jetbrains.kotlin.plugin.serialization")

        extensions.configure<KotlinMultiplatformExtension> {
            sourceSets.commonMain.dependencies {
                implementation(project(":shared:designsystem"))
                implementation(project(":shared:driver"))
                implementation(project(":shared:navigation"))
                implementation(libs.findLibrary("lifecycle-viewmodel-compose").get())
                implementation(libs.findLibrary("lifecycle-runtime-compose").get())
                implementation(libs.findLibrary("koin-core").get())
                implementation(libs.findLibrary("koin-compose-viewmodel").get())
            }
            sourceSets.getByName("desktopTest").dependencies {
                implementation(project(":shared:testing"))
            }
        }
    }
}
