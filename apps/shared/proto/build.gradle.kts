plugins {
    alias(libs.plugins.foundation.library)
}

// The messages and clients written by `scripts/proto gen`.
kotlin {
    sourceSets.commonMain {
        kotlin.srcDir("../../../proto/gen/kotlin")
        dependencies {
            api(libs.wire.runtime)
            api(libs.coroutines.core)
        }
    }
}
