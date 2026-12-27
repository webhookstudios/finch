package io.github.webhookstudios.finch.play

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale

/** "48 min", "1 hr 12 min". */
fun minutes(seconds: Long): String {
    val m = ((seconds + 30) / 60).coerceAtLeast(1)
    return when {
        m < 60 -> "$m min"
        m % 60 == 0L -> "${m / 60} hr"
        else -> "${m / 60} hr ${m % 60} min"
    }
}

/** "Today", "Yesterday", "Tuesday", "Jun 3", "Jun 3, 2024". */
fun day(epoch: Long, now: LocalDate = LocalDate.now()): String {
    if (epoch <= 0) return ""
    val d = Instant.ofEpochSecond(epoch).atZone(ZoneId.systemDefault()).toLocalDate()
    val ago = ChronoUnit.DAYS.between(d, now)
    return when {
        ago <= 0L -> "Today"
        ago == 1L -> "Yesterday"
        ago < 7 -> d.format(DateTimeFormatter.ofPattern("EEEE", Locale.getDefault()))
        d.year == now.year -> d.format(DateTimeFormatter.ofPattern("MMM d", Locale.getDefault()))
        else -> d.format(DateTimeFormatter.ofPattern("MMM d, yyyy", Locale.getDefault()))
    }
}

/** "1:02:09" or "4:31". */
fun clock(ms: Long): String {
    val s = (ms / 1000).coerceAtLeast(0)
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}

/** Why something isn't playing, for the screen, the lock screen and the car alike. */
fun trouble(code: Int): String = when (code) {
    in 2000..2003 -> "Can't reach it right now. Check the connection and try again."
    in 2004..2999 -> "The server didn't have it. It may have moved."
    in 3000..4999 -> "This phone can't play that kind of file."
    else -> "It stopped unexpectedly. Try again."
}

fun megabytes(bytes: Long): String = when {
    bytes >= 1_000_000_000 -> "%.1f GB".format(bytes / 1e9)
    bytes >= 1_000_000 -> "${bytes / 1_000_000} MB"
    else -> "under 1 MB"
}
