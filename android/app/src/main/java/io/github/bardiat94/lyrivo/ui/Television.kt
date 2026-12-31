package io.github.bardiat94.lyrivo.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.compose.ui.graphics.graphicsLayer
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Card
import io.github.bardiat94.lyrivo.Deck
import io.github.bardiat94.lyrivo.From
import io.github.bardiat94.lyrivo.Mix
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Settings
import io.github.bardiat94.lyrivo.Track
import kotlinx.coroutines.delay

/** Room at the edges, which some televisions cut off. */
private val EDGE = 48.dp
private val TOP = 27.dp
private val RAIL = 92.dp
private val OK = setOf(KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER)

/** A television, seen from across the room and moved with a remote. What is chosen grows and gets a frame. */
@Composable
fun Television(ui: Ui) = CompositionLocalProvider(LocalUi provides ui, LocalTelevision provides true) {
    val holder = rememberSaveableStateHolder()
    val deck = Now.deck
    LaunchedEffect(deck.on) { if (deck.on) ui.sounded = true }
    LaunchedEffect(Unit) { ui.arrived() }
    BackHandler(ui.playerOpen || ui.sheet != null || ui.canGoBack) { if (ui.sheet != null) ui.sheet = null else if (ui.playerOpen) ui.playerOpen = false else ui.back() }
    val keys = remember { intArrayOf(0) }
    Box(Modifier.fillMaxSize().onPreviewKeyEvent { keys[0]++; false }) {
        Backdrop(Modifier.fillMaxSize())
        val song = deck.song
        if (ui.playerOpen && song != null) {
            TvWords(deck, song)
        } else {
            val inside = remember { FocusRequester() }
            Box(Modifier.fillMaxSize().padding(start = RAIL).focusRequester(inside).focusGroup()) {
                holder.SaveableStateProvider(ui.page.toString()) { TvPage(ui.page) }
            }
            LaunchedEffect(ui.page) {
                // Once there is something to choose, unless somebody was quicker.
                val before = keys[0]
                repeat(80) {
                    delay(60)
                    if (keys[0] > before + 1) return@LaunchedEffect
                    if (runCatching { inside.requestFocus() }.getOrDefault(false)) return@LaunchedEffect
                }
            }
            // A sheet that closes gives the remote back to what it was opened from.
            var covered by remember { mutableStateOf(false) }
            LaunchedEffect(ui.sheet == null) {
                if (ui.sheet == null && covered) {
                    delay(60)
                    runCatching { inside.requestFocus() }
                }
                covered = ui.sheet != null
            }
            Rail(inside)
        }
        ui.sheet?.let { TvSheet(it) }
        TvNews(Modifier.align(Alignment.BottomCenter).padding(bottom = 34.dp))
    }
}

@Composable
private fun TvPage(page: Page) = when (page) {
    // Its concerts would open in a browser, which a television seldom has.
    Page.Home, Page.Recent, Page.Charts, Page.New, Page.Concerts, is Page.Mood -> TvHome()
    Page.Search -> TvSearch()
    Page.Lists -> TvLists()
    is Page.List -> TvList(page.id)
    is Page.Album -> TvAlbum(page.id)
    is Page.Artist -> TvArtist(page.id)
    Page.Settings, Page.Themes, Page.Television -> {
        // The phone's pages, larger.
        val d = LocalDensity.current
        CompositionLocalProvider(LocalDensity provides Density(d.density * 1.1f, d.fontScale * 1.12f)) { PageOf(page, PaddingValues(start = 14.dp, end = EDGE, top = TOP, bottom = 60.dp)) }
    }
}

/** The parts of the app at the left, with their names while the remote is there. */
@Composable
private fun Rail(inside: FocusRequester) {
    val ui = LocalUi.current
    val look = look
    val song = Now.deck.song
    var there by remember { mutableStateOf(false) }
    val wide by animateDpAsState(if (there) 236.dp else RAIL, label = "rail")
    val here = remember { FocusRequester() }
    val back = if (there) Brush.horizontalGradient(0.72f to look.crust, 1f to Color.Transparent) else Brush.horizontalGradient(listOf(Color.Transparent, Color.Transparent))
    Column(
        Modifier.width(wide).fillMaxHeight().background(back).onFocusChanged { there = it.hasFocus }
            // From the page one comes to the part one is in.
            .focusProperties { onEnter = { here.requestFocus() } }.focusGroup().padding(start = 22.dp, top = TOP, bottom = TOP),
        Arrangement.spacedBy(8.dp),
    ) {
        @Composable
        fun item(icon: Icon?, name: String, on: Boolean, picture: String? = null, press: () -> Unit) = Row(
            Modifier.then(if (on) Modifier.focusRequester(here) else Modifier).then(if (there) Modifier.width(188.dp) else Modifier).height(52.dp).press(CircleShape, name, deep = false, click = press)
                .background(if (on) look.accent.copy(alpha = 0.34f) else Color.Transparent).semantics { selected = on }.padding(horizontal = if (icon == null) 4.dp else 14.dp),
            Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
        ) {
            if (icon == null) Cover(picture, 44.dp, 22.dp) else Drawn(icon, if (on) look.text else look.sub)
            if (there) Words(name, semi(18f), if (on) look.text else look.sub, lines = 1)
        }
        if (song != null) item(null, "Lyrics", false, song.cover) { ui.playerOpen = true }
        item(Icons.Search, "Search", ui.root == Page.Search) { ui.root(Page.Search) }
        item(Icons.Home, "Home", ui.root == Page.Home && ui.page != Page.Settings && ui.page != Page.Themes) { ui.root(Page.Home) }
        item(Icons.Lists, "Playlists", ui.root == Page.Lists) { ui.root(Page.Lists) }
        Spacer(Modifier.weight(1f))
        item(Icons.Settings, "Settings", ui.root == Page.Home && (ui.page == Page.Settings || ui.page == Page.Themes)) { ui.go(Page.Settings) }
    }
}

