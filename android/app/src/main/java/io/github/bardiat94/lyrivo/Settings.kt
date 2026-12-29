package io.github.bardiat94.lyrivo

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** What the user chose about how the app looks. */
object Settings {
    private lateinit var file: SharedPreferences

    /** The theme follows the system between these two, or stays the dark or the light one. */
    var dark by mutableStateOf("Catppuccin Mocha")
        private set
    var light by mutableStateOf("Catppuccin Latte")
        private set

    /** "system", "dark" or "light". */
    var mode by mutableStateOf("system")
        private set

    /** One of the accents by its name, or empty for the theme's own. */
    var accent by mutableStateOf("Peach")
        private set

    /** 0 off, 1 some, 2 a lot. */
    var glass by mutableStateOf(2)
        private set
    var moving by mutableStateOf(true)
        private set

    /** With a translation on, the original is the large text. */
    var originalLarge by mutableStateOf(false)
        private set

    /** The language somebody last read lyrics in. */
    var language by mutableStateOf("")
        private set

    fun open(app: Context, television: Boolean) {
        file = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
        dark = file.getString("dark", dark)!!
        light = file.getString("light", light)!!
        // A bright television in a dark room is no pleasure.
        mode = file.getString("mode", if (television) "dark" else mode)!!
        accent = file.getString("accent", accent)!!
        glass = file.getInt("glass", glass)
        moving = file.getBoolean("moving", moving)
        originalLarge = file.getBoolean("original_large", originalLarge)
        language = file.getString("language", language)!!
    }

    private fun keep(f: SharedPreferences.Editor.() -> Unit) = file.edit().apply(f).apply()

    fun theme(name: String, isDark: Boolean) {
        if (isDark) dark = name else light = name
        keep { putString(if (isDark) "dark" else "light", name) }
    }

    fun mode(m: String) { mode = m; keep { putString("mode", m) } }
    fun accent(name: String) { accent = name; keep { putString("accent", name) } }
    fun glass(n: Int) { glass = n; keep { putInt("glass", n) } }
    fun originalLarge(on: Boolean) { originalLarge = on; keep { putBoolean("original_large", on) } }
    fun language(code: String) { language = code; keep { putString("language", code) } }
    fun moving(on: Boolean) { moving = on; keep { putBoolean("moving", on) } }
}
