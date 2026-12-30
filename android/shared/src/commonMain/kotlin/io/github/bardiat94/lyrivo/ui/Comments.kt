package io.github.bardiat94.lyrivo.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Comment
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Track
import io.github.bardiat94.lyrivo.Written

/** Rows of a comment that are seen at first. */
private const val FIRST = 6

/** One thing under another in the list; `under`: it belongs to the answers of that comment. */
private sealed interface Said {
    val key: String

    class One(val c: Comment, val answer: Boolean) : Said { override val key = "${if (answer) "a" else "c"} ${c.id}" }
    class End(val under: String, val a: Written) : Said { override val key = "end $under" }
}

/** What people wrote under the song: read only. It is asked for when somebody looks. */
@Composable
fun Comments(song: Track, modifier: Modifier) {
    val talk = Now.comments
    LaunchedEffect(song.id) { Ask.comments(song.id) }
    if (talk.song != song.id || talk.all.isEmpty()) return Box(modifier.fillMaxWidth()) {
        when {
            talk.song != song.id || talk.reading -> Note("Reading the comments")
            talk.trouble != null -> Trouble(talk.trouble) { Ask.comments(song.id) }
            talk.off -> Note("Comments are turned off for this song.")
            else -> Note("Nobody wrote anything here yet.")
        }
    }
    val look = look
    val open = remember(song.id) { mutableStateListOf<String>() }
    val whole = remember(song.id) { mutableStateListOf<String>() }
    val state = remember(song.id) { androidx.compose.foundation.lazy.LazyListState() }
    val all = buildList {
        for (c in talk.all) {
            add(Said.One(c, false))
            val a = talk.answers[c.id]?.takeIf { c.id in open } ?: continue
            a.all.forEach { add(Said.One(it, true)) }
            if (a.more || a.reading || a.trouble != null) add(Said.End(c.id, a))
        }
    }
    // More come before the last ones are seen.
    val near by remember(state) { derivedStateOf { state.layoutInfo.run { (visibleItemsInfo.lastOrNull()?.index ?: 0) >= totalItemsCount - 8 } } }
    LaunchedEffect(near, talk.all.size) { if (near && talk.more && !talk.reading && talk.trouble == null) Ask.moreComments() }
    LazyColumn(modifier.fillMaxWidth(), state, PaddingValues(top = 6.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        talk.count?.let { n -> item("count") { Words(if (n == "1") "1 comment" else "$n comments", body(14f), look.sub) } }
        items(all, key = { it.key }) { s ->
            when (s) {
                is Said.One -> OneComment(
                    s.c, Modifier.padding(start = if (s.answer) 46.dp else 0.dp), s.c.id in whole, if (s.c.answered && !s.answer) s.c.id in open else null,
                    { if (!whole.remove(s.c.id)) whole.add(s.c.id) },
                ) { if (!open.remove(s.c.id)) { open.add(s.c.id); if (talk.answers[s.c.id] == null) Ask.answers(s.c.id) } }
                is Said.End -> Box(Modifier.padding(start = 46.dp)) {
                    if (s.a.trouble != null) Trouble(s.a.trouble) { Ask.answers(s.under) }
                    else if (s.a.reading) Words("Reading the answers", body(14f), look.sub)
                    else Chip("More answers") { Ask.answers(s.under) }
                }
            }
        }
        if (talk.trouble != null) item("trouble") { Trouble(talk.trouble) { Ask.moreComments() } }
        else if (talk.reading) item("more") { Words("Reading more", body(14f), look.sub) }
    }
}

/** `open`: whether its answers are seen; null where it has none. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OneComment(c: Comment, modifier: Modifier, whole: Boolean, open: Boolean?, more: () -> Unit, answers: () -> Unit) = Row(modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    val look = look
    Cover(c.face, 34.dp, 17.dp, Modifier.offset(y = 2.dp))
    Column(Modifier.weight(1f)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            Name(c.by, semi(14f))
            if (c.artist) Box(Modifier.background(look.chosen, CircleShape).padding(horizontal = 8.dp, vertical = 1.dp)) { Words("Artist", semi(12f), look.accentText, lines = 1) }
            Words(c.moment, body(13f), look.sub, lines = 1)
        }
        var long by remember(c.id) { mutableStateOf(false) }
        val style = body(15f).let { if (rtl(c.text)) it.copy(textAlign = TextAlign.Right) else it }
        BasicText(c.text, Modifier.fillMaxWidth().padding(top = 2.dp), style.of(c.text).copy(color = look.text), { if (!whole && it.hasVisualOverflow) long = true }, TextOverflow.Ellipsis, maxLines = if (whole) Int.MAX_VALUE else FIRST)
        if (long) Box(Modifier.offset(x = (-12).dp).heightIn(min = 44.dp).press(CircleShape, click = more).padding(horizontal = 12.dp), Alignment.CenterStart) { Words(if (whole) "Less" else "Read all of it", semi(14f), look.accentText, lines = 1) }
        if (c.likes.isNotEmpty() || c.loved || open != null) FlowRow(Modifier.padding(top = if (open == null) 6.dp else 0.dp), Arrangement.spacedBy(14.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            if (c.likes.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                Drawn(Icons.Like, look.sub, 17.dp)
                Words(c.likes, body(13f), look.sub, lines = 1)
            }
            if (c.loved) Words("The artist likes it", body(13f), look.accentText, lines = 1)
            if (open != null) Row(
                Modifier.offset(x = (-10).dp).heightIn(min = 44.dp).press(CircleShape, click = answers).padding(horizontal = 10.dp), Arrangement.spacedBy(5.dp), Alignment.CenterVertically,
            ) {
                Words(when (c.count) { "" -> "Answers"; "1" -> "1 answer"; else -> "${c.count} answers" }, semi(14f), lines = 1)
                Drawn(if (open) Icons.Up else Icons.Down, look.sub, 18.dp)
            }
        }
    }
}
