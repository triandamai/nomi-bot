import org.gradle.api.Project

/** The server debug builds talk to. */
fun Project.debugServerUrl(forAndroid: Boolean = false): String {
    val own = if (forAndroid) providers.gradleProperty("app.serverUrl.androidDebug").orNull else null
    return own ?: providers.gradleProperty("app.serverUrl").get()
}

/** The server release builds talk to. Building one without an https address stops here. */
fun Project.releaseServerUrl(): String {
    val url = providers.gradleProperty("app.serverUrl.release").orNull.orEmpty()
    check(url.startsWith("https://")) {
        "Set app.serverUrl.release to an https address in apps/gradle.properties, or pass -Papp.serverUrl.release=https://…"
    }
    return url
}

/** Whether this run builds something for people, by the names of the tasks asked for. */
fun Project.buildsRelease(): Boolean = gradle.startParameter.taskNames.any { asked ->
    val name = asked.substringAfterLast(':')
    "Release" in name || name.startsWith("package") && "Debug" !in name || name in setOf("assemble", "build", "bundle")
}
