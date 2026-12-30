package io.github.bardiat94.lyrivo.ui

import io.github.bardiat94.lyrivo.Line
import io.github.bardiat94.lyrivo.Lyrics
import kotlinx.datetime.TimeZone
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.time.Instant

class WordsTest {
    private val lyrics = Lyrics(listOf(Line(2000, 4000, "one", true), Line(4200, 6000, "two"), Line(20_000, 22_000, "three", true)), true, "youtube")

    @Test
    fun `the line is made of what is sung and where nobody sings`() {
        val all = pieces(lyrics, 30_000)
        assertEquals(listOf(null, 0, 1, null, 2, null), all.map { it.line })
        // A short rest belongs to the line before it, and there is no hole anywhere.
        assertEquals(listOf(0L, 2000, 4200, 6000, 20_000, 22_000), all.map { it.from })
        assertEquals(all.drop(1).map { it.from } + 30_000L, all.map { it.to })
        assertEquals(1, pieces(null, 30_000).size)
        assertEquals(1, pieces(lyrics.copy(timed = false), 30_000).size)
    }

    @Test
    fun `a place on the line and the moment it stands for agree`() {
        val laid = Laid(pieces(lyrics, 30_000), 30_000, 600f, 3f, 5f, 2f)
        for (ms in listOf(0L, 2500, 5000, 12_000, 21_000, 29_000)) assertTrue(kotlin.math.abs(laid.ms(laid.x(ms)) - ms) < 60, "$ms")
        assertEquals(30_000L, laid.ms(600f))
        // No room for the lines: one piece that still seeks.
        assertEquals(1, Laid(pieces(lyrics, 30_000), 30_000, 8f, 3f, 5f, 2f).places.size)
    }

    @Test
    fun `numbers and days read like words`() {
        assertEquals("2,460 songs", about("Sam • 2,460 tracks", null))
        assertEquals("2,457 songs", about("Sam • 2,460 tracks", 2457))
        assertEquals("1 song", about("Sam • 1 track", null))
        assertEquals("Auto playlist", about("Auto playlist", 3))
        assertEquals(listOf("0:07", "3:42", "1:02:03"), listOf(7L, 222, 3723).map(::clock))
        val now = Instant.parse("2026-12-29T12:00:00Z").epochSeconds
        val ago = { days: Long -> day(now - days * 24 * 3600, now, TimeZone.UTC) }
        assertEquals(listOf("Today", "Yesterday", "3 days ago", "Dec 14", "Dec 29, 2025"), listOf(-1L, 1, 3, 15, 365).map(ago))
        assertEquals(listOf("Dec 29, 2026, 12:00 PM", "Dec 29, 2026, 12:05 AM"), listOf(now, now - 12 * 3600 + 300).map { moment(it, TimeZone.UTC) })
        assertEquals(listOf("7", "999", "2,460", "1,234,567"), listOf(7, 999, 2460, 1_234_567).map(::thousands))
        val may = kotlinx.datetime.LocalDate.parse("2027-05-06")
        assertEquals(listOf("May", "Thu", "Thursday, May 6, 2027"), listOf(may.shortMonth, may.shortDay, whole(may)))
        assertEquals(listOf("Yes No", "Lyrics"), listOf(" Yes/ No?.", "??").map(::fileName))
    }

    @Test
    fun `persian and arabic run from the right`() {
        assertTrue(rtl("کوچه‌ی باران") && rtl("«شب»") && rtl("12 آهنگ"))
        assertTrue(!rtl("Paper Boats") && !rtl("1999") && !rtl("日本"))
    }
}
