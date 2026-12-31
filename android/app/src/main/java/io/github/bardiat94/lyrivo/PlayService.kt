package io.github.bardiat94.lyrivo

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.session.MediaSession
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper

/** Keeps the app alive while music plays, and shows it in the notifications. */
class PlayService : Service() {
    companion object {
        private const val CHANNEL = "play"
        private const val ID = 1

        /** Paused for this long, the service no longer holds on to the app. */
        private const val REST_MS = 10 * 60_000L
        private var here: PlayService? = null

        fun refresh() {
            here?.show()
        }
    }

    private val main = Handler(Looper.getMainLooper())
    private val rest = Runnable {
        stopForeground(STOP_FOREGROUND_DETACH)
        stopSelf()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        here = this
        val channel = NotificationChannel(CHANNEL, "Playing", NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) }
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            "previous" -> Ask.previous()
            "toggle" -> Ask.toggle()
            "next" -> Ask.next()
        }
        val note = note()
        if (Build.VERSION.SDK_INT >= 29) startForeground(ID, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK) else startForeground(ID, note)
        show()
        return START_NOT_STICKY
    }

    private fun show() {
        main.removeCallbacks(rest)
        if (!Now.deck.on) main.postDelayed(rest, REST_MS)
        if (Now.deck.song != null) getSystemService(NotificationManager::class.java).notify(ID, note())
    }

    private fun note(): Notification {
        val deck = Now.deck
        fun button(what: String, icon: Int, name: String): Notification.Action {
            val press = PendingIntent.getForegroundService(this, icon, Intent(this, PlayService::class.java).setAction(what), PendingIntent.FLAG_IMMUTABLE)
            return Notification.Action.Builder(Icon.createWithResource(this, icon), name, press).build()
        }
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.verses)
            .setContentTitle(deck.song?.title ?: "Lyrivo")
            .setContentText(deck.song?.by)
            .setLargeIcon(Playback.cover)
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(deck.on)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            // Android 13 and newer take the buttons from the session.
            .addAction(button("previous", R.drawable.previous, "Previous"))
            .addAction(if (deck.on) button("toggle", R.drawable.pause, "Pause") else button("toggle", R.drawable.play, "Play"))
            .addAction(button("next", R.drawable.next, "Next"))
            .setStyle(Notification.MediaStyle().setMediaSession(Playback.session.sessionToken).setShowActionsInCompactView(0, 1, 2))
            .build()
    }

    /** Swiped away in the list of apps: whoever closes Lyrivo wants it silent, and gone. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        // First, or the news that it stands still would bring the notification back.
        here = null
        Playback.stop()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        main.removeCallbacks(rest)
        here = null
        super.onDestroy()
    }
}

/** The app's window, from wherever. */
fun Context.openLyrivo() = startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
