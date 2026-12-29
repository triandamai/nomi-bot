package app.foundation.driver

import app.foundation.proto.accounts.NewDevice
import app.foundation.sdk.SecretStore
import com.github.javakeyring.Keyring
import com.github.javakeyring.PasswordAccessException
import java.io.File
import java.net.InetAddress
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.nio.file.attribute.PosixFilePermissions
import java.util.Properties

fun startDesktopDriver(serverUrl: String, folder: File): RunningDriver {
    folder.mkdirs()
    return startDriver(
        serverUrl = serverUrl,
        folder = folder.resolve("data").path,
        secrets = openKeyring(folder.path) ?: FileSecrets(folder.resolve("secrets")),
        device = NewDevice(name = computerName(), platform = platformName()),
        preferences = FilePreferences(folder.resolve("preferences.properties")),
        browser = DesktopBrowser(),
        files = desktopFiles(),
    )
}

/** Where apps keep their data on this system. */
fun appFolder(
    appName: String,
    system: String = System.getProperty("os.name"),
    home: String = System.getProperty("user.home"),
    environment: Map<String, String> = System.getenv(),
): File = when {
    system.startsWith("Mac") -> File(home, "Library/Application Support/$appName")
    system.startsWith("Windows") -> File(environment["LOCALAPPDATA"] ?: "$home/AppData/Local", appName)
    else -> File(environment["XDG_DATA_HOME"]?.ifBlank { null } ?: "$home/.local/share", appName.lowercase())
}

internal fun platformName(system: String = System.getProperty("os.name")): String = when {
    system.startsWith("Mac") -> "macos"
    system.startsWith("Windows") -> "windows"
    else -> "linux"
}

private fun computerName(): String =
    runCatching { InetAddress.getLocalHost().hostName.substringBefore('.') }.getOrNull()?.ifBlank { null } ?: "Desktop"

/** The system's own password store. Null where it doesn't work, such as Linux without a keyring. */
private fun openKeyring(service: String): SecretStore? = runCatching {
    val keyring = Keyring.create()
    keyring.setPassword(service, "check", "works")
    check(keyring.getPassword(service, "check") == "works")
    keyring.deletePassword(service, "check")
    KeyringSecrets(keyring, service)
}.getOrNull()

private class KeyringSecrets(private val keyring: Keyring, private val service: String) : SecretStore {
    override fun read(key: String): String? = ignoringMissing { keyring.getPassword(service, key) }

    override fun write(key: String, value: String) = keyring.setPassword(service, key, value)

    override fun remove(key: String) {
        ignoringMissing { keyring.deletePassword(service, key) }
    }

    private fun <T> ignoringMissing(use: () -> T): T? = try {
        use()
    } catch (_: PasswordAccessException) {
        null
    }
}

/** Files only this user can read. */
internal class FileSecrets(private val folder: File) : SecretStore {
    override fun read(key: String): String? = folder.resolve(key).takeIf { it.isFile }?.readText()

    override fun write(key: String, value: String) = writeSafely(folder.resolve(key), value.encodeToByteArray())

    override fun remove(key: String) {
        folder.resolve(key).delete()
    }
}

internal class FilePreferences(private val file: File) : Preferences {
    private val stored = Properties().apply { if (file.isFile) file.inputStream().use(::load) }

    @Synchronized
    override fun read(key: String): String? = stored.getProperty(key)

    @Synchronized
    override fun write(key: String, value: String?) {
        if (value == null) stored.remove(key) else stored.setProperty(key, value)
        persist()
    }

    @Synchronized
    override fun all(): Map<String, String> =
        stored.stringPropertyNames().associateWith { stored.getProperty(it) }

    @Synchronized
    override fun clear() {
        stored.clear()
        persist()
    }

    private fun persist() {
        val bytes = java.io.ByteArrayOutputStream().also { stored.store(it, null) }.toByteArray()
        writeSafely(file, bytes)
    }
}

/** The file is either the old one or the whole new one, also if the computer stops halfway. */
private fun writeSafely(file: File, bytes: ByteArray) {
    file.parentFile.mkdirs()
    // On Windows the user's own folder is already private.
    val onlyMe = PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rw-------"))
    val posix = "posix" in file.toPath().fileSystem.supportedFileAttributeViews()
    val part = Files.createTempFile(file.parentFile.toPath(), file.name, null, *if (posix) arrayOf(onlyMe) else arrayOf())
    Files.write(part, bytes)
    Files.move(part, file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
}
