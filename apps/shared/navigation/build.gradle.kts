plugins {
    alias(libs.plugins.foundation.compose)
}

kotlin {
    sourceSets.commonMain.dependencies {
        api(libs.navigation3.runtime)
        implementation(libs.navigation3.ui)
        implementation(projects.shared.designsystem)
    }
}
