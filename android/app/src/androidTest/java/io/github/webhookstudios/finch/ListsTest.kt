package io.github.webhookstudios.finch

import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.webhookstudios.finch.core.Added
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Playlist
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.ui.Act
import io.github.webhookstudios.finch.ui.PlayerLink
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

    /** The car's Downloads tab: a tile for each show, like on the phone, then only what's downloaded of it. */
    @Test
    fun downloadsAreTilesInTheCar() = runBlocking {
        Finch.set("wifi_only" to false)
        try {
            assertEquals(0, children("tab/downloads").size)
            Jobs.download(context, listOf("monday", "short", "owls"))
            wait("downloaded") { listOf("monday", "short", "owls").all { episode2(it).downloaded } }

            Finch.set("show_sort" to "az")
            val tiles = children("tab/downloads")
            assertEquals(listOf("Morning News Daily", "The Bird Hour"), tiles.map { it.description.title })
            assertEquals(listOf("1 episode", "2 episodes"), tiles.map { it.description.subtitle })
            assertTrue(tiles.all { it.isBrowsable && !it.isPlayable && it.description.iconUri != null })
            // A grid, as the Shows tab is.
            val grid = "android.media.browse.CONTENT_STYLE_BROWSABLE_HINT"
            val tabs = children(browser.root).associateBy { it.mediaId }
            assertEquals(2, tabs["tab/downloads"]!!.description.extras!!.getInt(grid))
            // In the order chosen on the phone.
            Finch.set("show_sort" to "za")
            assertEquals(listOf("The Bird Hour", "Morning News Daily"), children("tab/downloads").map { it.description.title })

            // The third episode of this show isn't on the phone, so it isn't here.
            val inside = children(tiles[1].mediaId!!)
            assertEquals(setOf("A very short one", "Owls"), inside.map { it.description.title }.toSet())
            car.transportControls.playFromMediaId(inside.first { it.description.title == "Owls" }.mediaId, null)
            until("a download from its tile") { playing && title == "Owls" }

            Finch.act("download_delete", "id" to "monday")
            assertEquals(listOf("The Bird Hour"), children("tab/downloads").map { it.description.title })
        } finally {
            Finch.set("show_sort" to "az")
        }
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

    /** What's done leaves the player, and doesn't come back when Finch is opened again. */
    @Test
    fun aFinishedEpisodeLeavesThePlayer() = runBlocking {
        val shown = { PlayerLink.now.value.media }
        val open = suspend { test.runOnMainSync { PlayerLink.connect(context) }; PlayerLink.offerLastWhenReady() }
        val leave = { test.runOnMainSync { PlayerLink.disconnect() } }
        Finch.act("clear_queue")
        try {
            // It ends while Finch is on the screen.
            open()
            car.transportControls.playFromMediaId("ep:short", null)
            until("it shows") { shown() == "ep:short" && playing }
            until("an empty player", 20) { shown() == "" }
            assertTrue(episode2("short").played)
            leave(); open(); delay(1500)
            assertEquals("", shown())

            // It ends while Finch is out of sight.
            car.transportControls.playFromMediaId("ep:short", null)
            until("it shows again") { shown() == "ep:short" && playing }
            leave()
            wait("the end") { episode2("short").played && !playing }
            delay(500)
            assertEquals("ep:short", shown())
            open()
            until("an empty player on return") { shown() == "" }
            delay(1000)
            assertEquals("", shown())

            // One left partway still waits there, until it's marked as played.
            car.transportControls.playFromMediaId("ep:owls", null)
            until("owls") { shown() == "ep:owls" && playing }
            car.transportControls.pause()
            until("a pause") { !PlayerLink.now.value.wantsToPlay }
            leave(); open(); delay(1000)
            assertEquals("ep:owls", shown())
            Act.played(episode2("owls"), true)
            until("an empty player once marked") { shown() == "" }

            // One taken out by hand doesn't come back either.
            car.transportControls.playFromMediaId("ep:dusk", null)
            until("dusk") { shown() == "ep:dusk" && playing }
            test.runOnMainSync { PlayerLink.dismiss() }
            until("an empty player once dismissed") { shown() == "" }
            wait("nothing left off") { Finch.ask("last").toString() == "null" }
        } finally {
            leave()
        }
    }

    /** Left with ten seconds or less to go, it's done, going by how long the audio really is. */
    @Test
    fun leftAtTheEndCountsAsDone() = runBlocking {
        fun play(id: String, name: String, to: Long) {
            car.transportControls.playFromMediaId("ep:$id", null)
            until("$name plays") { playing && title == name }
            Thread.sleep(500)
            car.transportControls.seekTo(to)
            until("$name at $to") { playing && at >= to }
        }
        Finch.act("clear_queue")
        // Its feed says 100 seconds, but there are 200.
        play("monday", "Monday", 120_000)
        car.transportControls.pause()
        wait("its place and its real length") { episode2("monday").run { pos >= 120 && duration == 200L } }
        assertFalse(episode2("monday").played)
        assertTrue(episode2("monday").left in 70..80)
        // Paused close to the end.
        play("monday", "Monday", 192_000)
        car.transportControls.pause()
        wait("paused at the end") { episode2("monday").played }

        // Left for something else: with too much to go, then with little.
        play("owls", "Owls", 180_000)
        play("dusk", "Finches at dusk", 10_000)
        delay(1000)
        assertFalse(episode2("owls").played)
        play("owls", "Owls", 191_500)
        car.transportControls.playFromMediaId("ep:dusk", null)
        wait("left at the end") { episode2("owls").played }

        // Taken out of the player.
        play("dusk", "Finches at dusk", 191_500)
        car.transportControls.stop()
        wait("stopped at the end") { episode2("dusk").played }
    }

    /** Files that stop short of what they claim to be: they're over, and don't begin again. */
    @Test
    fun aFileThatStopsShortIsOver() = runBlocking {
        Finch.act("clear_queue")
        Finch.act("enqueue", "id" to "dusk")
        TestServer.cut = true
        try {
            car.transportControls.playFromMediaId("ep:owls", null)
            until("owls") { playing && title == "Owls" }
            car.transportControls.seekTo(152_000)
            until("near the end") { playing && at >= 152_000 }
            // Up Next takes over.
            until("the next one", 40) { playing && title == "Finches at dusk" }
            assertTrue(episode2("owls").played)
            car.transportControls.seekTo(152_000)
            until("near its end") { playing && at >= 152_000 }
            // And with nothing next, the player empties.
            until("an empty player", 40) { PlaybackService.playing.isEmpty() }
            assertTrue(episode2("dusk").played)
            delay(3000)
            assertEquals("", PlaybackService.playing)
            assertFalse(playing)
            assertFalse("no error is left behind", state == android.media.session.PlaybackState.STATE_ERROR)
        } finally {
            TestServer.cut = false
        }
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