// ---- parts of pages

@Composable
private fun TvHeading(words: String) = Words(words, semi(21f), modifier = Modifier.padding(start = 16.dp, bottom = 10.dp, top = 18.dp), lines = 1)

@Composable
private fun Shelf(content: LazyListScope.() -> Unit) = LazyRow(
    Modifier.fillMaxWidth().focusRestorer().focusGroup(), horizontalArrangement = Arrangement.spacedBy(18.dp), contentPadding = PaddingValues(start = 16.dp, end = EDGE, top = 8.dp, bottom = 8.dp), content = content,
)

@Composable
private fun Tile(title: String, under: String, cover: String?, round: Boolean = false, click: () -> Unit) = Column(Modifier.width(136.dp).press(RoundedCornerShape(24.dp), title, click = click).padding(bottom = 6.dp)) {
    Cover(cover, 136.dp, if (round) 68.dp else 22.dp)
    Column(Modifier.padding(start = 5.dp, end = 5.dp, top = 6.dp)) {
        Name(title, semi(16f))
        Name(under, body(14.5f), look.sub)
    }
}

@Composable
private fun Cards(title: String, cards: List<Card>) {
    val ui = LocalUi.current
    Column {
        TvHeading(title)
        Shelf { itemsIndexed(cards, key = { k, c -> "$k ${c.id}" }) { _, c -> Tile(c.title, c.subtitle, c.cover, c.kind == "artist") { if (c.kind == "song") ui.playerOpen = true; ui.open(c) } } }
    }
}

private fun LazyListScope.cards(title: String, cards: List<Card>) {
    if (cards.isNotEmpty()) item("shelf $title") { Cards(title, cards) }
}

/** A song in a list; right of it Add and Start mix. */
@Composable
private fun TvSong(t: Track, extra: Boolean = true, play: () -> Unit) {
    val ui = LocalUi.current
    val look = look
    val on = Now.deck.song?.id == t.id
    val list = Now.addList
    val has = list?.songs?.contains(t.id) == true
    Row(Modifier.fillMaxWidth().padding(vertical = 3.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).height(66.dp).press(RoundedCornerShape(20.dp), deep = false) { if (!on) play() else if (!Now.deck.on) Ask.toggle(); ui.playerOpen = true }
                .background(if (on) look.accent.copy(alpha = 0.22f) else Color.Transparent).padding(start = 9.dp, end = 18.dp),
            Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
        ) {
            Cover(t.cover, 48.dp, 12.dp)
            Column(Modifier.weight(1f)) {
                Name(t.title, semi(18f))
                Name(t.by, body(15.5f), look.sub)
            }
            t.durationS?.let { Words(clock(it.toLong()), body(16f), look.sub, lines = 1) }
        }
        if (extra) {
            Round(if (has) Icons.Added else Icons.Add, if (has) "Take out of ${list?.title}" else "Add to ${list?.title ?: "a playlist"}", color = if (has) look.accentText else look.sub, size = 52.dp) { ui.add(t) }
            Round(Icons.Mix, "Start mix", color = look.sub, size = 52.dp) { Ask.mix(t); ui.playerOpen = true }
        }
    }
}

// ---- pages

@Composable
private fun TvHome() {
    val ui = LocalUi.current
    val home = Now.home
    val song = Now.deck.song
    LazyColumn(Modifier.fillMaxSize().focusRestorer().focusGroup(), contentPadding = PaddingValues(top = TOP, bottom = 60.dp)) {
        if (Now.who.state == "nobody" || Now.who.state == "signing_in") item("welcome") {
            Column(Modifier.padding(start = 16.dp, end = EDGE, bottom = 8.dp), Arrangement.spacedBy(12.dp)) {
                Words("Welcome to Lyrivo", bold(36f))
                Words("Sign in with your phone for your playlists, likes and mixes. Without an account you can search and look around.", body(19f), look.sub, Modifier.width(620.dp))
                Now.library.trouble?.let { Words(it, body(18f)) }
                Pill(null, "Sign in with your phone", filled = true) { Ask.signIn() }
            }
        } else Now.library.trouble?.let { why -> item("trouble") { Box(Modifier.padding(start = 16.dp)) { Trouble(why) { Ask.refresh() } } } }
        if (song != null) item("go on") { Hero(song) }
        if (home.loved.isNotEmpty()) item("loved") {
            Column {
                TvHeading("Mixes from songs you love")
                Shelf { itemsIndexed(home.loved) { k, m -> TvThread(m) { Ask.mixLoved(k); ui.playerOpen = true } } }
            }
        }
        if (home.recent.isNotEmpty()) item("recent") {
            Column {
                TvHeading("Played recently")
                Shelf { itemsIndexed(home.recent.take(40), key = { k, t -> "$k ${t.id}" }) { k, t -> Tile(t.title, t.by, t.cover) { Ask.play(From.Recent, k); ui.playerOpen = true } } }
            }
        }
        cards("Albums you heard", home.albums)
        home.shelves.forEach { cards(it.title, it.cards) }
        if (home.shelves.isEmpty()) home.trouble?.let { why -> item("no home") { Box(Modifier.padding(start = 16.dp)) { Trouble(why) { Ask.home() } } } }
        Now.charts.it?.let { c ->
            cards("Charts of ${c.country}", c.lists)
            cards("Top albums", c.albums)
            cards("Top artists", c.artists)
        }
    }
}

