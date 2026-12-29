import com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget
import org.gradle.api.Plugin
import org.gradle.api.Project
import org.gradle.api.plugins.ExtensionAware
import org.gradle.kotlin.dsl.configure
import org.jetbrains.kotlin.gradle.dsl.KotlinMultiplatformExtension

/** A Kotlin library for Android, iOS (device and simulator) and desktop. */
class LibraryPlugin : Plugin<Project> {
    override fun apply(target: Project) = with(target) {
        pluginManager.apply("org.jetbrains.kotlin.multiplatform")
        pluginManager.apply("com.android.kotlin.multiplatform.library")

        extensions.configure<KotlinMultiplatformExtension> {
            jvmToolchain(libs.versionInt("jvm-toolchain"))

            (this as ExtensionAware).extensions.configure<KotlinMultiplatformAndroidLibraryTarget>("android") {
                // `:shared:feature:notes` becomes `app.foundation.feature.notes`.
                namespace = "app.foundation." + path.removePrefix(":shared:").replace(':', '.')
                compileSdk = libs.versionInt("android-compileSdk")
                minSdk = libs.versionInt("android-minSdk")
            }

            iosArm64()
            iosSimulatorArm64()
            jvm("desktop")

            compilerOptions.freeCompilerArgs.add("-Xexpect-actual-classes")

            sourceSets.matching { it.name.endsWith("Test") }.configureEach {
                languageSettings.optIn("kotlinx.coroutines.ExperimentalCoroutinesApi")
            }
            sourceSets.commonTest.dependencies {
                implementation(kotlin("test"))
                implementation(libs.findLibrary("coroutines-test").get())
            }
        }
    }
}
