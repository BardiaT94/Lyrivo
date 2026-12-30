package io.github.bardiat94.lyrivo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** What the user chose about how the app looks. */
object Settings {
    private lateinit var file: Keeper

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

    fun open(keeper: Keeper, television: Boolean) {
        file = keeper
        dark = file.text("dark", dark)
        light = file.text("light", light)
        // A bright television in a dark room is no pleasure.
        mode = file.text("mode", if (television) "dark" else mode)
        accent = file.text("accent", accent)
        glass = file.number("glass", glass)
        moving = file.flag("moving", moving)
        originalLarge = file.flag("original_large", originalLarge)
        language = file.text("language", language)
    }

    fun theme(name: String, isDark: Boolean) {
        if (isDark) dark = name else light = name
        file.keep(if (isDark) "dark" else "light", name)
    }

    fun mode(m: String) { mode = m; file.keep("mode", m) }
    fun accent(name: String) { accent = name; file.keep("accent", name) }
    fun glass(n: Int) { glass = n; file.keep("glass", n) }
    fun originalLarge(on: Boolean) { originalLarge = on; file.keep("original_large", on) }
    fun language(code: String) { language = code; file.keep("language", code) }
    fun moving(on: Boolean) { moving = on; file.keep("moving", on) }
}
