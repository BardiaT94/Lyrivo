package io.github.bardiat94.lyrivo.ui

import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.TimeZoneContext
import kotlinx.datetime.number
import kotlinx.datetime.toLocalDateTime
import kotlin.time.Clock
import kotlin.time.Instant

private val MONTHS = listOf("January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December")
private val DAYS = listOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")

private val LocalDate.long get() = MONTHS[month.number - 1]

/** "Dec". */
val LocalDate.shortMonth get() = long.take(3)

/** "Thu". */
val LocalDate.shortDay get() = DAYS[dayOfWeek.ordinal].take(3)

/** "Thursday, May 6, 2027". */
fun whole(d: LocalDate) = "${DAYS[d.dayOfWeek.ordinal]}, ${d.long} ${d.day}, ${d.year}"

private fun local(seconds: Long, zone: TimeZone) = Instant.fromEpochSeconds(seconds).toLocalDateTime(zone)

fun hour() = Clock.System.now().toLocalDateTime(TimeZoneContext.System.currentTimeZone()).hour

/** A moment in the past, the shorter the nearer: "Today", "3 days ago", "Dec 14". */
fun day(seconds: Long, now: Long = Clock.System.now().epochSeconds, zone: TimeZone = TimeZoneContext.System.currentTimeZone()): String {
    val (then, today) = local(seconds, zone).date to local(now, zone).date
    return when (val days = today.toEpochDays() - then.toEpochDays()) {
        in Long.MIN_VALUE..0 -> "Today"
        1L -> "Yesterday"
        in 2L..6L -> "$days days ago"
        else -> "${then.shortMonth} ${then.day}" + if (then.year == today.year) "" else ", ${then.year}"
    }
}

/** The same moment in full: "Dec 14, 2026, 11:12 PM". */
fun moment(seconds: Long, zone: TimeZone = TimeZoneContext.System.currentTimeZone()) = local(seconds, zone).run {
    "${date.shortMonth} ${date.day}, ${date.year}, ${(hour + 11) % 12 + 1}:${two(minute)} ${if (hour < 12) "AM" else "PM"}"
}

private fun two(n: Number) = "$n".padStart(2, '0')

/** 3:42, or 1:02:03. */
fun clock(s: Long) = if (s >= 3600) "${s / 3600}:${two(s / 60 % 60)}:${two(s % 60)}" else "${s / 60}:${two(s % 60)}"

fun thousands(n: Int) = "$n".reversed().chunked(3).joinToString(",").reversed()
