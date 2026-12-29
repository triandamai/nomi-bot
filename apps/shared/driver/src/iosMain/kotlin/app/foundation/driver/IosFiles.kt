package app.foundation.driver

import io.github.vinceglb.filekit.dialogs.FileKitAssetRepresentationMode
import io.github.vinceglb.filekit.dialogs.FileKitDialogSettings
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSURL
import platform.UIKit.UIApplication
import platform.UIKit.UIDocumentInteractionController
import platform.UIKit.UIDocumentInteractionControllerDelegateProtocol
import platform.UIKit.UIViewController
import platform.UIKit.UIWindow
import platform.darwin.NSObject

internal fun iosFiles(): Files {
    val viewer = Viewer()
    return SystemFiles(
        background = Dispatchers.IO,
        photosApart = true,
        // JPEG instead of the iPhone's own format, which other devices often can't show.
        settings = FileKitDialogSettings(assetRepresentationMode = FileKitAssetRepresentationMode.Compatible),
        copies = NSTemporaryDirectory().trimEnd('/') + "/chosen",
        opener = { path, _ -> withContext(Dispatchers.Main) { viewer.show(path) } },
    )
}

/** The system's preview, or its list of apps for what it can't show. */
@OptIn(ExperimentalForeignApi::class)
private class Viewer : NSObject(), UIDocumentInteractionControllerDelegateProtocol {
    // Nobody else holds on to it while it's open.
    private var open: UIDocumentInteractionController? = null

    fun show(path: String) {
        val controller = UIDocumentInteractionController.interactionControllerWithURL(NSURL.fileURLWithPath(path))
        controller.delegate = this
        open = controller
        if (controller.presentPreviewAnimated(true)) return
        val view = onScreen().view
        if (!controller.presentOptionsMenuFromRect(view.bounds, view, true)) throw Refused("no_app")
    }

    override fun documentInteractionControllerViewControllerForPreview(controller: UIDocumentInteractionController): UIViewController =
        onScreen()

    private fun onScreen(): UIViewController {
        val windows = UIApplication.sharedApplication.windows.mapNotNull { it as? UIWindow }
        var top = (windows.firstOrNull { it.isKeyWindow() } ?: windows.firstOrNull())?.rootViewController ?: throw Refused("no_app")
        while (true) top = top.presentedViewController ?: return top
    }
}
