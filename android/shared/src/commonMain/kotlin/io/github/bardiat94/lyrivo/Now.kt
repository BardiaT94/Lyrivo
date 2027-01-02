@file:OptIn(ExperimentalSerializationApi::class)

package io.github.bardiat94.lyrivo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject

val json = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    namingStrategy = JsonNamingStrategy.SnakeCase
}

// What the engine shows, as in `crates/model` and `crates/mobile/src/shown.rs`.

@Serializable data class Link(val name: String, val id: String? = null)
@Serializable data class Person(val id: String, val name: String, val picture: String? = null)
@Serializable data class Added(val at: Long? = null, val by: Person? = null)

@Serializable
data class Track(
    val id: String,
    val title: String,
    val artists: List<Link> = listOf(),
    val album: Link? = null,
    val durationS: Int? = null,
    val cover: String? = null,
    val setId: String? = null,
    val added: Added = Added(),
) {
    val by get() = artists.joinToString(", ") { it.name }

    /** Somebody else's song in a shared playlist stays there (`Track::can_go` in the engine). */
    val canGo get() = setId != null || added.by == null
}

/** `adds`: takes songs, one's own or shared by somebody. `pinned`: kept at the top. `stays`: YouTube's own, which cannot leave the library. `people`: those who share it. */
@Serializable data class Playlist(val id: String, val title: String, val subtitle: String = "", val cover: String? = null, val own: Boolean = false, val adds: Boolean = false, val pinned: Boolean = false, val stays: Boolean = false, val people: String = "", val firstNames: String = "")
@Serializable data class Card(val kind: String, val id: String, val title: String, val subtitle: String = "", val cover: String? = null, val song: Track? = null) {
    /** It starts the mix of a loved song, as `starts_mix` in the engine knows it. */
    val startsMix get() = kind == "song" && id.startsWith("mix ")
}
@Serializable data class Shelf(val title: String, val cards: List<Card>)
@Serializable data class Mix(val song: Track, val songs: List<Track>)
@Serializable data class Account(val name: String, val premium: Boolean = false, val handle: String = "", val picture: String? = null) {
    /** What one is called: the first of the names. */
    val first get() = name.trim().split(Regex("\\s+")).first().ifEmpty { null }
}
@Serializable data class Known(val id: String, val account: Account)
@Serializable data class Accounts(val now: String = "", val all: List<Known> = listOf())
@Serializable data class Who(val state: String = "unknown", val account: Account? = null, val accounts: Accounts = Accounts(), val adding: Boolean = false)
/** `noDefault`: no playlist gets songs with one tap, and somebody wants it so. */
@Serializable data class Library(val lists: List<Playlist> = listOf(), val noDefault: Boolean = false, val reading: Boolean = false, val trouble: String? = null)

@Serializable
data class Deck(
    val song: Track? = null,
    val list: String? = null,
    val going: String = "not",
    val ms: Long = 0,
    val lengthMs: Long = 0,
    val shuffled: Boolean = false,
    val repeat: String = "off",
    val volume: Float = 1f,
    val lyricsRead: Boolean = false,
    val translating: String? = null,
    val untranslated: String? = null,
    val stopsAfterSong: Boolean = false,
    val stopsIn: Long? = null,
) {
    /** It plays, or will as soon as it can. */
    val on get() = going != "not"
}

@Serializable data class Line(val startMs: Int, val endMs: Int, val text: String, val verse: Boolean = false)
@Serializable data class Lyrics(val lines: List<Line>, val timed: Boolean, val from: String)

/** The lyrics in another language, a line for each line. */
@Serializable data class Translation(val lang: String, val from: String, val lines: List<String>)
@Serializable data class AddList(val id: String, val title: String, val songs: Set<String>)
@Serializable data class Holding(val song: String, val lists: Set<String>)
@Serializable data class Said(val number: Long, val text: String, val undo: Boolean)
/** `mixes`: from loved songs and YouTube's own; `around`: the few of the shelves that are shown, one at a time. */
@Serializable data class Home(val loved: List<Mix> = listOf(), val mixes: List<Card> = listOf(), val around: List<Shelf> = listOf(), val recent: List<Track> = listOf(), val albums: List<Card> = listOf(), val shelves: List<Shelf> = listOf(), val reading: Boolean = false, val trouble: String? = null)

