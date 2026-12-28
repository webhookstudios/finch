package io.github.webhookstudios.finch.core

import kotlinx.serialization.Serializable

@Serializable
data class Episode(
    val id: String,
    val feed: String = "",
    val show: String = "",
    val title: String = "",
    val image: String = "",
    /** The show's own cover; [image] is the episode's, when it has one. */
    val show_image: String = "",
    val date: Long = 0,
    val duration: Long = 0,
    val size: Long = 0,
    val video: Boolean = false,
    val pos: Double = 0.0,
    val played: Boolean = false,
    val fresh: Boolean = false,
    val queued: Boolean = false,
    val downloaded: Boolean = false,
    /** 0 to 1 while downloading, -1 when the size isn't known, -2 while waiting its turn. */
    val downloading: Float? = null,
    val notes: String = "",
    val link: String = "",
) {
    val media get() = "ep:$id"
    val started get() = !played && pos > 5
    val fraction get() = if (duration > 0) (pos / duration).toFloat().coerceIn(0f, 1f) else 0f
    val left get() = if (started) (duration - pos.toLong()).coerceAtLeast(0) else duration
}

@Serializable
data class Show(
    val feed: String,
    val title: String = "",
    val author: String = "",
    val image: String = "",
    val genre: String = "",
    val episodes: Int = 0,
    val fresh: Int = 0,
    /** Episodes that haven't been played. */
    val left: Int = 0,
    val subscribed: Boolean = false,
    /** New episodes download on their own. */
    val auto: Boolean = false,
    val newest: Long = 0,
    val description: String = "",
    val link: String = "",
    /** The episode that was left partway most recently, if there is one. */
    val resume: String? = null,
    val items: List<Episode> = emptyList(),
)

@Serializable
data class Station(
    val key: String,
    val name: String = "",
    val url: String = "",
    val image: String = "",
    val tags: List<String> = emptyList(),
    val country: String = "",
    val code: String = "",
    val codec: String = "",
    val bitrate: Int = 0,
    val homepage: String = "",
    val favorite: Boolean = false,
) {
    val media get() = "st:$key"
    /** "United States" rather than the directory's "The United States Of America". */
    val place get() = placeName(code).ifEmpty { country }
}

fun placeName(code: String): String = if (code.length != 2) "" else runCatching { java.util.Locale.Builder().setRegion(code).build().displayCountry }.getOrDefault("")

/** Something ready to play: an episode or a station, with where to find it and where to start. */
@Serializable
data class Playable(
    val media: String,
    val uri: String,
    val title: String = "",
    val show: String = "",
    val image: String = "",
    val feed: String = "",
    val start: Double = 0.0,
    val duration: Long = 0,
    val live: Boolean = false,
    val mime: String = "",
    val favorite: Boolean = false,
    val homepage: String = "",
    val code: String = "",
    val downloaded: Boolean = false,
    val downloading: Float? = null,
)

@Serializable
data class Home(
    val going: List<Episode> = emptyList(),
    val queue: List<Episode> = emptyList(),
    val fresh: List<Episode> = emptyList(),
    val stations: List<Station> = emptyList(),
    val shows: Int = 0,
) {
    val empty get() = shows == 0 && going.isEmpty() && queue.isEmpty() && stations.isEmpty()
}

@Serializable
data class Radio(val favorites: List<Station> = emptyList(), val recent: List<Station> = emptyList(), val genres: List<String> = emptyList())

@Serializable
data class Downloaded(val episodes: List<Episode> = emptyList(), val bytes: Long = 0)

fun List<Show>.sorted(by: String): List<Show> {
    val names = sortedBy { it.title.lowercase() }
    return when (by) {
        "za" -> names.reversed()
        "recent" -> names.sortedByDescending { it.newest }
        "left" -> names.sortedByDescending { it.left }
        else -> names
    }
}

/** The show an episode belongs to, also when there's no subscription to it. */
private val Episode.from get() = feed.ifEmpty { show }

/** Downloads gathered into their shows, for the phone's tiles and the car's. */
fun List<Episode>.byShow(sort: String): List<Show> = groupBy { it.from }.map { (feed, e) ->
    Show(feed, e[0].show, image = e[0].show_image, episodes = e.size, left = e.count { !it.played }, newest = e.maxOf { it.date })
}.sorted(sort)

/** One of those shows' episodes, newest first. */
fun List<Episode>.ofShow(feed: String): List<Episode> = filter { it.from == feed }.sortedByDescending { it.date }

@Serializable
data class Playlist(
    val id: String,
    val name: String = "",
    val count: Int = 0,
    val unheard: Int = 0,
    /** Seconds of it still to hear. */
    val left: Long = 0,
    val images: List<String> = emptyList(),
    /** The first episode's show, for the color of its tile. */
    val show: String = "",
    val downloaded: Int = 0,
    /** On their way to the phone, or waiting to be. */
    val going: List<String> = emptyList(),
    /** Still to download. */
    val need: Int = 0,
    val need_bytes: Long = 0,
    /** Whether the episode that was asked about is in it. */
    val has: Boolean = false,
    val items: List<Episode> = emptyList(),
) {
    val media get() = "pl:$id"
    val kept get() = count > 0 && need == 0 && going.isEmpty()
}

@Serializable
data class Added(val added: Int = 0, val download: List<String> = emptyList())

/** What downloads take up, and how much of that has been heard. */
@Serializable
data class Storage(val episodes: Int = 0, val bytes: Long = 0, val heard: Int = 0, val heard_bytes: Long = 0)

@Serializable
data class Found(val shows: List<Show> = emptyList(), val episodes: List<Episode> = emptyList(), val stations: List<Station> = emptyList())

@Serializable
data class Country(val code: String, val name: String)

@Serializable
data class Refreshed(val new: Int = 0, val download: List<String> = emptyList(), val failed: Int = 0)

@Serializable
data class Imported(val added: Int = 0, val failed: Int = 0, val known: Int = 0)

@Serializable
data class Subscribed(val feed: String, val title: String = "")

@Serializable
data class Settings(
    val theme: String = "sedge",
    val scheme: String = "system",
    val accent: String = "",
    val speed: Float = 1f,
    val skip_back: Int = 15,
    val skip_forward: Int = 30,
    val continuous: Boolean = true,
    val refresh_hours: Int = 6,
    val auto_download: Int = 0,
    val delete_played: Boolean = false,
    val episode_filter: String = "all",
    val country: String = "US",
    // The rest are only on the phone.
    val wifi_only: Boolean = true,
    /** On a podcast's page, leave out what's been heard. */
    val hide_played: Boolean = false,
    /** The order of the Shows page and of Downloads: "az", "za", "recent" or "left". */
    val show_sort: String = "az",
    /** What the number on a show's cover counts: "new" or "left". */
    val show_badge: String = "new",
    /** On the Radio page, only the favorites. */
    val radio_favorites: Boolean = false,
    /** How many automatic downloads to keep of each show. [auto_download] is the same, or 0 when it's off. */
    val auto_keep: Int = 3,
    /** Every show, or only the ones that were chosen. */
    val auto_all: Boolean = true,
    val auto_charging: Boolean = false,
    /** Download what's added to Up Next. */
    val auto_queue: Boolean = false,
    /** Hours to keep a download after it's been heard; 0 for not at all, -1 for as long as you like. */
    val remove_after: Int = -1,
    /** Megabytes, or 0 for no limit. */
    val space_limit: Int = 0,
)