/** The song that is on, or the one from last time. */
@Composable
private fun Hero(song: Track) {
    val ui = LocalUi.current
    val deck = Now.deck
    val at = position(1000).longValue
    Row(Modifier.padding(start = 16.dp, end = EDGE, bottom = 4.dp), Arrangement.spacedBy(30.dp), Alignment.CenterVertically) {
        Cover(song.cover, 196.dp, 26.dp)
        Column {
            Words(song.title, bold(if (song.title.length > 40) 26f else 36f), lines = 2)
            Words(song.by, body(20f), look.sub, lines = 1)
            if (!deck.on && at >= 3000) Words("You stopped at ${clock(at / 1000)}", body(20f), look.sub, lines = 1)
            Row(Modifier.padding(top = 18.dp), Arrangement.spacedBy(22.dp)) {
                Pill(if (deck.on) Icons.Words else Icons.Play, if (deck.on) "Lyrics" else if (at >= 3000) "Go on" else "Play", filled = true) { if (!deck.on) Ask.toggle(); ui.playerOpen = true }
                Pill(Icons.Mix, "Start mix") { Ask.mix(song); ui.playerOpen = true }
            }
        }
    }
}

@Composable
private fun TvThread(m: Mix, start: () -> Unit) {
    val look = look
    val next = m.songs.filter { it.id != m.song.id }
    val names = next.mapNotNull { it.artists.firstOrNull()?.name }.distinct().filter { n -> m.song.artists.none { it.name == n } }
    Column(Modifier.width(316.dp).press(RoundedCornerShape(26.dp), "Start mix from ${m.song.title}", click = start).background(look.veil(0.08f)).padding(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Cover(m.song.cover, 84.dp, 16.dp)
            Box(contentAlignment = Alignment.CenterEnd) {
                Spacer(Modifier.size(26.dp, 2.dp).background(look.veil(0.4f)))
                Spacer(Modifier.offset(x = 4.dp).size(8.dp).background(mix(look.base, look.text, 0.6f), CircleShape))
            }
            Spacer(Modifier.width(4.dp))
            next.mapNotNull { it.cover }.distinct().take(3).forEach { Cover(it, 50.dp, 12.dp, Modifier.padding(start = 8.dp)) }
        }
        Name(m.song.title, semi(18f), modifier = Modifier.padding(top = 9.dp))
        Name(if (names.isEmpty()) m.song.by else "Leads to " + names.take(2).joinToString(", "), body(15.5f), look.sub)
    }
}

