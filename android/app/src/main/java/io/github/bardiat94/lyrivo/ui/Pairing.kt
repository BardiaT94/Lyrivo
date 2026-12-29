package io.github.bardiat94.lyrivo.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import io.github.bardiat94.lyrivo.Televisions
import io.github.bardiat94.lyrivo.Televisions.Step

/** On the television: what to do on the phone, and the number for it. */
@Composable
fun PairScreen(number: String, linked: Boolean, back: () -> Unit) = CompositionLocalProvider(LocalTelevision provides true) {
    val look = look
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    Box(Modifier.fillMaxSize()) {
        Backdrop(Modifier.fillMaxSize())
        Row(Modifier.fillMaxSize().padding(horizontal = 84.dp, vertical = 40.dp), Arrangement.spacedBy(60.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(14.dp)) {
                Image(ownIcon(), null, Modifier.size(80.dp))
                Words("Sign in with your phone", bold(36f))
                val steps = listOf("Open Lyrivo on your phone, in the same Wi-Fi", "Go to Settings, then Sign in on a television", "Type this number there")
                steps.forEachIndexed { k, s ->
                    Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(36.dp).background(look.accent.copy(alpha = 0.36f), CircleShape), Alignment.Center) { Words("${k + 1}", semi(18f)) }
                        Words(s, body(20f))
                    }
                }
                Pill(null, "Not now", Modifier.padding(top = 8.dp).focusRequester(focus), click = back)
            }
            Box(Modifier.width(300.dp).background(look.veil(0.10f), RoundedCornerShape(32.dp)).padding(vertical = 34.dp, horizontal = 16.dp).semantics { liveRegion = LiveRegionMode.Polite }, Alignment.Center) {
                if (linked) Words("Your phone is here. Finish at Google's page on it.", semi(22f).copy(textAlign = TextAlign.Center))
                else Words(number, bold(74f).copy(letterSpacing = 0.12.em, fontFeatureSettings = "tnum"), lines = 1)
            }
        }
    }
}

/** On the phone: which television, and its number. */
@Composable
fun TelevisionPage(room: PaddingValues) = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(room), Arrangement.spacedBy(12.dp)) {
    val look = look
    val app = LocalContext.current.applicationContext
    val tvs = remember { Televisions(app) }
    DisposableEffect(tvs) {
        tvs.look()
        onDispose { tvs.close() }
    }
    var number by remember { mutableStateOf("") }
    var chosen by remember { mutableStateOf<String?>(null) }
    val all = tvs.found.values.sortedBy { it.name }
    val tv = all.find { it.name == chosen } ?: all.singleOrNull()
    BackTitle("Sign in on a television")
    if (tvs.step == Step.Done) return@Column Words("Done. ${tv?.name ?: "The television"} is signed in and reads your library now.", body(17f))
    Words("Open Lyrivo on the television and choose Sign in with your phone. It shows a number.", body(16f), look.sub)
    if (all.isEmpty()) {
        Note("Looking for a television in this Wi-Fi")
    } else if (all.size > 1) {
        Heading("Which one?")
        all.forEach { t -> Pill(if (t == tv) Icons.Tick else Icons.Television, t.name, Modifier.fillMaxWidth(), on = t == tv) { chosen = t.name } }
    } else {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) { Drawn(Icons.Television, look.accentText); Words(all[0].name, semi(17f)) }
    }
    if (tv != null) {
        val ready = number.length == 4 && tvs.step == Step.Number
        val start = { if (ready) tvs.signIn(tv, number) }
        BasicTextField(
            number, { n -> number = n.filter(Char::isDigit).map { Character.getNumericValue(it).toString() }.joinToString("").take(4) },
            Modifier.fillMaxWidth().background(look.veil(0.10f), RoundedCornerShape(28.dp)).padding(vertical = 18.dp).semantics { contentDescription = "The number on the television" },
            textStyle = bold(44f).copy(color = look.text, textAlign = TextAlign.Center, letterSpacing = 0.2.em), singleLine = true, cursorBrush = SolidColor(look.mark),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Go), keyboardActions = KeyboardActions { start() },
            decorationBox = { inner -> Box(contentAlignment = Alignment.Center) { if (number.isEmpty()) Words("0000", bold(44f).copy(letterSpacing = 0.2.em), look.veil(0.22f)); inner() } },
        )
        tvs.trouble?.let { Words(it, body(16f)) }
        val words = when (tvs.step) {
            Step.Asking -> "Asking the television"
            Step.Google -> "Google's page is open"
            Step.Giving -> "Handing it over"
            else -> "Go on to Google"
        }
        Pill(null, words, Modifier.fillMaxWidth(), filled = ready) { start() }
        Words("Google asks for your password once more: the television gets a sign-in of its own, and this phone keeps its own.", body(14f), look.sub)
    }
}
