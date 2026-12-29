plugins {
    alias(libs.plugins.foundation.compose)
}

// Helpers for screen tests, which run on the desktop.
kotlin {
    sourceSets.getByName("desktopMain").dependencies {
        api(projects.shared.designsystem)
        api(projects.shared.driver)
        api(libs.compose.ui.test)
        implementation(compose.desktop.currentOs)
    }
}
