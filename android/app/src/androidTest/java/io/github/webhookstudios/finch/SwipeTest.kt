package io.github.webhookstudios.finch

import android.app.Activity
import android.content.Intent
import android.graphics.Rect
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.ui.MainActivity
import io.github.webhookstudios.finch.ui.PlayerLink
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The player bar under a real finger, which is still moving when it lifts: its last moves and the
 * lift arrive together, many to a frame.
 */
@RunWith(AndroidJUnit4::class)
class SwipeTest : CarSeat() {
    private lateinit var screen: Activity
    private val shown get() = PlayerLink.now.value.media

    @Before
    fun open() {
        screen = test.startActivitySync(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    @After
    fun close() {
        test.runOnMainSync { screen.finish() }
        runBlocking { Finch.act("mark_played", "id" to "owls", "played" to false) }
    }

    /** The bar's own contents, which move with the finger. */
    private fun bar(): Rect? {
        fun find(n: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
            if (n == null) return null
            if (n.actionList.any { it.label == "Open player" }) return n
            return (0 until n.childCount).firstNotNullOfOrNull { find(n.getChild(it)) }
        }
        return find(test.uiAutomation.rootInActiveWindow)?.let { Rect().apply(it::getBoundsInScreen) }
    }

    private fun swipe(from: Float, to: Float, y: Float, steps: Int, every: Long, rest: Long) {
        val down = SystemClock.uptimeMillis()
        fun send(action: Int, x: Float) {
            val e = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, x, y, 0)
            e.source = InputDevice.SOURCE_TOUCHSCREEN
            test.uiAutomation.injectInputEvent(e, false)
            e.recycle()
        }
        send(MotionEvent.ACTION_DOWN, from)
        for (i in 1..steps) {
            SystemClock.sleep(every)
            send(MotionEvent.ACTION_MOVE, from + (to - from) * i / steps)
        }
        SystemClock.sleep(rest)
        send(MotionEvent.ACTION_UP, to)
    }

    @Test
    fun aLongSwipeRemovesHoweverItEnds() {
        var tries = 0
        for (steps in listOf(12, 40, 90)) for (rest in listOf(0L, 3L, 60L)) for (paused in listOf(false, true)) {
            car.transportControls.playFromMediaId("ep:owls", null)
            until("it shows") { shown == "ep:owls" && playing }
            if (paused) {
                car.transportControls.pause()
                until("a pause") { !PlayerLink.now.value.wantsToPlay }
            }
            until("the bar at rest") { bar()?.left == 0 }
            SystemClock.sleep(400)
            val b = bar()!!
            // Not from the very edge: a swipe from there is Android's own Back.
            swipe(b.width() * 0.88f, b.width() * 0.08f, b.exactCenterY(), steps, 4, rest)
            until("swipe ${++tries} ($steps moves, $rest ms rest, paused $paused) removes it", 3) { shown.isEmpty() }
            // The car's next request comes by another way than the app's, and mustn't overtake it.
            until("silence") { !playing && io.github.webhookstudios.finch.play.PlaybackService.playing.isEmpty() }
            SystemClock.sleep(300)
        }
    }

    @Test
    fun aShortPullAlwaysSpringsBack() {
        car.transportControls.playFromMediaId("ep:owls", null)
        until("it shows") { shown == "ep:owls" && playing }
        until("the bar at rest") { bar()?.left == 0 }
        SystemClock.sleep(400)
        val b = bar()!!
        for (steps in listOf(5, 15, 50)) for (rest in listOf(0L, 3L)) {
            swipe(b.width() * 0.8f, b.width() * 0.5f, b.exactCenterY(), steps, 4, rest)
            SystemClock.sleep(900)
            assertEquals("$steps moves, $rest ms rest", 0, bar()?.left)
            assertEquals("ep:owls", shown)
        }
    }
}