@Composable
private fun TvLists() {
    val ui = LocalUi.current
    val library = Now.library
    val lists = library.lists
    Column(Modifier.fillMaxSize().padding(top = TOP)) {
        Words("Playlists", bold(36f), modifier = Modifier.padding(start = 16.dp, bottom = 12.dp))
        library.trouble?.let { why -> Box(Modifier.padding(start = 16.dp)) { Trouble(why) { Ask.refresh() } } }
        if (Now.who.state == "nobody") Column(Modifier.padding(start = 16.dp), Arrangement.spacedBy(14.dp)) {
            Words("Your playlists are here once you are signed in.", body(19f), look.sub)
            Pill(null, "Sign in with your phone", filled = true) { Ask.signIn() }
        } else if (lists.isEmpty() && library.trouble == null) {
            Words(if (library.reading) "Reading your playlists" else "You have no playlists yet.", body(19f), look.sub, Modifier.padding(start = 16.dp).focusable())
        }
        LazyVerticalGrid(
            GridCells.Fixed(3), Modifier.fillMaxSize().focusRestorer().focusGroup(), contentPadding = PaddingValues(start = 16.dp, end = EDGE, top = 8.dp, bottom = 60.dp),
            horizontalArrangement = Arrangement.spacedBy(18.dp), verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            items(lists, key = { it.id }) { l ->
                Row(Modifier.fillMaxWidth().press(RoundedCornerShape(22.dp), long = { ui.sheet = Sheet.List(l.id) }) { ui.go(Page.List(l.id)) }.background(look.veil(0.08f)).padding(10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                    Cover(l.cover, 72.dp, 16.dp)
                    Column(Modifier.weight(1f)) {
                        Name(l.title, semi(18f))
                        Name(about(l.subtitle, null), body(15.5f), look.sub)
                    }
                    Mark(l)
                }
            }
        }
    }
}

/** One line of a sheet. `stay`: the sheet stays open after it. `off`: it can do nothing now. */
private class Pick(val name: String, val on: Boolean, val stay: Boolean = false, val off: Boolean = false, val press: () -> Unit)

/** At the left what it is and what can be done with it, at the right its songs. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Beside(name: String, cover: String?, round: Boolean, under: String, buttons: @Composable () -> Unit, songs: LazyListScope.() -> Unit) = Row(Modifier.fillMaxSize().padding(start = 16.dp, top = TOP), Arrangement.spacedBy(34.dp)) {
    Column(Modifier.width(236.dp)) {
        Cover(cover, 176.dp, if (round) 88.dp else 26.dp)
        Words(name, bold(if (name.length > 24) 22f else 30f), modifier = Modifier.padding(top = 12.dp), lines = 3)
        Words(under, body(17f), look.sub, Modifier.padding(top = 2.dp, bottom = 14.dp), 2)
        FlowRow(Modifier.focusGroup(), Arrangement.spacedBy(12.dp), Arrangement.spacedBy(10.dp)) { buttons() }
    }
    LazyColumn(Modifier.weight(1f).fillMaxHeight().focusRestorer().focusGroup(), contentPadding = PaddingValues(start = 10.dp, end = EDGE, top = 4.dp, bottom = 60.dp), content = songs)
}

@Composable
private fun TvList(id: String) {
    val ui = LocalUi.current
    val list = Now.library.lists.find { it.id == id }
    val songs = Now.songs[id]
    val here = songs?.tracks.orEmpty()
    val total = songs?.total ?: here.size
    val count = if (here.isEmpty()) if (songs?.reading != false) "Reading the songs" else "No songs" else if (here.size < total) "${thousands(here.size)} of ${thousands(total)} songs so far" else "${thousands(here.size)} songs"
    fun play(at: Int?) {
        Ask.play(From.list(id), at)
        ui.playerOpen = true
    }
    Beside(songs?.title?.ifEmpty { null } ?: list?.title.orEmpty(), list?.cover ?: songs?.cover, false, count, {
        if (here.isNotEmpty()) {
            Pill(Icons.Play, "Play", filled = true) { play(0) }
            Pill(Icons.Shuffle, "Shuffle") { play(null) }
            Pill(Icons.Mix, "Start mix") { Ask.mixList(id); ui.playerOpen = true }
        }
        if (list != null) Round(Icons.More, "More", back = look.veil(0.13f), size = 52.dp) { ui.sheet = Sheet.List(id) }
    }) {
        songs?.trouble?.let { why -> item("trouble") { Trouble(why) { Ask.open(id) } } }
        itemsIndexed(here, key = { k, t -> "$k ${t.id}" }) { k, t -> TvSong(t) { play(k) } }
    }
}

@Composable
private fun TvAlbum(id: String) {
    val ui = LocalUi.current
    val paper = Now.albums[id]
    val a = paper?.it
    fun play(at: Int?) {
        Ask.play(From.album(id), at)
        ui.playerOpen = true
    }
    Beside(a?.title.orEmpty(), a?.cover, false, if (a == null) "Reading the album" else a.artists.joinToString(", ") { it.name } + "\n" + a.about, {
        if (a != null) {
            Pill(Icons.Play, "Play", filled = true) { play(0) }
            Pill(Icons.Shuffle, "Shuffle") { play(null) }
            a.artists.firstOrNull()?.let { by -> Pill(Icons.Artist, by.name) { ui.artist(by) } }
        }
    }) {
        paper?.trouble?.let { why -> item("trouble") { Trouble(why) { Ask.album(id) } } }
        itemsIndexed(a?.songs.orEmpty(), key = { k, t -> "$k ${t.id}" }) { k, t -> TvSong(t) { play(k) } }
    }
}

@Composable
private fun TvArtist(id: String) {
    val ui = LocalUi.current
    val paper = Now.artists[id]
    val a = paper?.it
    val all = a?.allSongs?.let { Card("playlist", it, a.name) }
    fun play(shuffled: Boolean) {
        if (all != null) Ask.play(all, shuffled) else Ask.play(From.artist(id), if (shuffled) null else 0)
        ui.playerOpen = true
    }
    Beside(a?.name.orEmpty(), a?.picture, true, a?.knownBy ?: "Reading about the artist", {
        if (a != null) {
            a.mix?.let { m -> Pill(Icons.Mix, "Artist mix", filled = true) { Ask.mixNamed(m, a.name); ui.playerOpen = true } }
            if (a.songs.isNotEmpty()) {
                Pill(Icons.Play, "Play") { play(false) }
                Pill(Icons.Shuffle, "Shuffle") { play(true) }
            }
            if (a.channel != null && Now.who.state == "someone") Pill(if (a.followed) Icons.Tick else Icons.Artist, if (a.followed) "Following" else "Follow") { Ask.follow(id, !a.followed) }
        }
    }) {
        paper?.trouble?.let { why -> item("trouble") { Trouble(why) { Ask.artist(id) } } }
        itemsIndexed(a?.songs.orEmpty(), key = { k, t -> "$k ${t.id}" }) { k, t -> TvSong(t) { Ask.play(From.artist(id), k); ui.playerOpen = true } }
        for ((theirs, ours) in SHELVES) a?.shelves?.find { it.title == theirs }?.let { cards(ours, it.cards) }
    }
}

// ---- search

private const val LATIN = "abcdefghijklmnopqrstuvwxyz1234567890"
private const val PERSIAN = "ابپتثجچحخدذرزژسشصضطظعغفقکگلمنوهیآئء\u200c"

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TvSearch() {
    val ui = LocalUi.current
    val look = look
    val now = Now.look
    val text = ui.searched
    val words = text.trim()
    var persian by rememberSaveable { mutableStateOf(false) }
    var deaf by remember { mutableStateOf(false) }
    val listen = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        r.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.let { ui.searched = it }
    }
    LaunchedEffect(text) {
        if (now.words != text) Ask.look(text)
        if (words.length < 2 || now.asked == words) return@LaunchedEffect
        delay(900)
        Ask.search(words)
    }
    Row(Modifier.fillMaxSize().padding(start = 16.dp, top = TOP), Arrangement.spacedBy(30.dp)) {
        Column(Modifier.width(306.dp)) {
            Row(Modifier.fillMaxWidth().height(54.dp).background(look.veil(0.10f), CircleShape).padding(horizontal = 18.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Drawn(Icons.Search, look.sub, 22.dp)
                Name(text.ifEmpty { "Type or speak" }, body(19f), if (text.isEmpty()) look.sub else look.text, Modifier.weight(1f))
            }
            FlowRow(Modifier.padding(top = 12.dp).focusGroup(), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp), maxItemsInEachRow = 6) {
                @Composable
                fun key(face: String, wide: Int = 1, icon: Icon? = null, name: String = face, press: () -> Unit) = Box(Modifier.size((46 * wide + 6 * (wide - 1)).dp, 42.dp).press(RoundedCornerShape(13.dp), name, click = press).background(look.veil(0.09f)), Alignment.Center) {
                    if (icon != null) Drawn(icon, look.text, 22.dp) else Words(face, semi(18f), lines = 1)
                }
                (if (persian) PERSIAN else LATIN).forEach { c -> key(if (c == '\u200c') "نیم‌فاصله".take(3) else c.toString(), name = if (c == '\u200c') "Half space" else c.toString()) { ui.searched += c } }
            }
            Row(Modifier.padding(top = 8.dp).focusGroup(), Arrangement.spacedBy(8.dp)) {
                if (!deaf) Round(Icons.Mic, "Speak", back = look.veil(0.13f)) {
                    try {
                        listen.launch(Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM))
                    } catch (_: ActivityNotFoundException) {
                        deaf = true
                        ui.said = "This television cannot listen to an app"
                    }
                }
                Pill(null, "Space") { ui.searched += " " }
                Pill(null, if (persian) "abc" else "فا") { persian = !persian }
                Round(Icons.Back, "Delete", back = look.veil(0.13f)) { ui.searched = ui.searched.dropLast(1) }
            }
        }
        val found = now.found.it
        LazyColumn(Modifier.weight(1f).fillMaxHeight().focusRestorer().focusGroup(), contentPadding = PaddingValues(start = 10.dp, end = EDGE, top = 4.dp, bottom = 60.dp)) {
            if (words.isEmpty()) {
                item {
                    Words("Say what you feel like", semi(21f), modifier = Modifier.padding(bottom = 12.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        FEELINGS.forEach { w -> Chip(w) { ui.search(w) } }
                        MOODS.forEach { w -> Chip(w) { ui.search("$w music") } }
                    }
                }
                return@LazyColumn
            }
            if (now.own.isNotEmpty()) {
                item("own") { Words("In your playlists", semi(21f), modifier = Modifier.padding(bottom = 6.dp)) }
                itemsIndexed(now.own.take(4), key = { k, t -> "own $k ${t.id}" }) { k, t -> TvSong(t, false) { Ask.play(From.Own, k) } }
            }
            if (found == null) {
                item("wait") { Words(now.found.trouble ?: if (words.length > 1) "Searching YouTube Music" else "", body(18f), look.sub, Modifier.padding(vertical = 12.dp)) }
                return@LazyColumn
            }
            if (found.songs.isNotEmpty()) {
                item("songs") { Words("On YouTube Music", semi(21f), modifier = Modifier.padding(top = 12.dp, bottom = 6.dp)) }
                itemsIndexed(found.songs.take(8), key = { k, t -> "found $k ${t.id}" }) { k, t -> TvSong(t, false) { Ask.play(From.Found, k) } }
            }
            cards("Playlists", found.playlists)
            cards("Artists", found.artists)
            cards("Albums", found.albums)
        }
    }
}

// ---- the lyrics

/** Nothing but the song. OK brings the controls, which go by themselves; left and right go line by line. */
@Composable
private fun TvWords(deck: Deck, song: Track) {
    val ui = LocalUi.current
    val lyrics = Now.lyrics?.takeIf { it.lines.isNotEmpty() }
    var controls by remember { mutableStateOf(false) }
    var languages by remember { mutableStateOf(false) }
    // The controls come back to the button that opened them.
    var chose by remember { mutableStateOf(false) }
    var pressed by remember { mutableIntStateOf(0) }
    val whole = remember { FocusRequester() }
    LaunchedEffect(controls, languages) { if (!controls && !languages) runCatching { whole.requestFocus() } }
    LaunchedEffect(controls, pressed) {
        if (!controls) return@LaunchedEffect
        delay(6000)
        controls = false
    }
    BackHandler(controls) { controls = false }
    BackHandler(languages) { languages = false; chose = true; controls = true }
    // The next song may have no words to translate.
    LaunchedEffect(lyrics == null) { if (lyrics == null) languages = false }
    val ms = position(250)
    // Somebody reads along: no screen saver over it.
    val view = LocalView.current
    DisposableEffect(deck.on) {
        view.keepScreenOn = deck.on
        onDispose { view.keepScreenOn = false }
    }
    val keys = Modifier.onPreviewKeyEvent { e ->
        pressed++
        if (controls || languages || e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        fun step(by: Int) {
            val at = Now.clock()
            val timed = lyrics?.takeIf { it.timed }?.lines
            if (timed == null) return Ask.seek(at + by * 10_000)
            val n = timed.indexOfLast { it.startMs <= at + 50 }
            // Back goes to the start of this line first, once it is well under way.
            val to = if (by < 0 && n >= 0 && at - timed[n].startMs > 2500) n else n + by
            Ask.seek(if (to < 0) 0 else timed[to.coerceAtMost(timed.lastIndex)].startMs.toLong())
        }
        when (e.key) {
            Key.DirectionLeft -> step(-1)
            Key.DirectionRight -> step(1)
            Key.DirectionCenter, Key.Enter, Key.NumPadEnter, Key.DirectionUp, Key.DirectionDown -> { chose = false; controls = true }
            else -> return@onPreviewKeyEvent false
        }
        true
    }
    Box(Modifier.fillMaxSize().then(keys).focusRequester(whole).focusable()) {
        Row(Modifier.fillMaxSize().padding(start = EDGE, end = EDGE, top = 30.dp, bottom = 64.dp), Arrangement.spacedBy(48.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
            Column(Modifier.width(300.dp), horizontalAlignment = if (lyrics == null && deck.lyricsRead) Alignment.CenterHorizontally else Alignment.Start) {
                Cover(song.cover, 300.dp, 32.dp)
                Words(song.title, bold(if (song.title.length > 30) 21f else 27f), modifier = Modifier.padding(top = 14.dp), lines = 2)
                Words(song.by, body(19f), look.sub, lines = 1)
                if (lyrics == null && deck.lyricsRead) Words(NO_LYRICS, body(19f), modifier = Modifier.padding(top = 18.dp))
            }
            if (lyrics != null) LyricsView(lyrics, Modifier.weight(1f).fillMaxHeight(), 38f, 0.34f, false)
            else if (!deck.lyricsRead) Words("Looking for the words", body(22f), look.sub, Modifier.weight(1f))
        }
        AnimatedVisibility(controls, Modifier.align(Alignment.BottomCenter), fadeIn(), fadeOut()) { TvControls(deck, song, chose, if (lyrics == null) null else ({ controls = false; languages = true })) }
        Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(horizontal = EDGE, vertical = 18.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
            Words(clock(ms.longValue / 1000), body(17f), look.sub, lines = 1)
            VerseLine(ms, 14.dp, 26.dp, Modifier.weight(1f), seek = false)
            Words(if (deck.lengthMs > 0) clock(deck.lengthMs / 1000) else "", body(17f), look.sub, lines = 1)
        }
        AnimatedVisibility(languages, Modifier.align(Alignment.CenterStart), slideInHorizontally { -it }, slideOutHorizontally { -it }) { TvLanguages(deck) { languages } }
    }
}

/** Over the picture, never over the words: they change while one chooses. While it is `open`, the remote stays in it. */
@Composable
private fun TvLanguages(deck: Deck, open: () -> Boolean) {
    val look = look
    val now = Now.translation
    val all = remember { languages() }
    val here = remember { FocusRequester() }
    val start = remember { all.indexOfFirst { it.code == now?.lang } }
    val list = rememberLazyListState(if (start < 3) 0 else start)
    LaunchedEffect(Unit) {
        delay(60)
        runCatching { here.requestFocus() }
    }
    @Composable
    fun row(name: String, on: Boolean, first: Boolean, click: () -> Unit) = Row(
        (if (first) Modifier.focusRequester(here) else Modifier).fillMaxWidth().heightIn(min = 54.dp).press(CircleShape, deep = false, role = Role.RadioButton, click = click).semantics { selected = on }.padding(horizontal = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Name(name, body(19f), modifier = Modifier.weight(1f))
        if (on) Drawn(Icons.Tick, look.accentText)
    }
    LazyColumn(
        Modifier.width(372.dp).fillMaxHeight().background(look.base).focusProperties { onExit = { if (open()) cancelFocusChange() } }.focusGroup(), list,
        PaddingValues(start = 34.dp, end = 18.dp, top = TOP, bottom = TOP), verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        item {
            Row(
                (if (start < 0) Modifier.focusRequester(here) else Modifier).fillMaxWidth().heightIn(min = 70.dp).press(RoundedCornerShape(24.dp), deep = false, role = Role.RadioButton) { Ask.translate(null) }.background(look.chosen).padding(horizontal = 18.dp),
                Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
            ) {
                Drawn(Icons.Words, look.accentText)
                Column(Modifier.weight(1f)) {
                    Words("Original words", semi(19f), lines = 1)
                    Words(sungIn(now), body(16f), lines = 1)
                }
                if (now == null) Drawn(Icons.Tick, look.accentText)
            }
        }
        if (now != null) item {
            Words("Large text", semi(20f), modifier = Modifier.padding(start = 18.dp, top = 14.dp, bottom = 6.dp))
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                listOf("Translation", "Original").forEachIndexed { k, n ->
                    val on = (k == 1) == Settings.originalLarge
                    Box(Modifier.weight(1f).heightIn(min = 50.dp).press(CircleShape, role = Role.RadioButton) { Settings.originalLarge(k == 1) }.semantics { selected = on }.background(if (on) look.chosen else look.veil(0.09f)), Alignment.Center) {
                        Words(n, semi(17f), if (on) look.text else look.sub, lines = 1)
                    }
                }
            }
        }
        item {
            Column(Modifier.padding(start = 18.dp, top = 14.dp, bottom = 8.dp)) {
                Words("Translate this song to", semi(20f))
                val state = if (deck.translating != null) "Translating" else if (deck.untranslated != null) "Google did not answer. Choose it again." else "Its words go to Google Translate."
                Words(state, body(16f), if (deck.untranslated != null) look.text else look.sub)
            }
        }
        itemsIndexed(all, key = { _, l -> l.code }) { k, l -> row(l.name, l.code == now?.lang, k == start) { translate(l) } }
    }
}

/** `chose`: the languages were open just now. `words`: opens them; null without lyrics. */
@Composable
private fun TvControls(deck: Deck, song: Track, chose: Boolean, words: (() -> Unit)?) {
    val ui = LocalUi.current
    val look = look
    val play = remember { FocusRequester() }
    val language = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { (if (chose && words != null) language else play).requestFocus() } }
    val quiet = look.veil(0.12f)
    Row(
        Modifier.fillMaxWidth().background(Brush.verticalGradient(0f to Color.Transparent, 0.45f to look.crust)).padding(start = EDGE, end = EDGE, top = 96.dp, bottom = 66.dp).focusGroup(),
        Arrangement.spacedBy(14.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        Round(Icons.Shuffle, if (deck.shuffled) "Shuffle is on" else "Shuffle", color = if (deck.shuffled) look.accentText else look.text, back = if (deck.shuffled) look.chosen else quiet, size = 54.dp) { Ask.shuffle(!deck.shuffled) }
        Round(Icons.Previous, "Previous", back = quiet, size = 54.dp) { Ask.previous() }
        Box(Modifier.focusRequester(play)) { PlayButton(deck, 66.dp) { Ask.toggle() } }
        Round(Icons.Next, "Next", back = quiet, size = 54.dp) { Ask.next() }
        val on = deck.repeat != "off"
        Round(Icons.Repeat, when (deck.repeat) { "off" -> "Repeat"; "all" -> "Repeating all"; else -> "Repeating this song" }, color = if (on) look.accentText else look.text, back = if (on) look.chosen else quiet, size = 54.dp) {
            Ask.repeat(when (deck.repeat) { "off" -> "all"; "all" -> "one"; else -> "off" })
        }
        Spacer(Modifier.width(8.dp))
        Pill(Icons.Mix, "Start mix", filled = true) { Ask.mix(song) }
        val list = Now.addList
        val has = list?.songs?.contains(song.id) == true
        Pill(if (has) Icons.Added else Icons.Add, if (list == null) "Add" else if (has) "In ${list.title}" else "Add to ${list.title}", Modifier.weight(1f, false), on = has) { ui.add(song) }
        if (words != null) {
            val on = Now.translation != null
            Round(Icons.Language, "Translate the words", Modifier.focusRequester(language), if (on) look.accentText else look.text, if (on) look.chosen else quiet, 54.dp, click = words)
        }
        val liked = Now.ratings[song.id] == "like"
        Round(if (liked) Icons.Liked else Icons.Like, if (liked) "Liked. Take it back" else "Like", color = if (liked) look.accentText else look.text, back = quiet, size = 54.dp) { Ask.rate(song, if (liked) "none" else "like") }
    }
}

// ---- choices over a page

@Composable
private fun TvSheet(sheet: Sheet) {
    val ui = LocalUi.current
    val look = look
    val first = remember { FocusRequester() }
    LaunchedEffect(sheet) {
        delay(80)
        runCatching { first.requestFocus() }
    }
    val lists = Now.library.lists.filter { it.adds }
    val (title, choices) = when (sheet) {
        is Sheet.Pick -> "Add to" to lists.map { l -> Pick(l.title, Now.holding?.takeIf { it.song == sheet.song.id }?.lists?.contains(l.id) == true) { if (Now.addList == null && !Now.library.noDefault) Ask.addHere(l.id); Ask.add(sheet.song, l.id) } }
        is Sheet.List -> {
            val l = Now.library.lists.find { it.id == sheet.id } ?: return LaunchedEffect(sheet) { ui.sheet = null }
            l.title to buildList {
                add(Pick("Play", false) { Ask.play(Card("playlist", l.id, l.title)); ui.playerOpen = true })
                if (l.id == Now.addList?.id) add(Pick("No longer the default", false) { Ask.addNowhere() })
                else {
                    if (l.adds) add(Pick("Make it the default", false) { Ask.addHere(l.id) })
                    add(Pick(if (l.pinned) "Unpin" else "Pin to the top", false) { Ask.pin(l.id, !l.pinned) })
                }
                Now.place(l)?.takeIf { it.second > 1 }?.let { (at, count) ->
                    // They stand side by side here: up and down would be wrong.
                    add(Pick("Move forward", false, true, at == 0) { Ask.place(l.id, at - 1) })
                    add(Pick("Move back", false, true, at == count - 1) { Ask.place(l.id, at + 1) })
                }
                if (!l.stays) add(Pick(if (l.own) "Delete" else "Remove from library", false) { ui.sheet = Sheet.DeleteList(l) })
            }
        }
        is Sheet.DeleteList -> deleting(sheet.list).let { (question, _, yes) -> question to listOf(Pick("Keep it", false) {}, Pick(yes, false) { ui.delete(sheet.list) }) }
        Sheet.AddList -> "Add puts songs into" to listOf(Pick("Ask each time", Now.library.noDefault) { Ask.addNowhere() }) + lists.map { l -> Pick(l.title, l.id == Now.addList?.id) { Ask.addHere(l.id) } }
        Sheet.Sleep -> "Stop the music" to listOf(
            Pick("In 15 minutes", false) { Ask.sleepIn(15) }, Pick("In 30 minutes", false) { Ask.sleepIn(30) }, Pick("In an hour", false) { Ask.sleepIn(60) },
            Pick("After this song", Now.deck.stopsAfterSong) { Ask.sleepAfterSong() }, Pick("Never", stopsIn(Now.deck) == null) { Ask.sleepNever() },
        )
        Sheet.Keep -> {
            val room = Now.room
            "Keep at most" to room?.choices.orEmpty().map { c -> Pick(c.name, c.mb == room?.mostMb) { Ask.keepSongs(c.mb) } }
        }
        Sheet.Forget -> "Delete all songs kept here?" to listOf(Pick("Leave them here", false) {}, Pick("Delete them", false) { Ask.forgetSongs() })
        // The others belong to a finger.
        else -> return LaunchedEffect(sheet) { ui.sheet = null }
    }
    // Not on "Nothing", which would delete all songs with one press too many.
    val start = if (sheet == Sheet.Keep) choices.indexOfFirst { it.on }.coerceAtLeast(0) else 0
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.55f)), Alignment.CenterEnd) {
        // OK may still be held from what opened this: only a new press counts.
        val fresh = Modifier.onPreviewKeyEvent { it.nativeKeyEvent.repeatCount > 0 && it.nativeKeyEvent.keyCode in OK }
        Column(fresh.width(400.dp).fillMaxHeight().background(look.base).padding(start = 26.dp, end = EDGE, top = TOP)) {
            Words(title, bold(28f), modifier = Modifier.padding(bottom = 12.dp))
            if (sheet is Sheet.DeleteList) Words("${sheet.list.title}, ${songsOf(sheet.list)}. ${deleting(sheet.list).second}", body(18f), look.sub, Modifier.padding(bottom = 10.dp))
            if (choices.isEmpty()) Words("You have no playlist to put songs into yet.", body(18f), look.sub, Modifier.focusRequester(first).focusable())
            LazyColumn(Modifier.focusProperties { onExit = { cancelFocusChange() } }.focusGroup(), contentPadding = PaddingValues(vertical = 8.dp)) {
                itemsIndexed(choices) { k, c ->
                    Row(
                        (if (k == start) Modifier.focusRequester(first) else Modifier).fillMaxWidth().heightIn(min = 56.dp).press(RoundedCornerShape(18.dp), deep = false, role = Role.RadioButton) {
                            if (!c.off) c.press()
                            // Another one may have taken its place.
                            if (!c.stay && ui.sheet == sheet) ui.sheet = null
                        }.semantics { selected = c.on }.graphicsLayer { alpha = if (c.off) 0.4f else 1f }.padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Name(c.name, body(19f), modifier = Modifier.weight(1f))
                        if (c.on) Drawn(Icons.Tick, look.accentText)
                    }
                }
            }
        }
    }
}

@Composable
private fun TvNews(modifier: Modifier) {
    val ui = LocalUi.current
    val said = Now.said
    var shown by remember { mutableStateOf<String?>(null) }
    var last by remember { mutableStateOf("") }
    val old = remember { said?.number ?: 0 }
    LaunchedEffect(said?.number, ui.said) {
        val words = ui.said ?: said?.takeIf { it.number > old }?.text ?: return@LaunchedEffect
        last = words
        shown = words
        delay(3500)
        shown = null
        ui.said = null
    }
    AnimatedVisibility(shown != null, modifier, fadeIn(), fadeOut()) {
        Box(Modifier.background(look.text, CircleShape).padding(horizontal = 26.dp, vertical = 13.dp)) { Words(last, semi(18f).copy(textAlign = TextAlign.Center), look.base, lines = 2) }
    }
}
