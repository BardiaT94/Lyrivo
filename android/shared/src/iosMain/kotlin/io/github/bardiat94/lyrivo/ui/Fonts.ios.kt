package io.github.bardiat94.lyrivo.ui

import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.platform.Font
import io.github.bardiat94.lyrivo.asset

// Each is plain to Compose: the weight is chosen here.

private val ours by lazy {
    val exo = asset("Exo2-VariableFont_wght.ttf")
    listOf(500, 640, 700).map { FontFamily(Font("Exo 2 $it", exo, FontWeight.Normal, variationSettings = FontVariation.Settings(FontVariation.weight(it)))) }
}
private val plain by lazy { FontFamily(Font("Vazirmatn", asset("Vazirmatn-Regular.ttf"), FontWeight.Normal)) }
private val strong by lazy { FontFamily(Font("Vazirmatn strong", asset("Vazirmatn-SemiBold.ttf"), FontWeight.Normal)) }

actual fun fonts() = Fonts(ours[0], ours[1], ours[2])

/** Compose looks for a letter that a font lacks in the system's fonts only, not in ours. */
actual fun persian(font: FontFamily?): FontFamily? = if (font == ours[0]) plain else strong