/** The songs that stay on the device, how many there may be, and what may be chosen: MB and its name. */
@Serializable
data class Room(val mostMb: Int, val saver: Boolean, val some: Boolean, val used: String, val loaded: String = "", val warn: Boolean = true, val choices: List<Choice>) {
    @Serializable data class Choice(val mb: Int, val name: String)
    val now get() = choices.find { it.mb == mostMb }?.name ?: "$mostMb MB"
}

/** What somebody wrote under a song. `moment`: "2 years ago". `answered`: there are answers to it. */
@Serializable
data class Comment(
    val id: String,
    val by: String = "",
    val face: String? = null,
    val artist: Boolean = false,
    @SerialName("when") val moment: String = "",
    val text: String = "",
    val likes: String = "",
    val loved: Boolean = false,
    val count: String = "",
    val answered: Boolean = false,
)

/** Answers to a comment. */
@Serializable data class Written(val all: List<Comment> = listOf(), val more: Boolean = false, val reading: Boolean = false, val trouble: String? = null)

/** What people wrote under `song`. `off`: nobody can. */
@Serializable
data class Talk(
    val song: String = "",
    val count: String? = null,
    val off: Boolean = false,
    val all: List<Comment> = listOf(),
    val more: Boolean = false,
    val reading: Boolean = false,
    val trouble: String? = null,
    val answers: Map<String, Written> = mapOf(),
)

@Serializable data class Seller(val name: String, val url: String)

/** A concert. `date`: "2027-05-06". `near`: "80 miles", only where it is near. */
@Serializable data class Ticket(val date: String, val time: String = "", val city: String = "", val venue: String = "", val sellers: List<Seller> = listOf(), val near: String? = null)

/** The concerts of one artist. `cut`: there can be later ones. */
@Serializable data class Tour(val id: String? = null, val name: String, val picture: String? = null, val about: String = "", val all: List<Ticket> = listOf(), val cut: Boolean = false)

/** `quiet`: "Low, Enya and 9 more", those without a concert. */
@Serializable data class Artists(val tours: List<Tour> = listOf(), val quiet: String = "")

/** The page with the concerts. `follows`: how many artists the account follows; `done` of `of` were asked about. */
@Serializable
data class Concerts(
    val followed: Artists = Artists(),
    val heard: Artists = Artists(),
    val others: Artists = Artists(),
    val follows: Int? = null,
    val done: Int = 0,
    val of: Int = 0,
    val nothing: String = "",
    val home: OnHome? = null,
    val reading: Boolean = false,
    val trouble: String? = null,
)

/** Lyrivo itself: `links` are what stands on a button, and its page; `looks`: a newer version can be asked for. */
@Serializable data class About(val version: String = "", val words: List<String> = listOf(), val links: List<List<String>> = listOf(), val looks: Boolean = false)

/** A mood or a kind of music; `id` is what the engine is asked with, `color` YouTube's own for it. */
@Serializable data class Mood(val name: String, val id: String, val color: List<Int> = listOf(128, 128, 128))
@Serializable data class MoodGroup(val title: String, val all: List<Mood>)

/** What somebody did for a song, and the names. */
@Serializable data class Credit(val what: String, val names: String)

/** The line on Home about concerts: how many, and the next one. */
@Serializable data class OnHome(val title: String, val next: String)

/** What came out lately: albums and singles of artists they know, of others, and new songs YouTube chose. */
@Serializable data class Releases(val yours: List<Card> = listOf(), val others: List<Card> = listOf(), val songs: List<Track> = listOf(), val reading: Boolean = false, val trouble: String? = null)

/** A newer Lyrivo, and the page that says what is new and how to install it. */
@Serializable data class Newer(val version: String, val url: String)

