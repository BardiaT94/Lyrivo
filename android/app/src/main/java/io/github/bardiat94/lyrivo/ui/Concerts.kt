package io.github.bardiat94.lyrivo.ui

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Artists
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Link
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Ticket
import io.github.bardiat94.lyrivo.Tour
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

private val MONTH = DateTimeFormatter.ofPattern("MMM", Locale.US)
private val WEEKDAY = DateTimeFormatter.ofPattern("EEE", Locale.US)
private val WHOLE = DateTimeFormatter.ofPattern("EEEE, MMMM d, yyyy", Locale.US)

/** The concerts that are to come: of whom somebody follows, of whom they hear most, and near them of others. */
@Composable
fun ConcertsPage(room: PaddingValues) {
    val ui = LocalUi.current
    val all = Now.concerts
    val near = Now.near
    val columns = columns()
    // The place is chosen over this page: what is near there has to be asked for.
    LaunchedEffect(near.place) { if (near.place.isNotEmpty()) Ask.concerts() }
    Scroll(room) { side ->
        part(side, "top") {
            Column {
                Title("Concerts")
                Words(if (all.reading) if (all.of > 0) "Asking about artist ${minOf(all.done + 1, all.of)} of ${all.of}" else "Looking for concerts" else "Tickets from Ticketmaster, Bandsintown and others, through YouTube", body(14f), look.sub)
                all.trouble?.let { Trouble(it) { Ask.concerts() } }
            }
        }
        part(side, "head followed") { Heading("Artists you follow") }
        when {
            Now.who.state != "someone" -> part(side, "nobody") { Note("Sign in, and the concerts of the artists you follow come here.") }
            all.follows == null -> part(side, "whom") { Note("Reading whom you follow") }
            all.follows == 0 -> part(side, "none") { Note("You follow nobody yet. Open the page of an artist and tap Follow: all their concerts come here, wherever they are.") }
            else -> tours(side, "followed", all.followed, columns)
        }
        part(side, "head heard") { Heading("Artists you hear most") }
        if (all.heard.tours.isEmpty() && all.heard.quiet.isEmpty() && !all.reading) part(side, "heard nobody") { Note("Listen for a while, and the artists you hear most come here.") }
        else tours(side, "heard", all.heard, columns)
        part(side, "head others") { Heading(if (near.place.isEmpty()) "More near you" else "More near ${near.place}", if (near.place.isEmpty()) "Choose" else "Change", Icons.Place) { ui.sheet = Sheet.Near } }
        when {
            near.place.isEmpty() -> part(side, "nowhere") { Note("Say where you are, and other artists who play near you come here. It stays on this phone.") }
            all.others.tours.isEmpty() -> part(side, "nothing near") { Note("Nothing${near.miles?.let { " within $it miles" }.orEmpty()} so far. Each time you look here, a few more artists of your playlists and artists like yours are looked up.") }
            else -> tours(side, "others", all.others, columns)
        }
    }
}

/** How many tickets stand side by side. */
@Composable
fun columns() = ((LocalConfiguration.current.screenWidthDp - 22) / 310).coerceAtLeast(1)

private fun LazyListScope.tours(side: PaddingValues, name: String, artists: Artists, columns: Int) {
    artists.tours.forEachIndexed { k, t ->
        part(side, "$name ${t.id ?: t.name}") {
            val ui = LocalUi.current
            Row(Modifier.fillMaxWidth().padding(top = if (k > 0) 18.dp else 0.dp).heightIn(min = 60.dp).press(RoundedCornerShape(20.dp), "Artist ${t.name}, ${t.about}", deep = false) { ui.artist(Link(t.name, t.id)) }, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Cover(t.picture, 48.dp, 24.dp)
                Column(Modifier.weight(1f)) {
                    Name(t.name, semi(17f))
                    Words(t.about, body(13f), look.sub, lines = 2)
                }
                Drawn(Icons.Forward, look.sub, 22.dp)
            }
        }
        tickets(side, "$name ${t.id ?: t.name}", t, columns)
    }
    if (artists.quiet.isNotEmpty()) part(side, "$name quiet") { Note("No concerts now: ${artists.quiet}") }
    else if (artists.tours.isEmpty()) part(side, "$name wait") { Note("Looking for concerts") }
}

