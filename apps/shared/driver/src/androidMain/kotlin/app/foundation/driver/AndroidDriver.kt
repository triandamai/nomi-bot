package app.foundation.driver

import android.content.Context
import android.os.Build
import android.util.Base64
import app.foundation.proto.accounts.NewDevice
import app.foundation.sdk.SecretStore
import com.google.crypto.tink.Aead
import com.google.crypto.tink.KeyTemplates
import com.google.crypto.tink.RegistryConfiguration
import com.google.crypto.tink.aead.AeadConfig
import com.google.crypto.tink.integration.android.AndroidKeysetManager

fun startAndroidDriver(context: Context, serverUrl: String): RunningDriver = startDriver(
    serverUrl = serverUrl,
    // Not in backups: they could be put back on another phone, or bring deleted things back.
    folder = context.noBackupFilesDir.resolve("data").path,
    secrets = KeystoreSecrets(context.applicationContext),
    device = NewDevice(name = Build.MODEL, platform = "android"),
    preferences = SharedPreferences(context.applicationContext),
    browser = AndroidBrowser(context.applicationContext),
    files = androidFiles(context.applicationContext),
)

/** Encrypted with a key that never leaves the phone's Keystore. */
private class KeystoreSecrets(private val context: Context) : SecretStore {
    private val stored = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)
    private val cipher: Aead by lazy {
        AeadConfig.register()
        AndroidKeysetManager.Builder()
            .withSharedPref(context, "keyset", "secrets_keyset")
            .withKeyTemplate(KeyTemplates.get("AES256_GCM"))
            .withMasterKeyUri("android-keystore://secrets")
            .build()
            .keysetHandle
            .getPrimitive(RegistryConfiguration.get(), Aead::class.java)
    }

    // If the key is gone, the person has to sign in again.
    @Synchronized
    override fun read(key: String): String? = stored.getString(key, null)?.let {
        runCatching { cipher.decrypt(Base64.decode(it, Base64.NO_WRAP), key.encodeToByteArray()).decodeToString() }.getOrNull()
    }

    @Synchronized
    override fun write(key: String, value: String) {
        val encrypted = cipher.encrypt(value.encodeToByteArray(), key.encodeToByteArray())
        // Written right away, since a lost session would sign the person out.
        stored.edit().putString(key, Base64.encodeToString(encrypted, Base64.NO_WRAP)).commit()
    }

    @Synchronized
    override fun remove(key: String) {
        stored.edit().remove(key).commit()
    }
}

private class SharedPreferences(context: Context) : Preferences {
    private val stored = context.getSharedPreferences("preferences", Context.MODE_PRIVATE)

    override fun read(key: String): String? = stored.getString(key, null)

    override fun write(key: String, value: String?) {
        if (value == null) stored.edit().remove(key).apply() else stored.edit().putString(key, value).apply()
    }

    override fun all(): Map<String, String> =
        stored.all.entries.mapNotNull { (k, v) -> v?.let { k to it.toString() } }.toMap()

    override fun clear() {
        stored.edit().clear().apply()
    }
}