/** A page of the internet the engine found for somebody; `number` is new each time. */
@Serializable data class Opens(val number: Long, val url: String)

/** Where somebody is, and how many miles are near; without `miles`, any distance. `wrong`: what was typed and is no place. */
@Serializable
data class Near(val place: String = "", val miles: Int? = null, val wrong: String? = null, val choices: List<Far> = listOf()) {
    @Serializable data class Far(val miles: Int? = null, val name: String)
}

/** How far the download of a playlist is. `state`: "coming", "here", "enough" (somebody stopped it), "wifi", "large" or "stopped"; `trouble` says more of the last two. */
@Serializable data class Download(val here: Int = 0, val all: Int = 0, val state: String = "coming", val trouble: String? = null) {
    /** There is something to stop, and something that would stay. */
    val canStop get() = here > 0 && state != "here" && state != "enough"
}

@Serializable data class Country(val code: String, val name: String)
@Serializable data class Charts(val country: String, val countries: List<Country>, val lists: List<Card>, val albums: List<Card>, val artists: List<Card>)
@Serializable data class Found(val best: Card? = null, val songs: List<Track> = listOf(), val videos: List<Track> = listOf(), val artists: List<Card> = listOf(), val albums: List<Card> = listOf(), val playlists: List<Card> = listOf())
@Serializable data class Paper<T>(val it: T? = null, val reading: Boolean = false, val trouble: String? = null)
@Serializable data class Look(val words: String = "", val own: List<Track> = listOf(), val asked: String = "", val found: Paper<Found> = Paper(), val allSongs: Boolean = false, val allVideos: Boolean = false)
/**
 * What the microphone listens for: "no", "listening", "found", "nothing" or "failed". `words`: what was searched for.
 * While somebody says what they look for, "speaking" with the words so far; then "said" or "unsaid".
 */
@Serializable data class Hearing(val state: String = "no", val loud: Float = 0f, val trouble: String? = null, val number: Long = 0, val title: String = "", val artist: String = "", val words: String = "", val songs: List<Track> = listOf()) {
    /** The microphone is open. */
    val open get() = state == "listening" || state == "speaking"

    /** Nothing came of it. */
    val missed get() = state == "nothing" || state == "failed" || state == "unsaid"
}
@Serializable data class Songs(val title: String = "", val cover: String? = null, val total: Int? = null, val from: Int = 0, val tracks: List<Track> = listOf(), val reading: Boolean = false, val trouble: String? = null)

@Serializable
data class Artist(
    val name: String,
    val knownBy: String = "",
    val picture: String? = null,
    val songs: List<Track> = listOf(),
    val allSongs: String? = null,
    val mix: String? = null,
    val shelves: List<Shelf> = listOf(),
    val about: String = "",
    val fromWikipedia: Boolean = false,
    val channel: String? = null,
    val followed: Boolean = false,
)

@Serializable data class Album(val title: String, val about: String = "", val artists: List<Link> = listOf(), val cover: String? = null, val list: String? = null, val songs: List<Track> = listOf())

/** Stand for "nothing new about this", where null says that it is gone. */
private val OLD_LYRICS = Lyrics(listOf(), false, "")
private val OLD_TRANSLATION = Translation("", "", listOf())
private val OLD_ADD_LIST = AddList("", "", setOf())
private val OLD_HOLDING = Holding("", setOf())
private val OLD_SAID = Said(0, "", false)
private val OLD_UPDATE = Newer("", "")

