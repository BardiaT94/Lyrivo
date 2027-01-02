package io.github.bardiat94.lyrivo.ui

import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.vector.PathParser

/** Lines 1.8 wide with round ends on a grid of 24, then filled parts, as SVG paths. */
class Icon(lines: String, filled: String) {
    val lines: Path? = lines.takeIf { it.isNotEmpty() }?.let { PathParser().parsePathString(it).toPath() }
    val filled: Path? = filled.takeIf { it.isNotEmpty() }?.let { PathParser().parsePathString(it).toPath() }
}

/** Lyrivo's own, the same as on the desktop (`crates/app/src/icons.rs`). */
object Icons {
    val Home = Icon("M4 11l8-7 8 7v8a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 19z M9.5 20v-6h5v6", "")
    val Search = Icon("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0z M16 16l4.5 4.5", "")
    val Concerts = Icon("M6.5 5.5h11a2.5 2.5 0 0 1 2.5 2.5v9.5a2.5 2.5 0 0 1 -2.5 2.5h-11a2.5 2.5 0 0 1 -2.5 -2.5v-9.5a2.5 2.5 0 0 1 2.5 -2.5z M4 10h16M8.5 3.5v4M15.5 3.5v4", "")
    /** Something comes down to here: a newer Lyrivo. */
    val Update = Icon("M12 6.500v8M8.500 11.200l3.500 3.500 3.500-3.500M8.500 17.500h7M3.500 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0z", "")
    /** The first, the second and the third. */
    val Charts = Icon("M6 19.500v-7M12 19.500v-15M18 19.500v-10", "")
    /** A film, on YouTube. */
    val Video = Icon("M6 5.500h12a2.500 2.500 0 0 1 2.500 2.500v8a2.500 2.500 0 0 1-2.500 2.500h-12a2.500 2.500 0 0 1-2.500-2.500v-8a2.500 2.500 0 0 1 2.500-2.500z", "M10.200 9.200v5.600a.5.5 0 0 0 .8.4l4.300-2.800a.5.5 0 0 0 0-.8l-4.300-2.800a.5.5 0 0 0-.8.4z")
    /** The sun as it comes up. */
    val New = Icon("M3.5 18.500h17M7 18.500a5 5 0 0 1 10 0M12 5.500v3.500M5 9l2.200 2.200M19 9l-2.200 2.200", "")
    val Settings = Icon("M4 7h9M17 7h3M4 17h3M11 17h9 M13 7a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z M7 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z", "")
    val Tick = Icon("M5 12.5l4.5 4.5L19 7.5", "")
    val Play = Icon("", "M8 5.2v13.6a1 1 0 0 0 1.5.9l11-6.8a1 1 0 0 0 0-1.8l-11-6.8A1 1 0 0 0 8 5.2z")
    val Pause = Icon("", "M7.8 5h1.4a1.3 1.3 0 0 1 1.3 1.3v11.4a1.3 1.3 0 0 1 -1.3 1.3h-1.4a1.3 1.3 0 0 1 -1.3 -1.3v-11.4a1.3 1.3 0 0 1 1.3 -1.3z M14.8 5h1.4a1.3 1.3 0 0 1 1.3 1.3v11.4a1.3 1.3 0 0 1 -1.3 1.3h-1.4a1.3 1.3 0 0 1 -1.3 -1.3v-11.4a1.3 1.3 0 0 1 1.3 -1.3z")
    val Next = Icon("M18 6v12", "M5 6v12l9-6z")
    val Previous = Icon("M6 6v12", "M19 6v12l-9-6z")
    val Shuffle = Icon("M3 7h4l9 10h5M3 17h4l2.5-2.8M13.5 9.8L16 7h5M18.5 4.5L21 7l-2.5 2.5M18.5 14.5L21 17l-2.5 2.5", "")
    val Repeat = Icon("M4 12V9.5A3.5 3.5 0 0 1 7.5 6H19M16 3l3 3-3 3M20 12v2.5a3.5 3.5 0 0 1-3.5 3.5H5M8 21l-3-3 3-3", "")
    val Mix = Icon("M8 12c5 0 4-7 9-7h3M8 12h12M8 12c5 0 4 7 9 7h3", "M2.2 12a2.8 2.8 0 1 0 5.6 0a2.8 2.8 0 1 0 -5.6 0z")
    val Add = Icon("M4 6h15M4 11h9M4 16h6M17 12.5v8M13 16.5h8", "")
    val Added = Icon("M4 6h15M4 11h9M4 16h6M13.5 17l3 3 5-6.5", "")
    val TakeOut = Icon("M4 6h15M4 11h9M4 16h6M13 16.5h8", "")
    val More = Icon("", "M3.2 12a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z M10.2 12a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z M17.2 12a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z")
    val Words = Icon("M4 6h9M4 12h16M4 18h5", "")
    val Delete = Icon("M5 7h14M9.5 7V4.5h5V7M7 7l.8 12.5h8.4L17 7M10.3 11v5M13.7 11v5", "")
    val Keep = Icon("M12 4v10M8 10.5l4 4 4-4M5 19h14", "")
    val Language = Icon("M4 6h9M8.5 4v2M11 6c-.8 4-3.5 6.5-7 8M6 9c1 2.5 3 4.2 5.5 5M13 20l4-9 4 9M14.5 17h5", "")
    val Close = Icon("M7 7l10 10M17 7L7 17", "")
    val Moon = Icon("M19.5 14.5A8 8 0 1 1 10 4.5a6.5 6.5 0 0 0 9.5 10z", "")
    val Back = Icon("M15 6l-6 6 6 6", "")
    val Forward = Icon("M9 6l6 6-6 6", "")
    val Artist = Icon("M8 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0z M4.5 20c.8-4 3.8-6 7.5-6s6.700 2 7.500 6", "")
    val Album = Icon("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0z M9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0z", "")
    val Place = Icon("M12 21c4.5-4.600 7-8.200 7-11a7 7 0 1 0-14 0c0 2.800 2.500 6.400 7 11z M9.5 10a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0z", "")
    val Down = Icon("M6 9l6 6 6-6", "")
    val Like = Icon("M7 11v8H4v-8zM7 11l4-7c1.7 0 2.5 1.2 2.2 2.7L12.5 10H18c1.3 0 2.2 1.2 1.9 2.5l-1.4 5A2 2 0 0 1 16.5 19H7", "")
    val Liked = Icon("M7 11v8H4v-8zM7 11l4-7c1.7 0 2.5 1.2 2.2 2.7L12.5 10H18c1.3 0 2.2 1.2 1.9 2.5l-1.4 5A2 2 0 0 1 16.5 19H7", "M7 11l4-7c1.7 0 2.5 1.2 2.2 2.7L12.5 10H18c1.3 0 2.2 1.2 1.9 2.5l-1.4 5A2 2 0 0 1 16.5 19H7zM7 11v8H4v-8z")
    val Dislike = Icon("M17 13V5h3v8zM17 13l-4 7c-1.7 0-2.5-1.2-2.2-2.7l.7-3.3H6c-1.3 0-2.2-1.2-1.9-2.5l1.4-5A2 2 0 0 1 7.5 5H17", "")
    val Share = Icon("M12 15V4M8 7.5L12 3.5l4 4M5 12v6.5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5V12", "")
    val Queue = Icon("M4 6h16M4 11h16M4 16h8", "M16 14.5v6l5-3z")
    val Pin = Icon("M9 4h6l-1 6 3 3H7l3-3zM12 13v7", "")
    /** The playlist that gets songs with one tap; full at the one that does. */
    val Star = Icon("M12.0 3.9L14.3 9.5L20.4 10.0L15.7 13.9L17.2 19.8L12.0 16.6L6.8 19.8L8.3 13.9L3.6 10.0L9.7 9.5z", "")
    val Starred = Icon("M12.0 3.9L14.3 9.5L20.4 10.0L15.7 13.9L17.2 19.8L12.0 16.6L6.8 19.8L8.3 13.9L3.6 10.0L9.7 9.5z", "M12.0 3.9L14.3 9.5L20.4 10.0L15.7 13.9L17.2 19.8L12.0 16.6L6.8 19.8L8.3 13.9L3.6 10.0L9.7 9.5z")
    /** What people wrote. */
    val Talk = Icon("M5 5h14a1.500 1.500 0 0 1 1.500 1.500v8A1.500 1.500 0 0 1 19 16h-7l-4.500 4v-4H5a1.500 1.500 0 0 1-1.500-1.500v-8A1.500 1.500 0 0 1 5 5z", "")
    val Up = Icon("M6 15l6-6 6 6", "")
    val Info = Icon("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0z M12 11v5M12 8v.1", "")
    /** A note with waves of sound: which song is playing around here? */
    val Recognize = Icon("M9.400 15.800V4.200c.5 1.900 1.900 2.700 3.900 3M15 11.200a5.500 5.500 0 0 1 0 6.600M17.900 8.700a9.500 9.500 0 0 1 0 11.600", "M4.500 15.800a2.900 2.900 0 1 0 5.800 0a2.900 2.900 0 1 0 -5.800 0z")
    /** Say what you look for. */
    val Mic = Icon("M9 6.5a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0zM5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3", "")
    val Lists = Icon("M7.500 4h9A3.500 3.500 0 0 1 20 7.500v9A3.500 3.500 0 0 1 16.500 20h-9A3.500 3.500 0 0 1 4 16.500v-9A3.500 3.500 0 0 1 7.500 4zM8 9h8M8 13h5", "")
    val Plus = Icon("M12 5v14M5 12h14", "")
    val Television = Icon("M5.500 5h13A2.500 2.500 0 0 1 21 7.500v7a2.500 2.500 0 0 1-2.500 2.500h-13A2.500 2.500 0 0 1 3 14.500v-7A2.500 2.500 0 0 1 5.500 5zM8 20.500h8", "")
}
