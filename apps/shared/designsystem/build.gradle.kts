plugins {
    alias(libs.plugins.foundation.compose)
}

kotlin {
    sourceSets.androidMain.dependencies {
        // For its WindowCompat.
        implementation(libs.androidx.activity.compose)
    }
}
