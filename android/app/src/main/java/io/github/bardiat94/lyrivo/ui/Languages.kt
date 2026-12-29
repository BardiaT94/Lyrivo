package io.github.bardiat94.lyrivo.ui

import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Engine
import io.github.bardiat94.lyrivo.Settings
import io.github.bardiat94.lyrivo.Translation
import io.github.bardiat94.lyrivo.json
import java.util.Locale

/** A language lyrics can be translated to: Google's code, its own name, and the English one. */
class Language(val code: String, val name: String, val english: String)

private val all by lazy { json.decodeFromString<List<List<String>>>(Engine.languages()).map { (code, name, english) -> Language(code, name, english) } }

/** The one read last comes first, then those of the device. English does not count there: most devices speak it. */
fun languages(): List<Language> {
    val device = List(android.os.LocaleList.getDefault().size()) { google(android.os.LocaleList.getDefault()[it]) }.filter { it != "en" }
    val first = listOf(Settings.language) + device
    return all.sortedBy { l -> first.indexOf(l.code).let { if (it < 0) first.size else it } }
}

/** Android's code for a language, as Google Translate has it. */
private fun google(l: Locale) = when (l.language) {
    "he" -> "iw"
    "nb", "nn" -> "no"
    "zh" -> if (l.script == "Hant" || l.country in setOf("TW", "HK", "MO")) "zh-TW" else "zh-CN"
    else -> l.language
}

/** "English, as they are sung". What language it is, only a translation tells. */
fun sungIn(t: Translation?) = all.find { it.code == t?.from }?.let { "${it.english}, as they are sung" } ?: "As they are sung"

fun translate(to: Language) {
    Settings.language(to.code)
    Ask.translate(to.code)
}
