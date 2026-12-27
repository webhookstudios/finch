package io.github.webhookstudios.finch

import android.content.ComponentName
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.browse.MediaBrowser
import android.media.session.MediaController
import android.media.session.PlaybackState
import android.os.Bundle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.play.PlaybackService
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** An ordinary drive. */
@RunWith(AndroidJUnit4::class)
class CarTest : CarSeat() {
    @Test
    fun tabsListsAndPictures() {
        val tabs = children(browser.root)
        assertEquals(listOf("Listen", "Shows", "Radio", "Downloads"), tabs.map { it.description.title })
        tabs.forEach { assertNotNull("tab icon", BitmapOrVector.open(context, it.description.iconUri!!)) }

        val listen = children(tabs[0].mediaId!!)
        assertTrue(listen.any { it.description.title == "Finches at dusk" && it.isPlayable })
        assertTrue(listen.all { it.description.extras?.getString("android.media.browse.CONTENT_STYLE_GROUP_TITLE_HINT") != null })

        val shows = children(tabs[1].mediaId!!)
        assertEquals(setOf("The Bird Hour", "Morning News Daily"), shows.map { it.description.title }.toSet())
        val inside = children(shows.first { it.description.title == "The Bird Hour" }.mediaId!!)
        assertEquals(3, inside.size)

        val stations = children(tabs[2].mediaId!!)
        assertEquals(listOf("Jazz River", "Closed Station", "Silent Station", "Harbor Radio"), stations.map { it.description.title })

        // A real cover, and a drawn tile for a station with no logo.
        for (item in listOf(shows.first { it.description.title == "The Bird Hour" }, stations[0])) {
            val picture = context.contentResolver.openInputStream(item.description.iconUri!!)!!.use { BitmapFactory.decodeStream(it) }
            assertEquals(512, picture.width)
            // The show's own cover is plain orange.
            val red = android.graphics.Color.red(picture.getPixel(20, 20))
            assertEquals(item !== stations[0], red > 195)
        }
        assertTrue(TestServer.asked.any { it.startsWith("/cover.png") })
    }

    @Test
    fun playsSkipsAndRemembersThePlace() {
        runBlocking { Finch.act("mark_played", "id" to "dusk", "played" to false) }
        car.transportControls.playFromMediaId("ep:dusk", null)
        until("playing") { playing && title == "Finches at dusk" }
        val names = car.playbackState!!.customActions.map { it.name.toString() }
        assertTrue("$names", names.any { it.startsWith("Back 15") } && names.any { it.startsWith("Forward 30") } && names.any { it.startsWith("Speed") })

        // The steering wheel's next button skips ahead.
        car.transportControls.skipToNext()
        until("skip ahead") { at in 30_000..34_000 }
        car.transportControls.skipToPrevious()
        until("skip back") { at in 14_000..19_500 }
        car.transportControls.seekTo(90_000)
        until("seek") { at >= 90_000 }

        val speed = car.playbackState!!.customActions.first { it.name.startsWith("Speed") }
        car.transportControls.sendCustomAction(speed, null)
        until("faster") { car.playbackState!!.playbackSpeed == 1.2f && trueSpeed == 1.2f }
        car.transportControls.pause()
        until("paused") { car.playbackState?.state == PlaybackState.STATE_PAUSED }
        until("place kept") { episode("dusk").pos >= 90 }

        // Something else, then back again: it picks up where it was.
        car.transportControls.playFromMediaId("st:river", null)
        until("radio") { playing && car.metadata?.description?.title != "Finches at dusk" }
        // Live radio has no timeline, so its state always says 0. The real speed comes beside it.
        until("ordinary speed") { playing && trueSpeed == 1f }
        car.transportControls.playFromMediaId("ep:dusk", null)
        until("back") { playing && title == "Finches at dusk" && at >= 90_000 }
        runBlocking { Finch.set("speed" to 1f) }
        assertEquals("Finches at dusk", children("tab/listen").first().description.title)
    }

    private val trueSpeed get() = car.playbackState?.extras?.getFloat("EXO_SPEED")

    @Test
    fun anEpisodeEndsAndTheNextBegins() {
        runBlocking { Finch.act("enqueue", "id" to "owls") }
        car.transportControls.playFromMediaId("ep:short", null)
        until("the next one", 20) { playing && title == "Owls" }
        assertTrue(episode("short").played)
        assertEquals(false, episode("owls").queued)
    }

    @Test
    fun answersToVoice() {
        car.transportControls.playFromSearch("morning news", null)
        until("a show by name") { playing && title == "Monday" }
        car.transportControls.playFromSearch("harbor radio", null)
        until("a station, then its song") { playing && title == "Low Tide" }
        assertEquals("Harbor Radio", car.metadata!!.getString(MediaMetadata.METADATA_KEY_ARTIST))
        car.transportControls.skipToNext()
        until("the next station") { playing && title == "Blue Finch" }
        val heart = car.playbackState!!.customActions.first { it.name.contains("favorites") }
        assertEquals("Remove from favorites", heart.name)
        // "Play something on Finch" picks up the last thing.
        car.transportControls.pause()
        car.transportControls.playFromSearch("", null)
        until("the last thing") { playing && title == "Blue Finch" }
    }
}

object BitmapOrVector {
    fun open(context: android.content.Context, uri: android.net.Uri): android.graphics.drawable.Drawable? {
        val id = context.resources.getIdentifier(uri.lastPathSegment, "drawable", uri.authority)
        return if (id == 0) null else context.getDrawable(id)
    }
}
