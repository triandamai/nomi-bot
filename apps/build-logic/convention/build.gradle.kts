plugins {
    `kotlin-dsl`
}

group = "app.foundation.build"

kotlin {
    jvmToolchain(libs.versions.jvm.toolchain.get().toInt())
}

dependencies {
    // compileOnly: the root build puts these plugins on the classpath (apply false).
    compileOnly(libs.gradle.plugin.kotlin)
    compileOnly(libs.gradle.plugin.android)
    compileOnly(libs.gradle.plugin.compose)
    compileOnly(libs.gradle.plugin.compose.compiler)
}

gradlePlugin {
    plugins {
        register("library") {
            id = "foundation.library"
            implementationClass = "LibraryPlugin"
        }
        register("feature") {
            id = "foundation.feature"
            implementationClass = "FeaturePlugin"
        }
        register("compose") {
            id = "foundation.compose"
            implementationClass = "ComposePlugin"
        }
    }
}
