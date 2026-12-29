plugins {
    alias(libs.plugins.foundation.feature)
}

kotlin {
    sourceSets.commonMain.dependencies {
        implementation(projects.shared.files)
    }
}
