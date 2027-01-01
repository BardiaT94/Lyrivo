package io.github.bardiat94.lyrivo.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Known
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Settings
import io.github.bardiat94.lyrivo.blurs
import io.github.bardiat94.lyrivo.browse
import io.github.bardiat94.lyrivo.drawing

/** A remote has a Back button of its own. */
@Composable
fun BackTitle(title: String) = if (LocalTelevision.current) Title(title, Modifier.padding(bottom = 6.dp)) else {
    val ui = LocalUi.current
    Row(Modifier.offset(x = (-12).dp), verticalAlignment = Alignment.CenterVertically) {
        Round(Icons.Back, "Back") { ui.back() }
        Title(title)
    }
}

/** A setting: what it is, a line about it, and what it is now. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Option(name: String, note: String, end: @Composable () -> Unit) = FlowRow(Modifier.fillMaxWidth().padding(vertical = 8.dp), Arrangement.SpaceBetween, Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
    Column(Modifier.padding(end = 12.dp)) {
        Words(name, semi())
        Words(note, body(13f), look.sub)
    }
    end()
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsPage(room: PaddingValues) = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(room)) {
    val ui = LocalUi.current
    val look = look
    val tv = LocalTelevision.current
    BackTitle("Settings")
    Heading("Account")
    val who = Now.who
    who.accounts.all.forEach { AccountRow(it, who.state == "someone" && who.accounts.now == it.id, who.accounts.all.size > 1) }
    if (who.adding || who.state == "signing_in") {
        Note(if (tv) "The sign-in with your phone is open." else "Google's page is open. Sign in there, or go back to leave everything as it is.")
    } else {
        val first = who.accounts.all.isEmpty()
        Pill(if (first) null else Icons.Plus, if (!first) "Use another account" else if (tv) "Sign in with your phone" else "Sign in with Google", Modifier.padding(top = 6.dp), filled = first) { Ask.signIn() }
    }
    if (!tv && televisionPage != null) Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).press(RoundedCornerShape(18.dp), deep = false) { ui.go(Page.Television) }, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Two("Sign in on a television", "With this phone, without typing on a remote")
        Drawn(Icons.Forward, look.sub, 22.dp)
    }

    Heading("Look")
    if (blurs && !tv) {
        Option("Glass", "Off is easiest on the battery") { Choice(listOf("Off", "Some", "A lot"), Settings.glass) { Settings.glass(it) } }
    } else {
        Option("Light of the cover", "How much of it the pages show") { Choice(listOf("Off", "Some", "A lot"), Settings.glass) { Settings.glass(it) } }
    }
    Option("Moving lyrics", "Words light up as they are sung") { Choice(listOf("On", "Off"), if (Settings.moving) 0 else 1) { Settings.moving(it == 0) } }
    val modes = listOf("system", "dark", "light")
    Option("Dark or light", "Like the system, or always one of them") { Choice(listOf("System", "Dark", "Light"), modes.indexOf(Settings.mode)) { Settings.mode(modes[it]) } }
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).press(RoundedCornerShape(18.dp), deep = false) { ui.go(Page.Themes) }, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Two("Theme", look.name)
        Drawn(Icons.Forward, look.sub, 22.dp)
    }
    Column(Modifier.padding(vertical = 8.dp)) {
        Words("Color", semi())
        Words(Settings.accent.ifEmpty { "The theme's own" }, body(13f), look.sub)
        FlowRow(Modifier.offset(x = (-6).dp)) {
            val own = allThemes.themes.first { it.name == look.name }.accent
            (listOf(AccentDot("", own)) + allThemes.accents).forEach { a ->
                val on = Settings.accent == a.name
                Box(Modifier.size(48.dp).press(CircleShape, a.name.ifEmpty { "The theme's own color" }, Role.RadioButton) { Settings.accent(a.name) }.semantics { selected = on }, Alignment.Center) {
                    if (on) Spacer(Modifier.size(40.dp).border(2.dp, look.text, CircleShape))
                    Spacer(Modifier.size(30.dp).background(a.color.color(), CircleShape))
                }
            }
        }
    }

    Heading("Playing")
    Option("Default playlist", "Where one tap on Add puts a song") { Pill(Icons.Starred, Now.addList?.title ?: if (Now.library.noDefault) "Ask each time" else "Choose one") { ui.sheet = Sheet.AddList } }
    Option("Sleep timer", "The music fades out and stops") { Pill(Icons.Moon, stopsIn(Now.deck)?.let { "Stops $it" } ?: "Off") { ui.sheet = Sheet.Sleep } }

    Now.room?.let { room ->
        Heading("Data")
        val note = if (room.mostMb == 0) "Every song comes from the internet each time" else "What you have heard plays again without the internet. Now: ${room.used}"
        Option("Songs kept here", note) { Pill(Icons.Keep, room.now) { ui.sheet = Sheet.Keep } }
        Option("Ask before large downloads", "When they take more than 10 GB" + if (room.loaded.isEmpty()) "" else ". Now: ${room.loaded}") { Choice(listOf("On", "Off"), if (room.warn) 0 else 1) { Ask.warnLarge(it == 0) } }
        if (room.some) Option("Free the space", "The songs come from the internet again when you play them") { Pill(Icons.Delete, "Delete all") { ui.sheet = Sheet.Forget } }
        Option("Save data", "Lower quality, and no more of a song than you hear") { Choice(listOf("On", "Off"), if (room.saver) 0 else 1) { Ask.saveData(it == 0) } }
    }

    if (!tv) {
        Heading("Concerts", "All") { ui.go(Page.Concerts) }
        val near = Now.near
        val far = near.choices.find { it.miles == near.miles }?.let { if (it.miles == null) ", any distance" else ", ${it.name}" }.orEmpty()
        Option("Where you are", "For concerts near you. It stays on this phone") { Pill(Icons.Place, if (near.place.isEmpty()) "Choose" else near.place + far) { ui.sheet = Sheet.Near } }
    }

    Heading("About")
    val about = Now.about
    Row(Modifier.padding(vertical = 6.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Image(remember { drawing("icon/256.png") }, null, Modifier.size(64.dp))
        Words("Lyrivo ${about.version}" + Now.update?.let { ", and ${it.version} is out" }.orEmpty(), bold(20f))
    }
    about.words.forEach { Words(it, body(14.5f), look.sub, Modifier.padding(top = 8.dp)) }
    // A television has no browser.
    val check = "Check for a new version"
    if (tv && about.looks) Pill(Icons.Update, check, Modifier.padding(top = 14.dp)) { Ask.checkUpdate() }
    if (!tv) FlowRow(Modifier.padding(top = 14.dp), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
        if (about.looks) Chip(check, Icons.Update) { Ask.checkUpdate() }
        about.links.zip(listOf(Icons.Share, Icons.Talk, Icons.Info)).forEach { (link, icon) -> Chip(link[0], icon) { if (!browse(link[1])) ui.said = "No browser could be opened" } }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AccountRow(k: Known, on: Boolean, several: Boolean) = FlowRow(Modifier.fillMaxWidth().padding(vertical = 8.dp), Arrangement.SpaceBetween, Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
    Row(Modifier.padding(end = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Face(k.account.name, k.account.picture, 44.dp)
        Column {
            Words(k.account.name, semi(), lines = 1)
            val plan = if (k.account.premium) "YouTube Premium" else "Without Premium"
            Words(plan + if (on && several) ", listening now" else "", body(13f), look.sub)
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (!on) Pill(null, "Switch", filled = true) { Ask.switch(k.id) }
        Pill(null, "Sign out") { Ask.signOut(k.id) }
    }
}

/** The themes, dark ones and light ones, each as a small window of its colors. */
@Composable
fun ThemesPage(room: PaddingValues) {
    val look = look
    val follows = Settings.mode == "system"
    LazyVerticalGrid(GridCells.Adaptive(158.dp), Modifier.fillMaxSize(), contentPadding = room, horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item(span = { GridItemSpan(maxLineSpan) }) { BackTitle("Theme") }
        for (dark in listOf(look.dark, !look.dark)) {
            item(span = { GridItemSpan(maxLineSpan) }) { Heading(if (dark) "Dark" else "Light") }
            if (follows) item(span = { GridItemSpan(maxLineSpan) }) { Words(if (dark) "For when the system is dark." else "For when the system is light.", body(14f), look.sub) }
            themeCards(allThemes.themes.filter { it.dark == dark })
        }
    }
}

