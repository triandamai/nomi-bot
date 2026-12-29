package app.foundation.android

import android.app.Application
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.foundation.app.App
import app.foundation.driver.RunningDriver
import app.foundation.driver.cameBack
import app.foundation.driver.canChooseFiles
import app.foundation.driver.startAndroidDriver

class FoundationApplication : Application() {
    val running: RunningDriver by lazy { startAndroidDriver(this, BuildConfig.SERVER_URL) }
}

class MainActivity : ComponentActivity() {
    private val running get() = (application as FoundationApplication).running

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        canChooseFiles()
        setContent { App(running.driver) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        running.cameBack(intent)
    }

    override fun onStart() {
        super.onStart()
        running.setActive(true)
    }

    override fun onStop() {
        running.setActive(false)
        super.onStop()
    }
}
