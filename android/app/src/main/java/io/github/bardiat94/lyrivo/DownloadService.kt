package io.github.bardiat94.lyrivo

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log

/** Keeps the app alive while playlists are downloaded, and shows how far they are. The engine does the work. */
class DownloadService : Service() {
    companion object {
        private const val CHANNEL = "download"
        private const val ID = 2
        private const val STOP = "stop"
        private var here: DownloadService? = null

        /** Android gave no more time for today: it goes on when the app is open. */
        private var tired = false

        private val coming get() = Now.downloads.entries.firstOrNull { it.value.state == "coming" }

        /** After downloads changed. Android lets it begin only while the app is seen or plays. */
        fun refresh(app: Context) {
            val now = here
            if (coming == null) now?.end() else if (now != null) now.show()
            else if (!tired) try {
                app.startForegroundService(Intent(app, DownloadService::class.java))
            } catch (e: IllegalStateException) {
                Log.i("Lyrivo", "downloads go on without a notification: $e")
            }
        }

        fun seen() { tired = false }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        here = this
        val channel = NotificationChannel(CHANNEL, "Downloads", NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) }
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        // At once: it may be over before Android says that it has started.
        front()
    }

    private fun front() = if (Build.VERSION.SDK_INT >= 29) startForeground(ID, note(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(ID, note())

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        front()
        // Of the one the notification is about; what is here of it stays.
        if (intent?.action == STOP) intent.getStringExtra(STOP)?.let { Ask.stopDownload(it) }
        if (coming == null) end()
        return START_NOT_STICKY
    }

    private fun show() = getSystemService(NotificationManager::class.java).notify(ID, note())

    private fun note(): Notification {
        val (list, d) = coming?.toPair() ?: ("" to Download())
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(this, 0, Intent(this, DownloadService::class.java).setAction(STOP).putExtra(STOP, list), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.verses)
            .setContentTitle("Downloading ${Now.library.lists.find { it.id == list }?.title.orEmpty()}".trim())
            .setContentText("${d.here} of ${d.all} songs")
            .setProgress(d.all, d.here, d.all == 0)
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, "Stop here", stop).build())
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
    }

    private fun end() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        tired = true
        end()
    }

    override fun onDestroy() {
        here = null
        super.onDestroy()
    }
}
