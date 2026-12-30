package io.github.bardiat94.lyrivo.ui

import android.graphics.Typeface
import android.graphics.fonts.Font
import android.os.Build
import androidx.compose.ui.text.font.FontFamily
import io.github.bardiat94.lyrivo.application

actual fun fonts() = Fonts(family(500, "Vazirmatn-Regular.ttf"), family(640, "Vazirmatn-SemiBold.ttf"), family(700, "Vazirmatn-SemiBold.ttf"))

/** Each of ours has them already. */
actual fun persian(font: FontFamily?) = font

private fun family(weight: Int, persian: String): FontFamily {
    val assets = application.assets
    val exo = "Exo2-VariableFont_wght.ttf"
    val face = if (Build.VERSION.SDK_INT >= 29) {
        fun one(file: String, set: Font.Builder.() -> Unit) =
            android.graphics.fonts.FontFamily.Builder(Font.Builder(assets, file).apply(set).build()).build()
        // Both say that they are plain: the weight is chosen here, not by Android.
        val latin = one(exo) { setFontVariationSettings("'wght' $weight").setWeight(400).setSlant(0) }
        Typeface.CustomFallbackBuilder(latin).addCustomFallback(one(persian) { setWeight(400).setSlant(0) }).setSystemFallback("sans-serif").build()
    } else {
        Typeface.Builder(assets, exo).setFontVariationSettings("'wght' $weight").setFallback("sans-serif").build()
    }
    return FontFamily(face)
}
