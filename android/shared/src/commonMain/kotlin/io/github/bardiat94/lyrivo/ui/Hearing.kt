package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.From
import io.github.bardiat94.lyrivo.Hearing
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.animates
import kotlin.math.sqrt

/** Saying what one looks for, where the phone can do that, and: which song is playing around here? While one listens, the other is gone. */
@Composable
fun EarButtons(before: () -> Unit) {
    val ui = LocalUi.current
    val state = Now.hearing.state
    if (state != "listening" && (ui.speakWindow != null || Now.speaks)) EarButton(Icons.Mic, state == "speaking", "Say what you look for", before) { ui.speakWindow?.invoke() ?: Ask.speak() }
    if (state != "speaking") EarButton(Icons.Recognize, state == "listening", "Which song is playing around you?", before) { Ask.hear() }
}

@Composable
private fun EarButton(icon: Icon, on: Boolean, name: String, before: () -> Unit, listen: () -> Unit) = Round(icon, if (on) "Stop listening" else name, color = if (on) look.accentText else look.text) {
    before()
    if (on) Ask.hearNoMore() else listen()
}

/** What is to be seen while the microphone is open, and when nothing came of it. */
@Composable
fun Ear(h: Hearing) = Column(Modifier.fillMaxWidth().padding(top = 28.dp, bottom = 24.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
    val listening = h.open
    val speech = h.state == "speaking" || h.state == "unsaid"
    val icon = if (speech) Icons.Mic else Icons.Recognize
    Sign(icon, listening, h.loud)
    val (title, under) = when (h.state) {
        "speaking" -> h.words.ifEmpty { "Say it" } to "The name of a song, an artist, or a line"
        "listening" -> "Listening" to "Let the music play. Most songs take about ten seconds."
        "nothing" -> "Nobody knows this song" to "Try it again closer to the music, or at a louder part. Humming does not work."
        else -> "That did not work" to h.trouble.orEmpty()
    }
    Column(Modifier.semantics { liveRegion = LiveRegionMode.Polite }, Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
        Words(title, semi(22f).copy(textAlign = TextAlign.Center))
        Words(under, body(15f).copy(textAlign = TextAlign.Center), look.sub, Modifier.widthIn(max = 340.dp))
    }
    Spacer(Modifier.height(6.dp))
    if (listening) Pill(null, "Stop") { Ask.hearNoMore() } else Pill(icon, "Try again", filled = true) { if (speech) Ask.speak() else Ask.hear() }
}

/** The sign in its circle. While it listens, rings go out from it, further where it is loud. */
@Composable
private fun Sign(icon: Icon, listening: Boolean, loud: Float) {
    val look = look
    val much by animateFloatAsState(if (listening) sqrt(loud).coerceAtMost(1f) else 0f, tween(140), label = "loud")
    val moves = listening && animates()
    val way = if (moves) rememberInfiniteTransition(label = "rings").animateFloat(0f, 1f, infiniteRepeatable(tween(2400, easing = LinearEasing), RepeatMode.Restart), label = "rings") else null
    Box(
        Modifier.size(210.dp).drawBehind {
            val (sign, most) = 46.dp.toPx() to 56.dp.toPx()
            if (way != null) for (k in 0..2) {
                val at = (way.value + k / 3f) % 1f
                drawCircle(look.accent.copy(alpha = (1f - at) * 0.7f), sign + most * at * (0.35f + 0.65f * much), style = Stroke(2.dp.toPx()))
            }
            if (listening) drawCircle(look.accent.copy(alpha = 0.25f), sign + 9.dp.toPx() * much)
            drawCircle(if (listening) look.fill else look.veil(0.10f), sign - 4.dp.toPx())
        },
        Alignment.Center,
    ) { Drawn(icon, if (listening) look.ink else look.sub, 36.dp) }
}

/** The song that was recognized, and what can be done with it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun HeardSong(h: Hearing) = Column(Modifier.padding(top = 14.dp).fillMaxWidth().background(look.veil(0.07f), RoundedCornerShape(24.dp)).padding(14.dp), Arrangement.spacedBy(14.dp)) {
    val ui = LocalUi.current
    val song = h.songs.firstOrNull()
    Row(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }, Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Cover(song?.cover, 104.dp, 16.dp)
        Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
            Words("You are hearing", body(13f), look.sub)
            Words(h.title, semi(20f), lines = 3)
            Words(song?.by ?: h.artist, body(15f), look.sub, lines = 2)
        }
    }
    if (song == null) {
        val none = if (Now.look.found.trouble == null) "YouTube Music does not have it under this name. These come closest." else "It could not be looked for on YouTube Music."
        return@Column Words(none, body(14f), look.sub)
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Pill(Icons.Play, "Play", filled = true) { Ask.play(From.Heard, 0) }
        Pill(Icons.Mix, "Start mix") { Ask.mix(song) }
        val list = Now.addList
        val has = list?.songs?.contains(song.id) == true
        Pill(if (has) Icons.Added else Icons.Add, if (list == null) "Add" else if (has) "In ${list.title}" else "Add to ${list.title}", on = has) { ui.add(song) }
    }
}
