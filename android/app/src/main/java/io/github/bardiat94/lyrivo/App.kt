package io.github.bardiat94.lyrivo

import android.app.ActivityManager
import android.app.Application
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import java.io.File

fun isTelevision(app: Context) =
    app.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK) ||
        app.resources.configuration.uiMode and Configuration.UI_MODE_TYPE_MASK == Configuration.UI_MODE_TYPE_TELEVISION

class App : Application() {
    override fun onCreate() {
        super.onCreate()
        // The helper that prepares the player script needs none of this.
        if (process() != packageName) return
        Host.app = this
        Settings.open(this, isTelevision(this))
        Engine.start(this, Host::class.java, cacheDir.path, File(filesDir, "data").path, File(filesDir, "config").path)
        val main = Handler(Looper.getMainLooper())
        val playback = Playback(this)
        Now.follow({ main.post { DownloadService.refresh(this) } }) { main.post(playback::update) }
    }

    private fun process(): String? {
        if (Build.VERSION.SDK_INT >= 28) return getProcessName()
        return getSystemService(ActivityManager::class.java).runningAppProcesses?.find { it.pid == Process.myPid() }?.processName
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= TRIM_MEMORY_BACKGROUND && process() == packageName) Covers.forget()
    }
}
