plugins {
    alias(libs.plugins.foundation.library)
}

kotlin {
    sourceSets {
        commonMain.dependencies {
            api(projects.shared.proto)
            api(libs.coroutines.core)
            implementation(projects.shared.sdk)
            implementation(libs.filekit)
        }
        androidMain.dependencies {
            implementation(libs.tink.android)
            implementation(libs.androidx.activity)
        }
        getByName("desktopMain").dependencies {
            implementation(libs.java.keyring)
        }
    }
}
