package io.github.webhookstudios.finch

import android.content.ComponentName
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.browse.MediaBrowser
import android.media.session.MediaController
import android.media.session.PlaybackState
import android.os.Bundle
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

/** Uses Finch the way Android Auto does: through Android's own media browser and controls. */
abstract class CarSeat {
    protected val test = InstrumentationRegistry.getInstrumentation()
    protected val context = test.targetContext
    protected lateinit var browser: MediaBrowser
    protected lateinit var car: MediaController

    @Before
    fun connect() {
        val done = CountDownLatch(1)
        test.runOnMainSync {
            browser = MediaBrowser(context, ComponentName(context, PlaybackService::class.java), object : MediaBrowser.ConnectionCallback() {
                override fun onConnected() = done.countDown()
            }, null)
            browser.connect()
        }
        assertTrue("connects", done.await(10, TimeUnit.SECONDS))
        car = MediaController(context, browser.sessionToken)
    }

    @After
    fun leave() {
        car.transportControls.stop()
        test.runOnMainSync { browser.disconnect() }
    }

    protected fun children(id: String): List<MediaBrowser.MediaItem> {
        val done = CountDownLatch(1)
        var got = emptyList<MediaBrowser.MediaItem>()
        val back = object : MediaBrowser.SubscriptionCallback() {
            override fun onChildrenLoaded(parent: String, list: MutableList<MediaBrowser.MediaItem>) {
                got = list
                done.countDown()
            }

            override fun onChildrenLoaded(parent: String, list: MutableList<MediaBrowser.MediaItem>, options: Bundle) = onChildrenLoaded(parent, list)
        }
        test.runOnMainSync { browser.subscribe(id, back) }
        assertTrue("$id answers", done.await(10, TimeUnit.SECONDS))
        test.runOnMainSync { browser.unsubscribe(id, back) }
        return got
    }

    protected fun until(what: String, seconds: Int = 12, check: () -> Boolean) {
        val end = System.currentTimeMillis() + seconds * 1000
        while (System.currentTimeMillis() < end) {
            if (check()) return
            Thread.sleep(50)
        }
        throw AssertionError("$what never happened. ${car.playbackState} ${car.metadata?.description}")
    }

    protected val title get() = car.metadata?.getString(MediaMetadata.METADATA_KEY_TITLE)
    protected val state get() = car.playbackState?.state
    protected val playing get() = state == PlaybackState.STATE_PLAYING
    protected val at: Long
        get() {
            val s = car.playbackState ?: return 0
            return if (s.state == PlaybackState.STATE_PLAYING) s.position + ((android.os.SystemClock.elapsedRealtime() - s.lastPositionUpdateTime) * s.playbackSpeed).toLong() else s.position
        }

    protected fun episode(id: String) = runBlocking { Finch.get<Episode>("episode", "id" to id) }
}