@Serializable
private data class News(
    val about: About? = null,
    val who: Who? = null,
    val library: Library? = null,
    val deck: Deck? = null,
    val lyrics: Lyrics? = OLD_LYRICS,
    val translation: Translation? = OLD_TRANSLATION,
    val next: List<Track>? = null,
    val light: Boolean = false,
    val ratings: Map<String, String>? = null,
    val addList: AddList? = OLD_ADD_LIST,
    val holding: Holding? = OLD_HOLDING,
    val said: Said? = OLD_SAID,
    val room: Room? = null,
    val downloads: Map<String, Download>? = null,
    val home: Home? = null,
    val charts: Paper<Charts>? = null,
    val look: Look? = null,
    val comments: Talk? = null,
    val concerts: Concerts? = null,
    val releases: Releases? = null,
    val moods: Paper<List<MoodGroup>>? = null,
    val mood: Map<String, Paper<List<Shelf>>?> = mapOf(),
    val credits: Map<String, Paper<List<Credit>>?> = mapOf(),
    val near: Near? = null,
    val opens: Opens? = null,
    val update: Newer? = OLD_UPDATE,
    val hearing: Hearing? = null,
    val speaks: Boolean? = null,
    val songs: Map<String, Songs?> = mapOf(),
    val artists: Map<String, Paper<Artist>?> = mapOf(),
    val albums: Map<String, Paper<Album>?> = mapOf(),
    val tours: Map<String, Tour?> = mapOf(),
)

/** What there is to show, as the engine said last. */
object Now {
    var about by mutableStateOf(About())
        private set
    var who by mutableStateOf(Who())
        private set
    var library by mutableStateOf(Library())
        private set
    var deck by mutableStateOf(Deck())
        private set
    var lyrics by mutableStateOf<Lyrics?>(null)
        private set
    var translation by mutableStateOf<Translation?>(null)
        private set
    var next by mutableStateOf(listOf<Track>())
        private set

    /** Goes up when the light is another one. */
    var light by mutableIntStateOf(0)
        private set
    var ratings by mutableStateOf(mapOf<String, String>())
        private set
    var addList by mutableStateOf<AddList?>(null)
        private set
    var holding by mutableStateOf<Holding?>(null)
        private set
    var said by mutableStateOf<Said?>(null)
        private set
    var room by mutableStateOf<Room?>(null)
        private set
    var downloads by mutableStateOf(mapOf<String, Download>())
        private set
    var home by mutableStateOf(Home())
        private set
    var charts by mutableStateOf(Paper<Charts>())
        private set
    var look by mutableStateOf(Look())
        private set
    var comments by mutableStateOf(Talk())
        private set
    var concerts by mutableStateOf(Concerts())
        private set
    var releases by mutableStateOf(Releases())
        private set
    var moods by mutableStateOf(Paper<List<MoodGroup>>())
        private set
    var near by mutableStateOf(Near())
        private set
    var opens by mutableStateOf<Opens?>(null)
        private set
    var update by mutableStateOf<Newer?>(null)
        private set
    var hearing by mutableStateOf(Hearing())
        private set

    /** The engine can listen to what somebody looks for. */
    var speaks by mutableStateOf(false)
        private set
    val songs = mutableStateMapOf<String, Songs>()
    val artists = mutableStateMapOf<String, Paper<Artist>>()
    val albums = mutableStateMapOf<String, Paper<Album>>()
    val tours = mutableStateMapOf<String, Tour>()
    val mood = mutableStateMapOf<String, Paper<List<Shelf>>>()
    val credits = mutableStateMapOf<String, Paper<List<Credit>>>()

    /** Where the song is, in ms. The debug build's made-up songs have a clock of their own. */
    var clock: () -> Long = Engine::position

    /** The place of a playlist among those it can change places with, and how many they are. The default one always stands first. */
    fun place(l: Playlist): Pair<Int, Int>? {
        if (l.id == addList?.id) return null
        val with = library.lists.filter { it.id != addList?.id && it.pinned == l.pinned }
        return with.indexOfFirst { it.id == l.id } to with.size
    }

    /** Takes in what is new; whether it is about what plays. */
    fun tell(bytes: ByteArray): Boolean {
        val news = json.decodeFromString<News>(bytes.decodeToString())
        Snapshot.withMutableSnapshot { take(news) }
        return news.deck != null || news.addList !== OLD_ADD_LIST
    }