/** All concerts of an artist. */
fun LazyListScope.tickets(side: PaddingValues, name: String, t: Tour, columns: Int) {
    val rows = t.all.chunked(columns)
    items(rows.size, key = { "$name row $it" }, contentType = { "tickets" }) { k ->
        Row(Modifier.fillMaxWidth().padding(side).padding(vertical = 4.dp), Arrangement.spacedBy(10.dp)) {
            rows[k].forEach { One(it) }
            repeat(columns - rows[k].size) { Spacer(Modifier.weight(1f)) }
        }
    }
    if (t.cut) part(side, "$name cut") { Words("YouTube shows no more than these. On a long tour there can be later ones.", body(13f), look.sub, Modifier.padding(top = 6.dp)) }
}

/** A concert. A tap opens the seller's page in the browser. */
@Composable
private fun RowScope.One(c: Ticket) {
    val ui = LocalUi.current
    val look = look
    val context = LocalContext.current
    val date = remember(c.date) { LocalDate.parse(c.date) }
    val spoken = "Tickets, ${c.city}, ${c.venue}, ${date.format(WHOLE)}, ${c.time}" + c.near?.let { ", $it" }.orEmpty()
    Row(
        Modifier.weight(1f).press(RoundedCornerShape(20.dp), spoken) {
            when (c.sellers.size) {
                0 -> ui.said = "There are no tickets on offer now"
                1 -> if (!context.browse(c.sellers[0].url)) ui.said = "No browser could be opened"
                else -> ui.sheet = Sheet.Tickets(c)
            }
        }.background(look.veil(0.07f)).padding(8.dp),
        Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.widthIn(min = 58.dp).background(if (c.near != null) look.accent.copy(alpha = 0.32f) else look.veil(0.08f), RoundedCornerShape(13.dp)).padding(horizontal = 8.dp, vertical = 7.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Words(date.format(MONTH), semi(13f), if (c.near != null) look.text else look.sub, lines = 1)
            Words("${date.dayOfMonth}", bold(22f), lines = 1)
        }
        Column(Modifier.weight(1f), Arrangement.spacedBy(1.dp)) {
            Name(c.city.ifEmpty { c.venue }, semi())
            if (c.city.isNotEmpty() && c.venue.isNotEmpty()) Name(c.venue, body(13f), look.sub)
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                Words("${date.format(WEEKDAY)} ${c.time}".trim(), body(13f), look.sub, lines = 1)
                c.near?.let {
                    Drawn(Icons.Place, look.accentText, 15.dp, Modifier.padding(start = 5.dp))
                    Words(it, semi(13f), look.accentText, lines = 1)
                }
            }
        }
    }
}

/** Opens an address in the browser, or in the seller's own app; whether something could. */
fun Context.browse(url: String) = runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess

/** Where somebody is, and what is near for them. */
@Composable
fun NearSheet() = Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 8.dp), Arrangement.spacedBy(12.dp)) {
    val near = Now.near
    val keyboard = LocalSoftwareKeyboardController.current
    var typed by remember { mutableStateOf<String?>(null) }
    var asked by remember { mutableStateOf(false) }
    // Its whole name stands there once it is found; what is no place stays.
    LaunchedEffect(near) { if (asked && near.wrong == null) typed = null; asked = false }
    val done = { typed?.let { Ask.near(it); asked = true }; keyboard?.hide(); Unit }
    Column {
        Words("Where are you?", bold(20f))
        Words(near.wrong?.let { "No place is called “$it” here. Try a larger city, or add the state or the country." } ?: "For concerts near you. It stays on this phone.", body(14f), look.sub)
    }
    Field("City or ZIP code", typed ?: near.place, Icons.Place, done = done, action = ImeAction.Done, end = { if (typed != null) Round(Icons.Tick, "Take this place") { done() } }) { typed = it }
    Column {
        Words("What is near", semi())
        Words("Artists you follow or hear most are shown wherever they play", body(13f), look.sub, Modifier.padding(bottom = 8.dp))
        Choice(near.choices.map { it.name.removeSuffix(" miles") + if (it.miles == null) "" else " mi" }, near.choices.indexOfFirst { it.miles == near.miles }) { Ask.within(near.choices[it].miles) }
    }
}
