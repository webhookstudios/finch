package io.github.webhookstudios.finch.ui

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.webhookstudios.finch.core.Added
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.FinchError
import io.github.webhookstudios.finch.core.Playlist
import io.github.webhookstudios.finch.core.Settings
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.Subscribed
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.work.Jobs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonElement

/** A short message at the bottom of the screen, with something to undo or do next. */
class Notice(val text: String, val action: String? = null, val run: (suspend () -> Unit)? = null)

val notices = Channel<Notice>(Channel.BUFFERED)

fun say(text: String, action: String? = null, run: (suspend () -> Unit)? = null) {
    notices.trySend(Notice(text, action, run))
}

/** Something a person asked for. If it goes wrong they're told, in the same words Finch uses. */
fun doing(block: suspend () -> Unit) {
    Finch.scope.launch {
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: FinchError) {
            say(e.message.orEmpty())
        } catch (e: Exception) {
            say("That didn't work. Try again.")
        }
    }
}

object Act {
    /** Shows being added right now. A long-running show's feed can take a few seconds to read. */
    val joining = mutableStateListOf<String>()

    fun subscribe(feed: String, title: String) = doing {
        if (feed in joining) return@doing
        joining += feed
        val s = try {
            Finch.get<Subscribed>("subscribe", "feed" to feed)
        } finally {
            joining -= feed
        }
        Finch.changed()
        say("Subscribed to ${s.title.ifEmpty { title }}")
    }

    fun unsubscribe(feed: String, title: String) = doing {
        Finch.act("unsubscribe", "feed" to feed)
        say("Unsubscribed from $title", "Undo") { Finch.act("subscribe", "feed" to feed) }
    }

    fun queue(context: Context, e: Episode, add: Boolean = !e.queued) = doing {
        Finch.act(if (add) "enqueue" else "dequeue", "id" to e.id)
        say(if (add) "Added to Up Next" else "Removed from Up Next")
        if (add) follow(context, e)
    }

    fun playNext(context: Context, e: Episode) = doing {
        Finch.act("enqueue", "id" to e.id, "front" to true)
        say("Playing next")
        follow(context, e)
    }

    /** Up Next downloads too, if that's what Settings says. */
    private suspend fun follow(context: Context, e: Episode) {
        if (Finch.settings.value.auto_queue && !e.downloaded && e.downloading == null) Jobs.download(context, listOf(e.id), auto = true)
    }

    fun played(e: Episode, played: Boolean = !e.played) = undoable(if (played) "Marked as played" else "Marked as not played", "mark_played", "id" to e.id, "played" to played)

    fun allPlayed(feed: String, played: Boolean) = undoable(if (played) "Marked all as played" else "Marked all as not played", "mark_all_played", "feed" to feed, "played" to played)

    fun download(context: Context, e: Episode) = doing {
        when {
            e.downloading != null -> Jobs.stop(context, e.id)
            e.downloaded -> {
                Finch.act("download_delete", "id" to e.id)
                say("Download removed", "Download again") { Jobs.download(context, listOf(e.id)) }
            }
            else -> {
                Jobs.download(context, listOf(e.id))
                waitsForWifi(context)
            }
        }
    }

    private fun waitsForWifi(context: Context) {
        if (Finch.settings.value.wifi_only && !onWifi(context)) say("Downloads wait for Wi-Fi", "Use mobile data") { Finch.set("wifi_only" to false); Jobs.followSettings(context) }
    }

    fun autoShow(x: Show, on: Boolean) = doing {
        Finch.setAuto(x.feed, on)
        say(if (on) "New episodes of ${x.title} will download" else "New episodes of ${x.title} won't download on their own")
    }

    // ---- playlists ----

    /** Downloads what a playlist is missing, or stops if that's under way. */
    fun downloadPlaylist(context: Context, p: Playlist) = doing {
        if (p.going.isNotEmpty()) {
            Finch.get<List<String>>("playlist_let_go", "id" to p.id).forEach { Jobs.stop(context, it) }
            Finch.changed()
            say("Stopped downloading ${p.name}")
        } else {
            Jobs.download(context, Finch.get("playlist_download", "id" to p.id))
            waitsForWifi(context)
        }
    }