    private fun take(n: News) {
        n.about?.let { about = it }
        n.who?.let { who = it }
        n.library?.let { library = it }
        n.deck?.let { deck = it }
        if (n.lyrics !== OLD_LYRICS) lyrics = n.lyrics
        if (n.translation !== OLD_TRANSLATION) translation = n.translation
        n.next?.let { next = it }
        if (n.light) light++
        n.ratings?.let { ratings = it }
        if (n.addList !== OLD_ADD_LIST) addList = n.addList
        if (n.holding !== OLD_HOLDING) holding = n.holding
        if (n.said !== OLD_SAID) said = n.said
        n.room?.let { room = it }
        n.downloads?.let { downloads = it }
        n.home?.let { home = it }
        n.charts?.let { charts = it }
        n.look?.let { look = it }
        n.comments?.let { comments = it }
        n.concerts?.let { concerts = it }
        n.releases?.let { releases = it }
        n.moods?.let { moods = it }
        n.near?.let { near = it }
        n.opens?.let { opens = it }
        if (n.update !== OLD_UPDATE) update = n.update
        n.hearing?.let { hearing = it }
        n.speaks?.let { speaks = it }
        for ((id, new) in n.songs) {
            // Only its end comes when a list grew.
            if (new == null) songs.remove(id) else songs[id] = if (new.from == 0) new else new.copy(tracks = songs[id]?.tracks.orEmpty().take(new.from) + new.tracks)
        }
        for ((id, new) in n.artists) if (new == null) artists.remove(id) else artists[id] = new
        for ((id, new) in n.albums) if (new == null) albums.remove(id) else albums[id] = new
        for ((id, new) in n.tours) if (new == null) tours.remove(id) else tours[id] = new
        for ((id, new) in n.mood) if (new == null) mood.remove(id) else mood[id] = new
        for ((id, new) in n.credits) if (new == null) credits.remove(id) else credits[id] = new
    }
}

/** What the user wants, as `crates/mobile/src/asks.rs` reads it. */
object Ask {
    /** The debug build's made-up songs have no engine that answers. */
    var engine: (ByteArray) -> Unit = Engine::ask

    private fun send(what: String, more: JsonObjectBuilder.() -> Unit = {}) = engine(buildJsonObject { put("do", what); more() }.toString().encodeToByteArray())
    private fun JsonObjectBuilder.song(t: Track?) = put("song", json.encodeToJsonElement(t))

    fun signIn() = send("sign_in")
    fun signOut(id: String) = send("sign_out") { put("id", id) }
    fun switch(id: String) = send("switch") { put("id", id) }
    fun refresh() = send("refresh")
    /** The app is seen again: the playlists may have changed somewhere else. */
    fun seen() = send("seen")
    fun open(id: String) = send("open") { put("id", id) }
    fun home() = send("home")
    fun charts(code: String) = send("charts") { put("code", code) }
    fun artist(id: String) = send("artist") { put("id", id) }
    fun album(id: String) = send("album") { put("id", id) }
    fun look(words: String) = send("look") { put("words", words) }
    fun search(words: String) = send("search") { put("words", words) }
    /** Which song is playing around here; and no more of it. */
    fun hear() = send("hear")
    /** Somebody says what they look for, where [Now.speaks]. */
    fun speak() = send("speak")
    fun hearNoMore() = send("hear_no_more")
    fun moreSongs() = send("more_songs")
    fun moreVideos() = send("more_videos")
    fun comments(song: String) = send("comments") { put("song", song) }
    fun moreComments() = send("more_comments")
    fun answers(id: String) = send("answers") { put("id", id) }
    fun concerts() = send("concerts")
    fun releases() = send("releases")
    fun moods() = send("moods")
    fun mood(id: String) = send("mood") { put("id", id) }
    /** Opens the music video of a song on YouTube. */
    fun video(t: Track) = send("video") { song(t) }
    /** No more of the newer version that is told of. */
    fun hideUpdate() = send("hide_update")
    fun checkUpdate() = send("check_update")
    fun credits(song: String) = send("credits") { put("song", song) }

    /** The city or ZIP code somebody is at; empty: it is not said. */
    fun near(words: String) = send("near") { put("words", words) }

