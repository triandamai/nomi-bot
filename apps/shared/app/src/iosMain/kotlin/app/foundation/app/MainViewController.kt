package app.foundation.app

import androidx.compose.ui.window.ComposeUIViewController
import androidx.lifecycle.compose.LifecycleStartEffect
import app.foundation.driver.startIosDriver
import platform.UIKit.UIViewController

private lateinit var serverUrl: String
private val running by lazy { startIosDriver(serverUrl) }

/** The whole app, for Swift to show. */
@Suppress("unused", "FunctionName")
fun MainViewController(serverUrl: String): UIViewController {
    app.foundation.app.serverUrl = serverUrl
    return ComposeUIViewController {
        LifecycleStartEffect(Unit) {
            running.setActive(true)
            onStopOrDispose { running.setActive(false) }
        }
        App(running.driver)
    }
}
