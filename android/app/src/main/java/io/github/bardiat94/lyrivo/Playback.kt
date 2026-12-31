package io.github.bardiat94.lyrivo

import android.app.ForegroundServiceStartNotAllowedException
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import android.view.KeyEvent
import androidx.compose.ui.graphics.asAndroidBitmap

/**
 * What Android has of the playing: the session that the lock screen, a headset, a watch and a
 * car's display talk to, who else wants to be heard, and keeping the phone awake for it.
 * Everything here is on the main thread.
 */
class Playback(private val app: Context) {
    companion object {
        const val ADD = "add"
        const val MIX = "mix"
        lateinit var session: MediaSession
            private set

        /** The cover of the song that is on, once it is here. */
        var cover: Bitmap? = null
            private set
        private var here: Playback? = null

        /** Nothing brings the music back by itself, not even the end of a phone call. */
        fun stop() {
            here?.pause()
        }
    }

    private val main = Handler(Looper.getMainLooper())
    private val sound = app.getSystemService(AudioManager::class.java)
    private val awake = app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lyrivo:play").apply { setReferenceCounted(false) }

    @Suppress("DEPRECATION")
    private val network = app.getSystemService(WifiManager::class.java).createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "lyrivo:play").apply { setReferenceCounted(false) }

    private var shown: Deck? = null
    private var inList = false
    private var coverOf: String? = null
    private var focused = false

    /** Another app is heard for a moment: the music goes on after it. */
    private var interrupted = false
    private var loud = false

    init {
        here = this
        session = MediaSession(app, "Lyrivo").apply {
            setCallback(Buttons(), main)
            val open = Intent(app, MainActivity::class.java)
            setSessionActivity(PendingIntent.getActivity(app, 0, open, PendingIntent.FLAG_IMMUTABLE))
            // After the app was closed, a car or a headset can start it again.
            val receiver = android.content.ComponentName(app, MediaButtons::class.java)
            if (Build.VERSION.SDK_INT >= 31) {
                setMediaButtonBroadcastReceiver(receiver)
            } else {
                @Suppress("DEPRECATION")
                setMediaButtonReceiver(PendingIntent.getBroadcast(app, 0, Intent(Intent.ACTION_MEDIA_BUTTON).setComponent(receiver), PendingIntent.FLAG_IMMUTABLE))
            }
        }
        // The headset was pulled out, or the car is gone: the phone stays silent.
        val noisy = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = pause()
        }
        app.registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    private fun play() {
        if (!Now.deck.on) Ask.toggle()
    }

    private fun pause() {
        interrupted = false
        if (Now.deck.on) Ask.toggle()
    }

    private inner class Buttons : MediaSession.Callback() {
        override fun onPlay() = play()
        override fun onPause() = pause()
        override fun onStop() = pause()
        override fun onSkipToNext() = Ask.next()
        override fun onSkipToPrevious() = Ask.previous()
        override fun onSeekTo(pos: Long) = Ask.seek(pos)

        override fun onCustomAction(action: String, extras: Bundle?) {
            val song = Now.deck.song ?: return
            when (action) {
                ADD -> if (Now.addList?.songs?.contains(song.id) == true) Ask.takeOut(song.id) else Ask.add(song)
                MIX -> Ask.mix(song)
            }
        }
    }

    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
        .setOnAudioFocusChangeListener({ change ->
            when (change) {
                AudioManager.AUDIOFOCUS_LOSS -> {
                    focused = false
                    pause()
                }
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (Now.deck.on) {
                    pause()
                    interrupted = true
                }
                AudioManager.AUDIOFOCUS_GAIN -> if (interrupted) {
                    interrupted = false
                    play()
                }
            }
        }, main)
        .build()

    /** What plays has changed. */
    fun update() {
        val deck = Now.deck
        // The phone's own buttons set how loud it is; a second volume would only confuse.
        if (!loud && deck.song != null) {
            loud = true
            if (deck.volume < 1f) Ask.volume(1f)
        }
        val before = shown
        val song = deck.song
        val list = song != null && Now.addList?.songs?.contains(song.id) == true
        if (deck == before && list == inList) return
        shown = deck
        inList = list
        if (song?.cover != coverOf) {
            coverOf = song?.cover
            cover = null
            song?.cover?.let { url ->
                Covers.get(url, 544) {
                    if (coverOf == url && it != null) {
                        cover = it.asAndroidBitmap()
                        describe()
                        PlayService.refresh()
                    }
                }
            }
        }
        if (deck.on) {
            if (!focused) {
                focused = sound.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
                // Somebody is on the phone.
                if (!focused) return pause()
            }
            awake.acquire(6 * 3600 * 1000L)
            network.acquire()
        } else {
            awake.release()
            network.release()
            if (focused && !interrupted) {
                sound.abandonAudioFocusRequest(focus)
                focused = false
            }
        }
        session.isActive = song != null
        describe()
        session.setPlaybackState(state(deck))
        if (deck.on && before?.on != true) start()
        PlayService.refresh()
    }

    private fun describe() {
        val song = shown?.song ?: return session.setMetadata(null)
        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_MEDIA_ID, song.id)
                .putString(MediaMetadata.METADATA_KEY_TITLE, song.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, song.by)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, song.album?.name)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, shown?.lengthMs ?: 0)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover)
                .build(),
        )
    }

    private fun state(d: Deck): PlaybackState {
        val can = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP or
            PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO
        val how = when (d.going) {
            "yes" -> PlaybackState.STATE_PLAYING
            "soon" -> PlaybackState.STATE_BUFFERING
            else -> PlaybackState.STATE_PAUSED
        }
        val b = PlaybackState.Builder().setActions(can).setState(how, d.ms, if (d.going == "yes") 1f else 0f, SystemClock.elapsedRealtime())
        Now.addList?.let {
            b.addCustomAction(ADD, if (inList) "Take out of ${it.title}" else "Add to ${it.title}", if (inList) R.drawable.added else R.drawable.add)
        }
        return b.addCustomAction(MIX, "Start mix", R.drawable.mix).build()
    }

    private fun start() {
        try {
            app.startForegroundService(Intent(app, PlayService::class.java))
        } catch (e: IllegalStateException) {
            // Android 12 and newer: not from the background. The music plays, but Android may
            // stop it; a button of the headset or the app itself brings the service back.
            if (Build.VERSION.SDK_INT >= 31 && e is ForegroundServiceStartNotAllowedException) Log.w("Lyrivo", "the service may not start now") else throw e
        }
    }
}

/** A headset's or a car's button when nothing of Lyrivo runs. That starts the app's process. */
class MediaButtons : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        @Suppress("DEPRECATION")
        val key = intent.getParcelableExtra<KeyEvent>(Intent.EXTRA_KEY_EVENT) ?: return
        if (intent.action != Intent.ACTION_MEDIA_BUTTON || key.action != KeyEvent.ACTION_DOWN) return
        when (key.keyCode) {
            KeyEvent.KEYCODE_MEDIA_PLAY, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, KeyEvent.KEYCODE_HEADSETHOOK -> {
                // Android allows it only if the service shows itself within seconds.
                context.startForegroundService(Intent(context, PlayService::class.java))
                if (!Now.deck.on) Ask.toggle()
            }
        }
    }
}
