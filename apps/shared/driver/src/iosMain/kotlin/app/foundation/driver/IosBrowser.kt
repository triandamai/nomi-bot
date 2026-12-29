package app.foundation.driver

import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import platform.AuthenticationServices.ASWebAuthenticationPresentationContextProvidingProtocol
import platform.AuthenticationServices.ASWebAuthenticationSession
import platform.Foundation.NSBundle
import platform.Foundation.NSURL
import platform.UIKit.UIApplication
import platform.UIKit.UIWindow
import platform.darwin.NSObject

/** The system's sheet for signing in elsewhere. It closes itself when the website sends the person back. */
internal class IosBrowser : Browser {
    // The session doesn't hold on to it.
    private val window = object : NSObject(), ASWebAuthenticationPresentationContextProvidingProtocol {
        override fun presentationAnchorForWebAuthenticationSession(session: ASWebAuthenticationSession): UIWindow? =
            UIApplication.sharedApplication.windows.firstNotNullOfOrNull { it as? UIWindow }
    }

    override suspend fun visit(page: (to: String) -> String): Map<String, String>? = withContext(Dispatchers.Main) {
        suspendCancellableCoroutine { waiting ->
            val session = ASWebAuthenticationSession(
                uRL = NSURL(string = page("app")),
                callbackURLScheme = NSBundle.mainBundle.bundleIdentifier,
                completionHandler = { address, _ -> waiting.resume(address?.absoluteString?.let(::arrivedWith)) },
            )
            session.presentationContextProvider = window
            waiting.invokeOnCancellation { session.cancel() }
            session.start()
        }
    }
}
