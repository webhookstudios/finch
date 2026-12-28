package io.github.webhookstudios.finch.ui

import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.core.os.bundleOf
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.MoreExecutors
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.play.trouble
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext

data class Now(
    val media: String = "",
    val title: String = "",
    val artist: String = "",
    val station: String = "",
    val wantsToPlay: Boolean = false,
    val playing: Boolean = false,
    val loading: Boolean = false,
    val speed: Float = 1f,
    val duration: Long = 0,
    val problem: String? = null,
    val sleepAt: Long = 0,
    val sleepEnd: Boolean = false,
) {
    val active get() = media.isNotEmpty()
    val live get() = media.startsWith("st:")
    /** The name of the current song, when the station says. */
    val song get() = title.takeIf { live && it.isNotEmpty() && it != station }
}

/** The screens' connection to the playback service. */
object PlayerLink {
    private val _now = MutableStateFlow(Now())
    val now: StateFlow<Now> = _now

    private var future: ListenableFuture<MediaController>? = null
    private var player: MediaController? = null
    private var whenReady: ((MediaController) -> Unit)? = null

    /** The person closed the player, so it stays away until they play something. */
    @Volatile private var closed = false

    fun connect(context: Context) {
        if (future != null) return
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val f = MediaController.Builder(context, token)
            .setListener(object : MediaController.Listener {
                override fun onExtrasChanged(controller: MediaController, extras: Bundle) = read(controller)
                override fun onError(controller: MediaController, error: SessionError) {
                    if (!error.extras.getBoolean(PlaybackService.AGAIN)) say(error.message)
                }
            })
            .buildAsync()
        future = f
        f.addListener({
            val c = runCatching { f.get() }.getOrNull() ?: return@addListener
            player = c
            c.addListener(object : Player.Listener {
                override fun onEvents(p: Player, events: Player.Events) = read(c)
            })
            // Coming back to a paused episode, keep showing it until it's loaded again.
            if (c.mediaItemCount > 0 || !_now.value.active) read(c)
            whenReady?.invoke(c)
            whenReady = null
        }, MoreExecutors.directExecutor())
    }

    fun disconnect() {
        future?.let(MediaController::releaseFuture)
        future = null
        player = null
    }

    private fun read(c: MediaController) {
        val m = c.mediaMetadata
        val extras = c.sessionExtras
        _now.value = Now(
            media = c.currentMediaItem?.mediaId.orEmpty(),
            title = m.title?.toString().orEmpty(),
            artist = m.artist?.toString().orEmpty(),
            station = m.station?.toString().orEmpty(),
            wantsToPlay = c.playWhenReady && c.playbackState != Player.STATE_IDLE && c.playbackState != Player.STATE_ENDED,
            playing = c.isPlaying,
            loading = c.playWhenReady && c.playbackState == Player.STATE_BUFFERING,
            speed = c.playbackParameters.speed,
            duration = c.duration.coerceAtLeast(0),
            problem = c.playerError?.let { trouble(it.errorCode) },
            sleepAt = extras.getLong(PlaybackService.SLEEP_AT),
            sleepEnd = extras.getBoolean(PlaybackService.SLEEP_END),
        )
    }

    private fun use(block: (MediaController) -> Unit) {
        val c = player
        if (c != null) block(c) else whenReady = block
    }

    fun play(media: String, at: Long? = null) = use {
        closed = false
        if (it.currentMediaItem?.mediaId == media && it.playerError == null) {
            if (at != null) it.seekTo(at)
            it.play()
        } else {
            val item = MediaItem.Builder().setMediaId(media).build()
            it.setMediaItem(item)
            it.prepare()
            it.play()
            if (at != null) seekOnceReady(it, media, at)
        }
    }

    /** Plays what someone asked for in words. */
    fun search(words: String) = use {
        closed = false
        it.setMediaItem(MediaItem.Builder().setRequestMetadata(MediaItem.RequestMetadata.Builder().setSearchQuery(words).build()).build())
        it.prepare()
        it.play()
    }

