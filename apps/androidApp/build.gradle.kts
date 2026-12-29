plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
}

val release = if (buildsRelease()) releaseServerUrl() else ""

android {
    namespace = "app.foundation.android"
    compileSdk = libs.versions.android.compileSdk.get().toInt()

    defaultConfig {
        applicationId = providers.gradleProperty("app.id").get()
        minSdk = libs.versions.android.minSdk.get().toInt()
        targetSdk = libs.versions.android.targetSdk.get().toInt()
        versionCode = providers.gradleProperty("app.versionCode").get().toInt()
        versionName = providers.gradleProperty("app.versionName").get()
        // The ones :shared:sdk builds the Rust SDK for.
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
        resValue("string", "app_name", providers.gradleProperty("app.name").get())
    }

    // Set by the release workflow. Without a key the release build stays unsigned, so it can't be shipped by accident.
    val keystore = System.getenv("ANDROID_KEYSTORE_PATH").orEmpty()
    if (keystore.isNotBlank()) {
        signingConfigs.create("release") {
            storeFile = file(keystore)
            storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("ANDROID_KEY_ALIAS")
            keyPassword = System.getenv("ANDROID_KEY_PASSWORD")
        }
    }

    buildTypes {
        debug { buildConfigField("String", "SERVER_URL", "\"${debugServerUrl(forAndroid = true)}\"") }
        release {
            buildConfigField("String", "SERVER_URL", "\"$release\"")
            signingConfig = signingConfigs.findByName("release")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
        resValues = true
    }

    sourceSets.getByName("main").jniLibs.directories.add(rootDir.resolve("shared/sdk/build/generated/uniffi/jniLibs").path)
}

tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach {
    dependsOn(":shared:sdk:cargoBuildAndroid")
}

kotlin {
    jvmToolchain(libs.versions.jvm.toolchain.get().toInt())
}

dependencies {
    implementation(projects.shared.app)
    implementation(libs.androidx.activity.compose)
    implementation(libs.lifecycle.runtime.compose)
}
