package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Card
import io.github.bardiat94.lyrivo.Link
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Playlist
import io.github.bardiat94.lyrivo.Ticket
import io.github.bardiat94.lyrivo.Track

sealed interface Page {
    data object Home : Page
    data object Search : Page
    data object Lists : Page
    data object New : Page
    data object Concerts : Page
    data object Settings : Page
    data object Themes : Page

    /** Signs in on a television. */
    data object Television : Page

    /** Everything heard lately. */
    data object Recent : Page
    data object Charts : Page
    data class List(val id: String) : Page
    data class Artist(val id: String) : Page
    data class Album(val id: String) : Page

    /** The playlists for a mood. */
    data class Mood(val id: String, val name: String) : Page
}

/** What comes up from below. */
sealed interface Sheet {
    /** `list`: the playlist it was opened in, which it can be taken out of. */
    data class Song(val song: Track, val list: String? = null) : Sheet
    data class Pick(val song: Track) : Sheet
    data class Details(val song: Track) : Sheet

    /** To send it to somebody. */
    data class Share(val song: Track) : Sheet

    /** A picture of its lines; without `line`, of the one that is sung. */
    data class Picture(val song: Track, val line: Int? = null) : Sheet
    data object Sleep : Sheet

    /** How many songs stay on the device. */
    data object Keep : Sheet

    /** Whether they are really to go. */
    data object Forget : Sheet

    /** The language of the lyrics. */
    data object Language : Sheet

    /** Which playlist gets songs with one tap. */
    data object AddList : Sheet
    data object Countries : Sheet

    /** What can be done with a playlist. */
    data class List(val id: String) : Sheet

    /** How far its download is, and what can be done about it. */
    data class Download(val id: String) : Sheet

    /** Whether it is really to go. */
    data class DeleteList(val list: Playlist) : Sheet
    data object NewList : Sheet

    /** Several have tickets for a concert. */
    data class Tickets(val of: Ticket) : Sheet

    /** Where somebody is, for the concerts near them. */
    data object Near : Sheet
}

enum class Tab { Words, Next, Talk }

/** Where somebody is in the app. It lives as long as the window. */
class Ui {
    private val roots = listOf(Page.Home, Page.Search, Page.New, Page.Lists)
    private val ways = roots.associateWith { mutableStateListOf<Page>(it) }

    /** The part of the app, by its button at the bottom. */
    var root: Page by mutableStateOf(Page.Home)
        private set
    val page get() = ways.getValue(root).last()
    var sheet by mutableStateOf<Sheet?>(null)

    /** A cover that is looked at. */
    var large by mutableStateOf<Large?>(null)

    /** The large player: 0 away, 1 there. */
    val player = Animatable(0f)
    var playerOpen by mutableStateOf(false)

    /** What the large player shows. */
    var tab by mutableStateOf(Tab.Words)

    /** Something played since the start: Home no longer offers to go on. */
    var sounded by mutableStateOf(false)

    /** Our own words for the line at the bottom, beside the engine's. */
    var said by mutableStateOf<String?>(null)
    var searched by mutableStateOf("")

    /** The number of the last song that was recognized, or of the last words that were said, which came into the search. */
    var heard = 0L

    /** Opens the system's own window for saying what one looks for. `null`: it has none. */
    var speakWindow by mutableStateOf<(() -> Unit)?>(null)

    /** Opens the search and listens which song is playing around here. */
    fun hear() {
        sheet = null
        playerOpen = false
        searched = ""
        root = Page.Search
        ways.getValue(Page.Search).run { if (size > 1) removeRange(1, size) }
        Ask.hear()
    }

    fun root(p: Page) {
        // A second tap leads back to the start of a part.
        if (root == p) ways.getValue(p).run { if (size > 1) removeRange(1, size) } else root = p
        arrived()
    }

    fun go(p: Page) {
        sheet = null
        playerOpen = false
        if (page == p) return
        ways.getValue(root).add(p)
        arrived()
    }

    val canGoBack get() = ways.getValue(root).size > 1 || root != Page.Home

    fun back() {
        val way = ways.getValue(root)
        if (way.size > 1) way.removeAt(way.lastIndex) else root = Page.Home
        arrived()
    }

    /** Deletes a playlist, or takes it out of the library. Nobody stays on its page, nor comes back to it. */
    fun delete(l: Playlist) {
        sheet = null
        ways.values.forEach { way -> way.removeAll { it == Page.List(l.id) } }
        Ask.deleteList(l.id)
    }

    /** A download that was chosen just now: if it is very large, the question about it opens by itself. */
    var chosen by mutableStateOf<String?>(null)
        private set

    fun download(list: String) {
        chosen = list
        Ask.download(list)
    }

    fun answered() {
        val list = chosen ?: return
        val state = Now.downloads[list]?.state ?: return
        if (state != "coming") chosen = null
        if (state == "large") sheet = Sheet.Download(list)
    }

    /** Asks for what the page shows, where it is not there or old. */
    fun arrived() {
        // The microphone is open only where that can be seen.
        if (page != Page.Search && Now.hearing.open) Ask.hearNoMore()
        look()
    }

    private fun look() = when (val p = page) {
        Page.Home, Page.Recent, Page.Charts -> Ask.home()
        Page.Search -> Ask.moods()
        Page.New -> Ask.releases()
        Page.Concerts -> Ask.concerts()
        is Page.List -> Ask.open(p.id)
        is Page.Artist -> Ask.artist(p.id)
        is Page.Album -> Ask.album(p.id)
        is Page.Mood -> Ask.mood(p.id)
        else -> {}
    }

    fun open(c: Card) = when (c.kind) {
        "playlist" -> go(Page.List(c.id))
        "album" -> go(Page.Album(c.id))
        "artist" -> go(Page.Artist(c.id))
        else -> Ask.play(c)
    }

    fun artist(a: Link) = a.id?.let { go(Page.Artist(it)) } ?: search(a.name)
    fun album(a: Link) = a.id?.let { go(Page.Album(it)) } ?: search(a.name)

    /** Opens the search with these words in it. */
    fun search(words: String) {
        sheet = null
        playerOpen = false
        searched = words
        Ask.look(words)
        Ask.search(words)
        root = Page.Search
        ways.getValue(Page.Search).run { if (size > 1) removeRange(1, size) }
    }

    /** One tap on Add. Without a list for it, the choice of one opens. */
    fun add(t: Track) {
        val list = Now.addList
        when {
            list == null -> sheet = Sheet.Pick(t).also { Ask.where(t.id) }
            t.id in list.songs -> Ask.takeOut(t.id)
            else -> Ask.add(t)
        }
    }

    fun pick(t: Track) {
        Ask.where(t.id)
        sheet = Sheet.Pick(t)
    }

    suspend fun movePlayer(open: Boolean, speed: Float = 0f) {
        playerOpen = open
        player.animateTo(if (open) 1f else 0f, spring(0.88f, 420f), speed)
    }
}

val LocalUi = staticCompositionLocalOf<Ui> { error("no window") }
