package io.github.bardiat94.lyrivo

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import android.graphics.Color
import io.github.bardiat94.lyrivo.ui.Phone
import io.github.bardiat94.lyrivo.ui.Television
import io.github.bardiat94.lyrivo.ui.Themed
import io.github.bardiat94.lyrivo.ui.Ui
import io.github.bardiat94.lyrivo.ui.look

class MainActivity : ComponentActivity() {
    private val ui = Ui()

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        enableEdgeToEdge()
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        val television = isTelevision(this)
        setContent {
            Themed {
                val dark = look.dark
                LaunchedEffect(dark) {
                    val style = if (dark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                    enableEdgeToEdge(style, style)
                }
                if (television) Television(ui) else Phone(ui)
            }
        }
        // Without it the music plays, but the phone shows nothing of it among the notifications.
        if (Build.VERSION.SDK_INT >= 33 && !television && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
    }

    /** What was shown grows old while the app is out of sight. */
    override fun onRestart() {
        super.onRestart()
        DownloadService.seen()
        Ask.seen()
        ui.arrived()
    }
}