    fun removePlaylistDownloads(context: Context, p: Playlist) = doing {
        Finch.get<List<String>>("playlist_let_go", "id" to p.id, "files" to true, "playing" to PlaybackService.playing).forEach { Jobs.stop(context, it) }
        Finch.changed()
        say("Downloads removed from ${p.name}")
    }

    suspend fun addTo(context: Context, playlist: String, episodes: List<String>) {
        val r = Finch.get<Added>("playlist_add", "id" to playlist, "episodes" to episodes)
        Finch.changed()
        Jobs.download(context, r.download)
    }

    /** Puts a playlist in this order. Leaving episodes out is how they're removed. */
    fun arrange(p: Playlist, episodes: List<String>, said: String? = null) = doing {
        val before = Finch.act("playlist_set", "id" to p.id, "episodes" to episodes)
        if (said != null) say(said, "Undo") { Finch.act("playlist_set", "id" to p.id, "episodes" to before) }
    }

    fun sortPlaylist(p: Playlist, newestFirst: Boolean) = doing {
        val before = Finch.act("playlist_sort", "id" to p.id, "newest" to newestFirst)
        say(if (newestFirst) "Newest first" else "Oldest first", "Undo") { Finch.act("playlist_set", "id" to p.id, "episodes" to before) }
    }

    fun deletePlaylist(p: Playlist) = doing {
        val was = Finch.act("playlist_delete", "id" to p.id)
        say("Deleted ${p.name}", "Undo") { Finch.act("playlist_restore", "was" to was) }
    }

    fun undoable(what: String, method: String, vararg args: Pair<String, Any?>) = doing {
        val before: JsonElement = Finch.act(method, *args)
        PlayerLink.closeIfDone()
        say(what, "Undo") { Finch.act("restore", "before" to before) }
        Jobs.tidySoon()
    }

    fun favorite(key: String) = doing { Finch.act("favorite", "key" to key) }

    private fun onWifi(context: Context): Boolean {
        val m = context.getSystemService(android.net.ConnectivityManager::class.java)
        return m.getNetworkCapabilities(m.activeNetwork)?.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true
    }
}

/** How far a download is, kept moving while it's on screen: 0 to 1, or below 0 while it waits. */
@Composable
fun rememberDownload(e: Episode): Float? {
    var at by remember(e.id) { mutableStateOf(e.downloading) }
    LaunchedEffect(e.id, e.downloading) {
        at = e.downloading
        while (at != null) {
            delay(600)
            // Gone from the list means it's done or stopped, and the page is about to say which.
            at = runCatching { Finch.get<Map<String, Float>>("download_progress")[e.id] }.getOrNull() ?: break
        }
    }
    return at
}

@Composable
fun rememberSettings(): Settings = Finch.settings.collectAsStateWithLifecycle().value

/** What a screen shows, and whether it's still coming or couldn't be had. */
@Stable
class Loaded<T : Any>(first: T?) {
    var value by mutableStateOf(first)
        internal set
    var problem by mutableStateOf<String?>(null)
        internal set
    var busy by mutableStateOf(false)
        internal set
    internal var tries by mutableIntStateOf(0)

    fun again() {
        tries++
    }
}

/** The last answer for each screen, so going back shows it at once and keeps the place in it. */
private val kept = object : LinkedHashMap<String, Any>(32, 0.75f, true) {
    override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Any>?) = size > 40
}

/**
 * Loads something for a screen. With [watch] it's read again whenever the library changes;
 * without, only once, which suits answers from the internet.
 */
@Composable
fun <T : Any> rememberLoaded(key: String, watch: Boolean = true, fetch: suspend () -> T): Loaded<T> {
    @Suppress("UNCHECKED_CAST")
    val state = remember(key) { Loaded(kept[key] as T?) }
    val revision by Finch.revision.collectAsStateWithLifecycle()
    LaunchedEffect(key, state.tries, if (watch) revision else 0) {
        if (!watch && state.value != null && state.tries == 0) return@LaunchedEffect
        state.busy = true
        try {
            val v = fetch()
            kept[key] = v
            state.value = v
            state.problem = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            state.problem = (e as? FinchError)?.message ?: "Something went wrong."
        }
        state.busy = false
    }
    return state
}
