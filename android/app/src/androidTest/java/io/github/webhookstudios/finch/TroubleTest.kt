package io.github.webhookstudios.finch

import android.media.session.MediaController
import android.media.session.PlaybackState
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.play.PlaybackService
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** The bad days: tunnels, dead stations, long pauses, and falling asleep. */
@RunWith(AndroidJUnit4::class)
class TroubleTest : CarSeat() {
    private fun tunes() = synchronized(TestServer.asked) { TestServer.asked.count { it.startsWith("/radio") } }

    @Test
    fun radioComesBackAfterATunnel() {
        car.transportControls.playFromMediaId("st:river", null)
        until("radio") { playing && title == "Blue Finch" }
        TestServer.tunnel = true
        try {
            until("running dry", 15) { state == PlaybackState.STATE_BUFFERING }
            val end = System.currentTimeMillis() + 9000
            while (System.currentTimeMillis() < end) {
                assertTrue("no error while it tries again, but $state", state == PlaybackState.STATE_BUFFERING)
                Thread.sleep(40)
            }
        } finally {
            TestServer.tunnel = false
        }
        until("back on its own", 20) { playing }
    }

    @Test
    fun aDeadStationSaysSo() {
        car.transportControls.playFromMediaId("st:gone", null)
        until("a reason") { state == PlaybackState.STATE_ERROR }
        assertEquals("The server didn't have it. It may have moved.", car.playbackState!!.errorMessage)
        car.transportControls.playFromMediaId("st:unreachable", null)
        until("a reason, soon") { state == PlaybackState.STATE_ERROR && "reach" in car.playbackState!!.errorMessage }
        // And the next choice plays as usual.
        car.transportControls.playFromMediaId("st:harbor", null)
        until("another station") { playing && title == "Low Tide" }
    }

    @Test
    fun aLongPauseRejoinsTheRadioLive() {
        val before = tunes()
        car.transportControls.playFromMediaId("st:river", null)
        until("radio") { playing && title == "Blue Finch" }
        assertEquals("one connection", before + 1, tunes())
        car.transportControls.pause()
        until("paused") { state == PlaybackState.STATE_PAUSED }
        car.transportControls.play()
        until("a short pause just goes on") { playing }
        assertEquals(before + 1, tunes())
        car.transportControls.pause()
        Thread.sleep(10_500)
        car.transportControls.play()
        until("playing again") { playing }
        assertEquals("joined again", before + 2, tunes())
    }

    @Test
    fun sleepAtTheEndOfAnEpisode() {
        runBlocking { Finch.act("enqueue", "id" to "owls") }
        car.transportControls.playFromMediaId("ep:short", null)
        until("playing") { playing && title == "A very short one" }
        car.transportControls.sendCustomAction(PlaybackService.SLEEP, Bundle().apply { putInt(PlaybackService.VALUE, PlaybackService.AT_END) })
        until("stopping") { !playing && title != "A very short one" }
        Thread.sleep(1500)
        assertFalse("nothing else starts", playing)
        assertTrue("it's still next", episode("owls").queued)
        runBlocking { Finch.act("clear_queue") }
    }

    @Test
    fun sleepTimer() {
        car.transportControls.playFromMediaId("st:river", null)
        until("radio") { playing }
        val from = System.currentTimeMillis()
        car.transportControls.sendCustomAction(PlaybackService.SLEEP, Bundle().apply { putInt(PlaybackService.VALUE, 1) })
        Thread.sleep(45_000)
        assertTrue("still going", playing)
        until("falling silent", 25) { state == PlaybackState.STATE_PAUSED }
        assertTrue("after about a minute", System.currentTimeMillis() - from in 56_000..66_000)
    }

    @Test
    fun voiceThatFindsNothingSaysSo() {
        // It's a passing notice, so listen for it as a car does.
        val said = java.util.Collections.synchronizedList(mutableListOf<String>())
        val ear = object : MediaController.Callback() {
            override fun onPlaybackStateChanged(s: PlaybackState?) {
                s?.errorMessage?.let { said += it.toString() }
            }
        }
        car.registerCallback(ear, Handler(Looper.getMainLooper()))
        car.transportControls.playFromSearch("qxzvkjw wqjjzx", null)
        until("a reason", 25) { said.any { "couldn't find" in it } }
        car.unregisterCallback(ear)
    }
}