    /** How many miles are near; without them, any distance. */
    fun within(miles: Int?) = send("within") { miles?.let { put("miles", it) } }
    fun follow(id: String, on: Boolean) = send("follow") { put("id", id); put("on", on) }

    /** The songs `place` has, from the one at `at`, or shuffled. */
    fun play(place: From, at: Int?) = send("play") {
        putJsonObject("from") { put("in", place.kind); place.id?.let { put("id", it) } }
        at?.let { put("at", it) }
    }

    fun play(card: Card, shuffled: Boolean = false) = send("play_card") { put("card", json.encodeToJsonElement(card)); put("shuffled", shuffled) }
    fun mix(t: Track) = send("mix") { song(t) }
    fun mixList(id: String) = send("mix_list") { put("id", id) }
    fun mixNamed(id: String, name: String) = send("mix_named") { put("id", id); put("name", name) }
    fun mixLoved(at: Int) = send("mix_loved") { put("at", at) }
    fun after(t: Track) = send("after") { song(t) }
    fun jump(at: Int) = send("jump") { put("at", at) }
    fun toggle() = send("toggle")
    fun next() = send("next")
    fun previous() = send("previous")
    fun seek(ms: Long) = send("seek") { put("ms", ms.coerceAtLeast(0)) }
    fun shuffle(on: Boolean) = send("shuffle") { put("on", on) }
    fun repeat(how: String) = send("repeat") { put("how", how) }
    fun volume(to: Float) = send("volume") { put("to", to) }
    fun sleepIn(minutes: Int) = send("sleep_in") { put("minutes", minutes) }
    fun sleepAfterSong() = send("sleep_after_song")
    fun sleepNever() = send("sleep_never")

    fun keepSongs(mb: Int) = send("keep_songs") { put("mb", mb) }
    fun forgetSongs() = send("forget_songs")
    fun download(list: String) = send("download") { put("list", list) }
    fun undownload(list: String) = send("undownload") { put("list", list) }
    /** No more songs of it: those that are here stay. */
    fun stopDownload(list: String) = send("stop_download") { put("list", list) }
    fun downloadLarge(list: String, neverAsk: Boolean) = send("download_large") { put("list", list); put("never_ask", neverAsk) }
    fun warnLarge(on: Boolean) = send("warn_large") { put("on", on) }
    fun downloadAnyway() = send("download_anyway")
    fun saveData(on: Boolean) = send("save_data") { put("on", on) }

    /** The lyrics of the song that is on in this language; without one, as they are sung. */
    fun translate(to: String?) = send("translate") { to?.let { put("to", it) } }

    /** Into the playlist for one tap, or into `list`. */
    fun add(t: Track, list: String? = null) = send("add") { song(t); list?.let { put("list", it) } }
    fun takeOut(song: String, list: String? = null) = send("take_out") { put("song", song); list?.let { put("list", it) } }
    fun newList(title: String, t: Track?) = send("new_list") { put("title", title); t?.let { song(it) } }
    fun addHere(list: String) = send("add_here") { put("list", list) }
    /** Add asks where to put each song. */
    fun addNowhere() = send("add_nowhere")
    fun pin(list: String, on: Boolean) = send("pin") { put("list", list); put("on", on) }

    /** Puts a playlist at this place among the pinned ones, or among the others. */
    fun place(list: String, to: Int) = send("place") { put("list", list); put("to", to) }
    fun deleteList(list: String) = send("delete_list") { put("list", list) }
    fun rate(t: Track, how: String) = send("rate") { song(t); put("how", how) }
    fun undo() = send("undo")
    fun where(song: String) = send("where") { put("song", song) }
}

/** Where songs on the screen are from. */
data class From(val kind: String, val id: String? = null) {
    companion object {
        val Recent = From("recent")
        val Own = From("own")
        val Found = From("found")
        val Videos = From("videos")
        val Releases = From("releases")
        val Heard = From("heard")
        fun list(id: String) = From("list", id)
        fun artist(id: String) = From("artist", id)
        fun album(id: String) = From("album", id)
    }
}