private fun LazyGridScope.themeCards(list: List<ThemeCard>) =
    items(list, key = { it.name }) { t ->
        val look = look
        val on = t.name == allThemes.known(if (t.dark) Settings.dark else Settings.light)
        Column(
            Modifier.press(RoundedCornerShape(18.dp), role = Role.RadioButton) {
                Settings.theme(t.name, t.dark)
                // Somebody who picks a light theme in a dark app wants to see it.
                if (Settings.mode != "system" && t.dark != look.dark) Settings.mode(if (t.dark) "dark" else "light")
            }.semantics { selected = on }.background(look.veil(0.10f)).then(if (on) Modifier.border(2.dp, look.accentText, RoundedCornerShape(18.dp)) else Modifier).padding(10.dp),
            Arrangement.spacedBy(9.dp),
        ) {
            Row(Modifier.fillMaxWidth().height(64.dp).background(t.bg.color(), RoundedCornerShape(10.dp)).padding(6.dp), Arrangement.spacedBy(5.dp)) {
                Box(Modifier.fillMaxHeight().weight(0.3f).padding(top = 7.dp, start = 5.dp)) { Spacer(Modifier.size(18.dp, 5.dp).background(t.accent.color(), CircleShape)) }
                Column(Modifier.fillMaxHeight().weight(0.7f).background(t.panel.color(), RoundedCornerShape(6.dp)).padding(7.dp), Arrangement.SpaceBetween) {
                    Spacer(Modifier.size(48.dp, 5.dp).background(t.text.color(), CircleShape))
                    Spacer(Modifier.fillMaxWidth().height(9.dp).background(t.raised.color(), CircleShape))
                }
            }
            Name(t.name, semi(14f))
        }
    }
