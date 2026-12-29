plugins {
    alias(libs.plugins.foundation.compose)
}

// DevTools is strictly debug-only: release builds never depend on :devtools.
val includeDevTools = !buildsRelease() && !providers.gradleProperty("app.release").map(String::toBoolean).getOrElse(false)

kotlin {
    listOf(iosArm64(), iosSimulatorArm64()).forEach { target ->
        target.binaries.framework {
            // `import Shared` in Swift
            baseName = "Shared"
            isStatic = true
        }
    }

    sourceSets {
        commonMain {
            kotlin.srcDir(if (includeDevTools) "src/debugMain/kotlin" else "src/releaseMain/kotlin")
            dependencies {
                api(projects.shared.driver)
                implementation(projects.shared.designsystem)
                implementation(projects.shared.files)
                implementation(projects.shared.navigation)
                implementation(projects.shared.feature.account)
                implementation(projects.shared.feature.home)
                implementation(projects.shared.feature.projects)
                implementation(projects.shared.feature.crew)
                implementation(projects.shared.feature.scout)
                implementation(projects.shared.feature.plugins)
                implementation(projects.shared.feature.settings)
                if (includeDevTools) implementation(projects.devtools)
                implementation(libs.navigation3.ui)
                implementation(libs.lifecycle.viewmodel.compose)
                implementation(libs.lifecycle.runtime.compose)
                implementation(libs.lifecycle.viewmodel.navigation3)
                implementation(libs.koin.core)
                implementation(libs.koin.compose)
                implementation(libs.koin.compose.viewmodel)
            }
        }
        getByName("desktopTest").dependencies {
            implementation(projects.shared.testing)
        }
    }
}
