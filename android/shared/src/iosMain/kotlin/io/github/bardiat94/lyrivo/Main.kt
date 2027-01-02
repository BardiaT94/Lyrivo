package io.github.bardiat94.lyrivo

import androidx.compose.ui.window.ComposeUIViewController
import io.github.bardiat94.lyrivo.ui.Page
import io.github.bardiat94.lyrivo.ui.Phone
import io.github.bardiat94.lyrivo.ui.Themed
import io.github.bardiat94.lyrivo.ui.Ui
import platform.Foundation.NSData
import platform.UIKit.UIViewController

private val ui = Ui()

/** Everything there is to see. `engine`: Swift's way to the engine, which runs already. */
fun screens(engine: Bridge): UIViewController {
    bridge = engine
    Settings.open(Preferences(), false)
    return ComposeUIViewController { Themed { Phone(ui) } }
}

/** What was shown grows old while the app is out of sight. */
fun back() {
    Ask.seen()
    ui.arrived()
}

/** Out of sight: nobody sees any more that it listens. */
fun away() {
    if (Now.hearing.open) Ask.hearNoMore()
}

/** For pictures out of the simulator, where nobody taps: made-up songs as `tools/android-demo.py` writes them, and the page to show. */
fun demo(json: NSData?, page: String) {
    // The engine knows none of these songs, and would say so.
    if (json != null) Ask.engine = {}
    json?.let { news(it) }
    if (json != null) Now.clock = { Now.deck.ms }
    val (what, more) = page.substringBefore(':') to page.substringAfter(':', "")
    when (what) {
        "search" -> ui.search(more)
        "new" -> ui.root(Page.New)
        "mood" -> ui.go(Page.Mood(more, more))
        "concerts" -> ui.go(Page.Concerts)
        "lists" -> ui.root(Page.Lists)
        "list" -> ui.go(Page.List(more))
        "artist" -> ui.go(Page.Artist(more))
        "settings" -> ui.go(Page.Settings)
        "player" -> ui.playerOpen = true
    }
}
