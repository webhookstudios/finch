package io.github.webhookstudios.finch.play

import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.session.MediaConstants
import io.github.webhookstudios.finch.core.Downloaded
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Found
import io.github.webhookstudios.finch.core.Home
import io.github.webhookstudios.finch.core.Playlist
import io.github.webhookstudios.finch.core.Radio
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.byShow
import io.github.webhookstudios.finch.core.ofShow
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull

/**
 * What the car screen lists. Android Auto shows up to four tabs, and drivers get few taps, so
 * the first tab is everything a person is likely to want right now, in groups.
 */
object CarLibrary {
    const val ROOT = "root"
    private const val RECENT = "root/recent"
    const val LISTEN = "tab/listen"
    const val SHOWS = "tab/shows"
    const val RADIO = "tab/radio"
    const val DOWNLOADS = "tab/downloads"
    val TABS = listOf(LISTEN, SHOWS, RADIO, DOWNLOADS)

    private const val GRID = MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_GRID_ITEM
    private const val LIST = MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_LIST_ITEM
    /** Long lists are cut short while driving anyway. */
    private const val MOST = 60

    fun root(recent: Boolean): MediaItem = Items.folder(if (recent) RECENT else ROOT, "Finch", browsable = LIST, playable = LIST)

    private fun tab(id: String): MediaItem = when (id) {
        LISTEN -> Items.folder(id, "Listen", art = Items.drawable("ph_headphones_fill"), type = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED, playable = LIST)
        SHOWS -> Items.folder(id, "Shows", art = Items.drawable("ph_squares_four_fill"), type = MediaMetadata.MEDIA_TYPE_FOLDER_PODCASTS, browsable = GRID)
        RADIO -> Items.folder(id, "Radio", art = Items.drawable("ph_radio_fill"), type = MediaMetadata.MEDIA_TYPE_FOLDER_RADIO_STATIONS, playable = GRID)
        else -> Items.folder(id, "Downloads", art = Items.drawable("ph_download_simple_fill"), type = MediaMetadata.MEDIA_TYPE_FOLDER_PODCASTS, browsable = GRID)
    }

    /** One item by id, or null when it's gone. */
    suspend fun item(id: String): MediaItem? = when {
        id == ROOT || id == RECENT -> root(id == RECENT)
        id in TABS -> tab(id)
        id.startsWith("dl:") -> downloads().ofShow(id.removePrefix("dl:")).byShow("az").firstOrNull()?.let(Items::downloads)
        id.startsWith("show:") -> Items.show(Finch.get<Show>("show", "feed" to id.removePrefix("show:")))
        id.startsWith("pl:") && '/' !in id -> Items.playlist(Finch.get<Playlist>("playlist", "id" to id.removePrefix("pl:")))
        id.startsWith("pl:") -> Items.playable(Finch.get("resolve", "media" to "ep:" + id.substringAfter('/')))
        else -> Items.playable(Finch.get("resolve", "media" to id))
    }

    suspend fun children(id: String): List<MediaItem>? = when {
        id == ROOT -> TABS.map(::tab)
        id == RECENT -> listOfNotNull(runCatching { Items.playable(Finch.get("last")) }.getOrNull())
        id == LISTEN -> listen()
        id == SHOWS -> {
            // Four tabs are all a car gives, so playlists come first in this one.
            val lists = Finch.get<List<Playlist>>("playlists").filter { it.count > 0 }.map { Items.playlist(it, "Playlists") }
            lists + Finch.get<List<Show>>("shows").sortedByDescending { it.fresh > 0 }.map { Items.show(it, if (lists.isEmpty()) null else "Shows") }
        }
        id == RADIO -> radio()
        id == DOWNLOADS -> downloads().byShow(Finch.settings.value.show_sort).map(Items::downloads)
        id.startsWith("dl:") -> downloads().ofShow(id.removePrefix("dl:")).take(MOST).map { Items.episode(it, underShow = true) }
        id.startsWith("pl:") -> Finch.get<Playlist>("playlist", "id" to id.removePrefix("pl:")).let { p -> p.items.take(MOST).map { Items.episode(it, from = p) } }
        id.startsWith("show:") -> {
            val show = Finch.get<Show>("show", "feed" to id.removePrefix("show:"))
            // Unheard first: that's nearly always what someone opening a show wants.
            val (heard, unheard) = show.items.partition { it.played }
            (unheard + heard).take(MOST).map { Items.episode(it, underShow = true) }
        }
        else -> null
    }

    /** What's on the phone already. What's still on its way can't be counted on in a car. */
    private suspend fun downloads() = Finch.get<Downloaded>("downloaded").episodes.filter { it.downloaded }

    private suspend fun listen(): List<MediaItem> {
        val home = Finch.get<Home>("home")
        val going = home.going.take(6)
        val queue = home.queue.filter { q -> going.none { it.id == q.id } }
        val fresh = home.fresh.filter { f -> going.none { it.id == f.id } && queue.none { it.id == f.id } }
        return (going.map { Items.episode(it, "Continue listening") } +
            queue.map { Items.episode(it, "Up Next") } +
            fresh.map { Items.episode(it, "New episodes") }).take(MOST)
    }

    private suspend fun radio(): List<MediaItem> {
        val r = Finch.get<Radio>("radio")
        val recent = r.recent.filter { x -> r.favorites.none { it.key == x.key } }
        return (r.favorites.map { Items.station(it, "Favorites") } + recent.map { Items.station(it, "Recently played") }).take(MOST)
    }

    /** Search from the car: the person's own things at once, then the directories if they answer in time. */
    suspend fun search(q: String): List<MediaItem> = coroutineScope {
        val mine = Finch.get<Found>("library_search", "q" to q)
        val stations = async { withTimeoutOrNull(9000) { runCatching { Finch.get<List<io.github.webhookstudios.finch.core.Station>>("stations", "name" to q) }.getOrNull() } }
        val shows = async { withTimeoutOrNull(9000) { runCatching { Finch.get<List<Show>>("search_podcasts", "q" to q) }.getOrNull() } }
        val known = mine.shows.map { it.feed }.toSet()
        val saved = mine.stations.map { it.key }.toSet()
        mine.shows.map { Items.show(it, "Your shows") } +
            mine.stations.map { Items.station(it, "Your stations") } +
            mine.episodes.take(12).map { Items.episode(it, "Episodes") } +
            shows.await().orEmpty().filter { it.feed !in known }.take(12).map { Items.show(it, "More shows") } +
            stations.await().orEmpty().filter { it.key !in saved }.take(12).map { Items.station(it, "More stations") }
    }
}
