package io.github.webhookstudios.finch.play

import androidx.media3.common.ForwardingSimpleBasePlayer
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.webhookstudios.finch.core.Finch

/**
 * The player as the rest of the phone and the car see it. Skips use the lengths from
 * Settings, and next/previous (steering wheel, headphones) do what makes sense: skip within
 * an episode, or change station on the radio.
 */
class FinchPlayer(private val inner: Player, private val step: (Int) -> Unit) : ForwardingSimpleBasePlayer(inner) {
    /** The connection dropped and it's being tried again. Everything outside sees it as loading. */
    var reconnecting = false
        set(value) {
            if (field == value) return
            field = value
            invalidateState()
        }

    private val onRadio get() = inner.currentMediaItem?.mediaId?.startsWith("st:") == true

    /** Settings changed: tell listeners about the new skip lengths. */
    fun refresh() = invalidateState()

    override fun getState(): State {
        val s = super.getState()
        val playing = inner.currentMediaItem != null
        val commands = s.availableCommands.buildUpon()
            .addIf(Player.COMMAND_SEEK_TO_NEXT, playing)
            .addIf(Player.COMMAND_SEEK_TO_PREVIOUS, playing)
            .build()
        val set = Finch.settings.value
        val out = s.buildUpon()
        if (reconnecting) out.setPlayerError(null).setPlaybackState(Player.STATE_BUFFERING)
        else s.playerError?.let { error ->
            when {
                // Paused after trouble: pressing play tries again, so there's nothing to report.
                !s.playWhenReady -> out.setPlayerError(null)
                else -> out.setPlayerError(PlaybackException(trouble(error.errorCode), error, error.errorCode))
            }
        }
        return out
            .setAvailableCommands(commands)
            .setSeekBackIncrementMs(set.skip_back * 1000L)
            .setSeekForwardIncrementMs(set.skip_forward * 1000L)
            .build()
    }

    private fun by(seconds: Int) {
        val end = inner.duration.takeIf { it > 0 } ?: Long.MAX_VALUE
        inner.seekTo((inner.currentPosition + seconds * 1000L).coerceIn(0, end))
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        val set = Finch.settings.value
        when (seekCommand) {
            Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> if (onRadio) step(1) else by(set.skip_forward)
            Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> if (onRadio) step(-1) else by(-set.skip_back)
            Player.COMMAND_SEEK_FORWARD -> by(set.skip_forward)
            Player.COMMAND_SEEK_BACK -> by(-set.skip_back)
            else -> return super.handleSeek(mediaItemIndex, positionMs, seekCommand)
        }
        return Futures.immediateVoidFuture()
    }
}
