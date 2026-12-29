@file:OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)

package app.foundation.driver

import app.foundation.proto.accounts.NewDevice
import app.foundation.sdk.SecretStore
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.alloc
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.value
import platform.CoreFoundation.CFDictionaryAddValue
import platform.CoreFoundation.CFDictionaryCreateMutable
import platform.CoreFoundation.CFMutableDictionaryRef
import platform.CoreFoundation.CFRelease
import platform.CoreFoundation.CFTypeRefVar
import platform.CoreFoundation.kCFBooleanTrue
import platform.CoreFoundation.kCFTypeDictionaryKeyCallBacks
import platform.CoreFoundation.kCFTypeDictionaryValueCallBacks
import platform.Foundation.CFBridgingRelease
import platform.Foundation.CFBridgingRetain
import platform.Foundation.NSApplicationSupportDirectory
import platform.Foundation.NSBundle
import platform.Foundation.NSData
import platform.Foundation.NSFileManager
import platform.Foundation.NSString
import platform.Foundation.NSURLIsExcludedFromBackupKey
import platform.Foundation.NSUTF8StringEncoding
import platform.Foundation.NSUserDefaults
import platform.Foundation.NSUserDomainMask
import platform.Foundation.create
import platform.Foundation.dataUsingEncoding
import platform.Security.SecItemAdd
import platform.Security.SecItemCopyMatching
import platform.Security.SecItemDelete
import platform.Security.errSecSuccess
import platform.Security.kSecAttrAccessible
import platform.Security.kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
import platform.Security.kSecAttrAccount
import platform.Security.kSecAttrService
import platform.Security.kSecClass
import platform.Security.kSecClassGenericPassword
import platform.Security.kSecReturnData
import platform.Security.kSecValueData
import platform.UIKit.UIDevice

fun startIosDriver(serverUrl: String): RunningDriver {
    val preferences = Defaults()
    val secrets = KeychainSecrets(NSBundle.mainBundle.bundleIdentifier ?: "app")
    // The Keychain outlives a deleted app. After installing it again, start fresh.
    if (preferences.read(INSTALLED) == null) {
        secrets.removeAll()
        preferences.write(INSTALLED, "yes")
    }
    return startDriver(
        serverUrl = serverUrl,
        folder = dataFolder(),
        secrets = secrets,
        device = NewDevice(name = UIDevice.currentDevice.model, platform = "ios"),
        preferences = preferences,
        browser = IosBrowser(),
        files = iosFiles(),
    )
}

private const val INSTALLED = "installed"

private fun dataFolder(): String {
    val files = NSFileManager.defaultManager
    val support = files.URLForDirectory(NSApplicationSupportDirectory, NSUserDomainMask, null, true, null)
    val folder = checkNotNull(support?.URLByAppendingPathComponent("data", isDirectory = true))
    files.createDirectoryAtURL(folder, withIntermediateDirectories = true, attributes = null, error = null)
    // Not in backups: they could be put back on another phone, or bring deleted things back.
    folder.setResourceValue(true, forKey = NSURLIsExcludedFromBackupKey, error = null)
    return checkNotNull(folder.path)
}

private class KeychainSecrets(private val service: String) : SecretStore {
    override fun read(key: String): String? = memScoped {
        val found = alloc<CFTypeRefVar>()
        val status = withItem(key) { item ->
            CFDictionaryAddValue(item, kSecReturnData, kCFBooleanTrue)
            SecItemCopyMatching(item, found.ptr)
        }
        if (status != errSecSuccess) return null
        val data = CFBridgingRelease(found.value) as? NSData ?: return null
        NSString.create(data = data, encoding = NSUTF8StringEncoding)?.toString()
    }

    override fun write(key: String, value: String) {
        val data = CFBridgingRetain(NSString.create(string = value).dataUsingEncoding(NSUTF8StringEncoding))
        remove(key)
        withItem(key) { item ->
            CFDictionaryAddValue(item, kSecValueData, data)
            CFDictionaryAddValue(item, kSecAttrAccessible, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly)
            SecItemAdd(item, null)
        }
        CFRelease(data)
    }

    override fun remove(key: String) {
        withItem(key) { SecItemDelete(it) }
    }

    fun removeAll() {
        withItem(null) { SecItemDelete(it) }
    }

    private fun <T> withItem(key: String?, use: (CFMutableDictionaryRef) -> T): T {
        val item = checkNotNull(
            CFDictionaryCreateMutable(null, 0, kCFTypeDictionaryKeyCallBacks.ptr, kCFTypeDictionaryValueCallBacks.ptr),
        )
        val held = listOfNotNull(CFBridgingRetain(service), key?.let { CFBridgingRetain(it) })
        CFDictionaryAddValue(item, kSecClass, kSecClassGenericPassword)
        CFDictionaryAddValue(item, kSecAttrService, held[0])
        if (key != null) CFDictionaryAddValue(item, kSecAttrAccount, held[1])
        return try {
            use(item)
        } finally {
            held.forEach { CFRelease(it) }
            CFRelease(item)
        }
    }
}

private class Defaults : Preferences {
    private val stored = NSUserDefaults.standardUserDefaults

    override fun read(key: String): String? = stored.stringForKey(key)

    override fun write(key: String, value: String?) {
        if (value == null) stored.removeObjectForKey(key) else stored.setObject(value, forKey = key)
    }

    override fun all(): Map<String, String> {
        val domain = NSBundle.mainBundle.bundleIdentifier?.let { stored.persistentDomainForName(it) } ?: return emptyMap()
        return domain.entries.mapNotNull { (k, v) ->
            val key = k as? String ?: return@mapNotNull null
            v?.let { key to it.toString() }
        }.toMap()
    }

    override fun clear() {
        val id = NSBundle.mainBundle.bundleIdentifier ?: return
        stored.removePersistentDomainForName(id)
    }
}
