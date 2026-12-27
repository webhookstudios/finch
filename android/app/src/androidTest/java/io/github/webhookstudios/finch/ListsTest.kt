package io.github.webhookstudios.finch

import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.webhookstudios.finch.core.Added
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Playlist
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.work.Jobs
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Playlists in the car, and downloads that come and go by themselves. */
@RunWith(AndroidJUnit4::class)
class ListsTest : CarSeat() {
    private suspend fun make(name: String, vararg episodes: String): String {
        val id = Finch.act("playlist_new", "name" to name).text
        Finch.get<Added>("playlist_add", "id" to id, "episodes" to episodes.toList())
        return id
    }

    private suspend fun list(id: String) = Finch.get<Playlist>("playlist", "id" to id)

    @After
    fun clear() = runBlocking {
        Finch.get<List<Playlist>>("playlists").forEach { Finch.act("playlist_delete", "id" to it.id) }
        Jobs.stopAll(context)
        Finch.act("download_clear")
        for (id in listOf("dusk", "short", "owls", "monday")) Finch.act("mark_played", "id" to id, "played" to false)
        Finch.act("clear_queue")
        Finch.set("auto_download" to 0, "auto_queue" to false, "wifi_only" to true, "remove_after" to -1, "auto_all" to true)
    }

    @Test
    fun aPlaylistPlaysThroughInTheCar() {
        val id = runBlocking { make("Road trip", "monday", "short", "owls").also { Finch.act("enqueue", "id" to "dusk") } }
        // It comes before the shows, with its episodes in its own order.
        val shows = children("tab/shows")
        assertEquals("Road trip", shows.first().description.title)
        assertEquals(3, shows.size)
        val inside = children(shows.first().mediaId!!)
        assertEquals(listOf("Monday", "A very short one", "Owls"), inside.map { it.description.title })

        // Picked in the middle: when that one ends, the next in the playlist plays, not Up Next.
        car.transportControls.playFromMediaId(inside[1].mediaId, null)
        until("the one that was tapped") { playing && title == "A very short one" }
        until("the next in the playlist", 20) { playing && title == "Owls" }
        assertTrue(episode("short").played)
        assertTrue(episode("dusk").queued)
        // Mark played and go on: the playlist is over, so Up Next takes it from here.
        car.transportControls.sendCustomAction(car.playbackState!!.customActions.first { it.name.startsWith("Mark played") }, null)
        until("Up Next after the playlist") { playing && title == "Finches at dusk" }

        car.transportControls.playFromSearch("my road trip playlist", null)
        until("a playlist by name") { playing && title == "Monday" }
        runBlocking { assertEquals(3, list(id).count) }
    }

    @Test
    fun aPlaylistDownloadsWhole() = runBlocking {
        // The simulated phone may be on mobile data as far as Android is concerned.
        Finch.set("wifi_only" to false)
        val id = make("Flight", "monday", "short")
        val need = Finch.get<List<String>>("playlist_download", "id" to id)
        assertEquals(listOf("monday", "short"), need)
        Jobs.download(context, need)
        wait("both downloaded") { list(id).run { kept && downloaded == 2 } }
        // Added later, it comes too.
        val more = Finch.get<Added>("playlist_add", "id" to id, "episodes" to listOf("owls"))
        assertEquals(listOf("owls"), more.download)
        Jobs.download(context, more.download)
        wait("the third") { list(id).downloaded == 3 }
        // And it plays from the phone.
        assertTrue(Finch.get<io.github.webhookstudios.finch.core.Playable>("resolve", "media" to "ep:owls").uri.startsWith("/"))
    }

    @Test
    fun heardDownloadsGoButNotWhatIsPlaying() = runBlocking {
        Finch.set("wifi_only" to false, "remove_after" to 0)
        Jobs.download(context, listOf("short", "owls"))
        wait("downloaded") { episode2("short").downloaded && episode2("owls").downloaded }
        car.transportControls.playFromMediaId("ep:owls", null)
        until("playing from the phone") { playing && title == "Owls" }
        assertEquals("ep:owls", PlaybackService.playing)
        Finch.act("mark_played", "id" to "owls", "played" to true)
        Finch.act("mark_played", "id" to "short", "played" to true)
        // Undo needs them for a little while.
        Jobs.tidy()
        assertTrue(episode2("short").downloaded)
        delay(21_000)
        Jobs.tidy()
        assertFalse(episode2("short").downloaded)
        assertTrue("the one in the player stays", episode2("owls").downloaded)
        assertTrue(playing)
        car.transportControls.stop()
        car.transportControls.playFromMediaId("ep:monday", null)
        until("something else") { playing && title == "Monday" }
        Jobs.tidy()
        assertFalse("and goes afterwards", episode2("owls").downloaded)
    }

    /** Waiting downloads hear about it when Wi-Fi stops being needed. */
    @Test
    fun waitingDownloadsFollowSettings() = runBlocking {
        Finch.set("auto_charging" to true, "wifi_only" to false)
        shell("dumpsys battery unplug")
        shell("dumpsys battery set status 3")
        try {
            delay(1500)
            Jobs.download(context, listOf("monday"), auto = true)
            delay(3000)
            assertEquals(-2f, episode2("monday").downloading)
            Finch.set("auto_charging" to false)
            Jobs.followSettings(context)
            wait("no longer waiting for a charger") { episode2("monday").downloaded }
        } finally {
            shell("dumpsys battery reset")
            Finch.set("auto_charging" to false)
        }
    }

    /** The one left partway most recently, and only that one. */
    @Test
    fun aShowOffersToResume() = runBlocking {
        suspend fun offered() = Finch.get<Show>("show", "feed" to "${TestRunner.SITE}/birds").resume
        for (id in listOf("dusk", "owls")) Finch.act("mark_played", "id" to id, "played" to true)
        assertEquals(null, offered())
        for ((id, name) in listOf("dusk" to "Finches at dusk", "owls" to "Owls")) {
            car.transportControls.playFromMediaId("ep:$id", null)
            until("$name plays") { playing && title == name }
            car.transportControls.seekTo(60_000)
            until("a minute in") { at >= 60_000 }
            car.transportControls.pause()
            wait("its place") { episode2(id).pos >= 60 }
            assertEquals(id, offered())
        }
        Finch.act("mark_played", "id" to "owls", "played" to true)
        assertEquals("dusk", offered())
    }

    private suspend fun episode2(id: String) = Finch.get<Episode>("episode", "id" to id)

    private suspend fun wait(what: String, seconds: Int = 25, check: suspend () -> Boolean) {
        repeat(seconds * 5) {
            if (check()) return
            delay(200)
        }
        throw AssertionError("$what never happened")
    }

    private fun shell(command: String) = test.uiAutomation.executeShellCommand(command).let { android.os.ParcelFileDescriptor.AutoCloseInputStream(it).use { s -> s.readBytes() } }
}
