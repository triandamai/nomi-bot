package app.foundation.driver

import android.content.Context
import android.content.Intent
import androidx.activity.ComponentActivity
import androidx.core.content.FileProvider
import io.github.vinceglb.filekit.FileKit
import io.github.vinceglb.filekit.dialogs.init
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Call it when the activity is made: Android gives what was chosen back to an activity. */
fun ComponentActivity.canChooseFiles() = FileKit.init(this)

internal fun androidFiles(context: Context): Files = SystemFiles(
    background = Dispatchers.IO,
    photosApart = true,
    copies = context.cacheDir.resolve("chosen").path,
    opener = { path, type -> show(context, File(path), type) },
)

/** Other apps may only see the cache, so they get a copy there. The next one replaces it. */
private suspend fun show(context: Context, file: File, type: String) {
    val copy = withContext(Dispatchers.IO) {
        val folder = context.cacheDir.resolve("opened")
        folder.deleteRecursively()
        file.copyTo(folder.resolve(file.name))
    }
    val address = FileProvider.getUriForFile(context, "${context.packageName}.FileKitFileProvider", copy)
    val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(address, type.ifEmpty { "*/*" })
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(intent)
}
