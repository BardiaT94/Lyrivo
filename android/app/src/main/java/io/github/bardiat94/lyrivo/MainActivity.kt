package io.github.bardiat94.lyrivo

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.speech.RecognizerIntent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import android.graphics.Color
import io.github.bardiat94.lyrivo.ui.Phone
import io.github.bardiat94.lyrivo.ui.Television
import io.github.bardiat94.lyrivo.ui.Themed
import io.github.bardiat94.lyrivo.ui.Ui
import io.github.bardiat94.lyrivo.ui.look
import java.util.concurrent.CompletableFuture

class MainActivity : ComponentActivity() {
    private val ui = Ui()

    /** What somebody said in the window of the phone's own speech service. */
    private val spoken = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        r.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.takeIf { it.isNotBlank() }?.let { ui.search(it) }
    }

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
        // A phone without such a service has no button for it.
        if (!television && SPEAK.resolveActivity(packageManager) != null) ui.speakWindow = {
            try {
                spoken.launch(SPEAK)
            } catch (_: ActivityNotFoundException) {
                ui.speakWindow = null
            }
        }
        here = this
        if (state == null) heed(intent)
        // Without it the music plays, but the phone shows nothing of it among the notifications.
        // Android asks one thing at a time: the microphone goes first.
        if (Build.VERSION.SDK_INT >= 33 && !television && intent.action != HEAR && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        heed(intent)
    }

    /** From the tile among the quick settings, or the menu of the icon: listen at once. */
    private fun heed(i: Intent) {
        // Opened again from the list of open apps, it is the same wish as before, and done with.
        if (i.action == HEAR && i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0 && !isTelevision(this)) ui.hear()
    }

    @Deprecated("The newer way needs a launcher of its own")
    override fun onRequestPermissionsResult(code: Int, names: Array<String>, answers: IntArray) {
        @Suppress("DEPRECATION")
        super.onRequestPermissionsResult(code, names, answers)
        if (code == ASKED_TO_HEAR) answer?.complete(answers.firstOrNull() == PackageManager.PERMISSION_GRANTED)
    }

    /** Nobody sees any more that it listens. */
    override fun onStop() {
        super.onStop()
        if (Now.hearing.open) Ask.hearNoMore()
    }

    override fun onDestroy() {
        super.onDestroy()
        if (here === this) here = null
        answer?.complete(false)
    }

    companion object {
        const val HEAR = "io.github.bardiat94.lyrivo.HEAR"
        private const val ASKED_TO_HEAR = 2
        private val SPEAK = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_WEB_SEARCH)
            .putExtra(RecognizerIntent.EXTRA_PROMPT, "A song, an artist, or a line")
        private var here: MainActivity? = null
        @Volatile private var answer: CompletableFuture<Boolean>? = null

        /** Waits for the answer, on a thread of the engine's. */
        fun mayHear(app: Context): Boolean {
            if (app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) return true
            val said = CompletableFuture<Boolean>()
            answer = said
            onMain { here?.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), ASKED_TO_HEAR) ?: said.complete(false) }
            return said.get()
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