    private fun seekOnceReady(c: MediaController, media: String, at: Long) {
        c.addListener(object : Player.Listener {
            override fun onEvents(p: Player, events: Player.Events) {
                if (p.currentMediaItem?.mediaId == media && p.playbackState == Player.STATE_READY) {
                    c.removeListener(this)
                    p.seekTo(at)
                }
            }
        })
    }

    fun toggle() = use {
        if (it.playerError != null || it.playbackState == Player.STATE_IDLE) it.prepare()
        if (it.playWhenReady && it.playbackState != Player.STATE_ENDED && it.playerError == null) it.pause() else it.play()
    }

    fun back() = use { it.seekBack() }
    fun forward() = use { it.seekForward() }
    fun next() = use { it.seekToNext() }
    fun previous() = use { it.seekToPrevious() }
    fun seek(ms: Long) = use { it.seekTo(ms) }
    fun position() = player?.currentPosition ?: 0L

    private fun send(what: String, args: Bundle = Bundle.EMPTY) = use { it.sendCustomCommand(SessionCommand(what, Bundle.EMPTY), args) }
    fun speed(x: Float) = send(PlaybackService.SPEED, bundleOf(PlaybackService.VALUE to x))
    fun sleep(minutes: Int) = send(PlaybackService.SLEEP, bundleOf(PlaybackService.VALUE to minutes))
    fun favorite() = send(PlaybackService.FAVORITE)
    fun done() = send(PlaybackService.DONE)
    fun stop() = use {
        closed = true
        it.stop()
        it.clearMediaItems()
        doing { Finch.act("leave_off", "media" to "") }
    }

    /** Swiped away. Undo puts it back, paused where it was. */
    fun dismiss() {
        val media = _now.value.media
        if (media.isEmpty()) return
        stop()
        say("Removed from the player", "Undo") {
            Finch.act("leave_off", "media" to media)
            withContext(Dispatchers.Main) {
                closed = false
                use { if (it.mediaItemCount == 0) it.setMediaItem(MediaItem.Builder().setMediaId(media).build()) }
            }
        }
    }

    /** Marked as played while it sat paused in the player: it's done, so the player goes. One that's playing goes on. */
    suspend fun closeIfDone() {
        fun paused() = _now.value.takeIf { it.media.startsWith("ep:") && !it.wantsToPlay }?.media
        val media = paused() ?: return
        val done = runCatching { Finch.get<io.github.webhookstudios.finch.core.Episode>("episode", "id" to media.removePrefix("ep:")) }.getOrNull()?.played == true
        withContext(Dispatchers.Main) { if (done && paused() == media) stop() }
    }

    /** Picks up where things were left the last time, without starting to play. */
    suspend fun offerLastWhenReady() {
        val last = if (closed) null else runCatching { Finch.get<io.github.webhookstudios.finch.core.Playable>("last") }.getOrNull()
        withContext(Dispatchers.Main) {
            if (last == null) {
                // It may have ended while Finch was out of sight, so show what's there now, if anything.
                if (player != null || whenReady == null) use(::read)
                return@withContext
            }
            // Something chosen in the meantime wins.
            if (player != null || whenReady == null) use { if (it.mediaItemCount == 0) it.setMediaItem(MediaItem.Builder().setMediaId(last.media).build()) }
        }
    }
}

@Composable
fun rememberNow(): State<Now> = PlayerLink.now.collectAsStateWithLifecycle()

/** Where playback is, in milliseconds, updated while it plays. */
@Composable
fun rememberPosition(): State<Long> {
    val now by rememberNow()
    val at = remember { mutableLongStateOf(PlayerLink.position()) }
    LaunchedEffect(now.media, now.playing, now.duration) {
        do {
            at.longValue = PlayerLink.position()
            delay(250)
        } while (true)
    }
    return at
}
