package io.github.webhookstudios.finch.play

import android.app.PendingIntent
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import androidx.core.os.bundleOf
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Metadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.metadata.icy.IcyInfo
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.ListenableFuture
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.FinchError
import io.github.webhookstudios.finch.core.Playable
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.guava.future
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Plays episodes and stations, whether or not Finch is on screen, and answers everything that
 * can control it: the app, the lock screen, headphones, watches, voice and Android Auto.
 */
class PlaybackService : MediaLibraryService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var exo: ExoPlayer
    private lateinit var player: FinchPlayer
    private lateinit var session: MediaLibrarySession

    private var noted = ""
    private var length = 0L
    private var retries = 0
    private var retry: Job? = null
    private var pausedAt = 0L
    private var leftAt: Pair<String, Long>? = null
    private lateinit var network: ConnectivityManager
    private val online = MutableStateFlow(false)
    private val watchNetwork = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(n: Network) {
            online.value = true
        }

        override fun onLost(n: Network) {
            online.value = false
        }
    }
    private var sleep: Job? = null
    private var sleepAtEnd = false
    private val searches = mutableMapOf<String, List<MediaItem>>()

    private val media get() = exo.currentMediaItem?.mediaId.orEmpty()
    private val episode get() = media.takeIf { it.startsWith("ep:") }?.removePrefix("ep:")

    override fun onCreate() {
        super.onCreate()
        network = getSystemService(ConnectivityManager::class.java)
        online.value = network.activeNetwork != null
        network.registerDefaultNetworkCallback(watchNetwork)
        val http = DefaultHttpDataSource.Factory()
            .setUserAgent(ArtProvider.USER_AGENT)
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(15_000)
            .setReadTimeoutMs(20_000)
        exo = ExoPlayer.Builder(this)
            .setMediaSourceFactory(DefaultMediaSourceFactory(DefaultDataSource.Factory(this, http)))
            .setAudioAttributes(sound(talk = true), true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        exo.addListener(Watcher())
        player = FinchPlayer(exo, ::changeStation)

        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).putExtra(MainActivity.PLAYING, true),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaLibrarySession.Builder(this, player, Answers()).setSessionActivity(open).build()
        setMediaNotificationProvider(DefaultMediaNotificationProvider(this).apply { setSmallIcon(R.drawable.ic_finch) })
        buttons()

        scope.launch {
            while (true) {
                delay(5000)
                if (exo.isPlaying) keepPlace(left = false)
            }
        }
        scope.launch {
            Finch.settings.drop(1).collect {
                player.refresh()
                buttons()
            }
        }
        scope.launch {
            Finch.revision.drop(1).collect {
                CarLibrary.TABS.forEach { tab -> session.connectedControllers.forEach { c -> session.notifyChildrenChanged(c, tab, Int.MAX_VALUE, null) } }
            }
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo) = session

    /** Swiped away from recent apps: keep playing if it is playing, otherwise go. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (!exo.playWhenReady || exo.mediaItemCount == 0) {
            keepPlace()
            stopSelf()
        }
    }

    override fun onDestroy() {
        network.unregisterNetworkCallback(watchNetwork)
        keepPlace()
        playing = ""
        Finch.scope.launch { runCatching { Finch.ask("save") } }
        scope.cancel()
        session.release()
        player.release()
        super.onDestroy()
    }

    // ---- playing ---------------------------------------------------------------------------

    /** Talk pauses when a navigation voice speaks over it; music only turns down. */
    private fun sound(talk: Boolean) = AudioAttributes.Builder()
        .setUsage(C.USAGE_MEDIA)
        .setContentType(if (talk) C.AUDIO_CONTENT_TYPE_SPEECH else C.AUDIO_CONTENT_TYPE_MUSIC)
        .build()

    private suspend fun ready(id: String): MediaSession.MediaItemsWithStartPosition {
        val x: Playable = Finch.get("resolve", "media" to id)
        return MediaSession.MediaItemsWithStartPosition(listOf(Items.playable(x)), 0, (x.start * 1000).toLong())
    }

    private fun play(id: String) {
        scope.launch {
            val r = runCatching { ready(id) }.getOrNull() ?: return@launch
            exo.setMediaItem(r.mediaItems[0], r.startPositionMs)
            exo.prepare()
            exo.play()
        }
    }

    private fun changeStation(step: Int) {
        val from = media
        scope.launch {
            val next = runCatching { Finch.ask("neighbor", "media" to from, "step" to step).text }.getOrDefault("")
            if (next.isNotEmpty()) play(next)
        }
    }

    /** With [left], it isn't playing on: when next to nothing remained, that makes it done. */
    private fun keepPlace(id: String? = episode, at: Long = exo.currentPosition, of: Long = length, left: Boolean = true) {
        if (id == null || at < 1000) return
        // Said once. By the time something else plays, it may have been marked as unplayed again.
        val spot = if (left) id to at else null
        if (left && spot == leftAt) return
        leftAt = spot
        Finch.scope.launch {
            runCatching { Finch.ask("place", "id" to id, "pos" to at / 1000.0, "duration" to of / 1000.0, "left" to left) }
            if (left) Finch.changed()
        }
    }

    private inner class Watcher : Player.Listener {
        override fun onEvents(p: Player, events: Player.Events) {
            if (p.duration > 0) length = p.duration
        }

        override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
            val was = old.mediaItem?.mediaId.orEmpty()
            if (was != new.mediaItem?.mediaId && was.startsWith("ep:")) {
                keepPlace(was.removePrefix("ep:"), old.positionMs, length)
                Finch.changed()
            }
        }

        override fun onMediaItemTransition(item: MediaItem?, reason: Int) {
            playing = item?.mediaId.orEmpty()
            if (item == null) return
            // The same station with a new song title isn't a new item.
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && item.mediaId == noted) return
            stopRetrying()
            length = 0
            pausedAt = 0
            val talk = item.mediaId.startsWith("ep:")
            // "When this episode ends" means nothing on the radio.
            if (!talk && sleepAtEnd) cancelSleep()
            exo.setAudioAttributes(sound(talk), true)
            exo.setPlaybackSpeed(if (talk) Finch.settings.value.speed else 1f)
            buttons()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isPlaying) {
                stopRetrying()
                if (noted != media) {
                    noted = media
                    scope.launch {
                        runCatching { Finch.act("started", "media" to noted) }
                        buttons()
                    }
                }
            } else {
                // Also when it only loads, after a jump for example.
                keepPlace(left = !exo.playWhenReady || exo.playbackState == Player.STATE_IDLE)
                Finch.changed()
            }
        }

        override fun onPlayWhenReadyChanged(play: Boolean, reason: Int) {
            if (!play) {
                pausedAt = SystemClock.elapsedRealtime()
                stopRetrying()
            } else if (episode == null && pausedAt > 0 && exo.playbackState != Player.STATE_IDLE && SystemClock.elapsedRealtime() - pausedAt > 10_000) {
                // The radio went on without us, so join it as it is now.
                exo.stop()
                exo.seekToDefaultPosition()
                exo.prepare()
            }
        }

        override fun onPlaybackStateChanged(state: Int) {
            if (state == Player.STATE_ENDED) ended()
        }

        override fun onMetadata(metadata: Metadata) {
            val item = exo.currentMediaItem ?: return
            if (!item.mediaId.startsWith("st:")) return
            val song = (0 until metadata.length()).firstNotNullOfOrNull { (metadata.get(it) as? IcyInfo)?.title }?.trim(' ', '-', '–', '|') ?: return
            val station = item.mediaMetadata.station ?: return
            val title = song.ifEmpty { station }
            if (title.toString() == item.mediaMetadata.title?.toString()) return
            exo.replaceMediaItem(0, item.buildUpon().setMediaMetadata(item.mediaMetadata.buildUpon().setTitle(title).setArtist(station).build()).build())
        }

        override fun onPlayerError(error: PlaybackException) = recover(error)
    }

    private fun ended() {
        // Radio doesn't end: the station closed the line, perhaps to restart.
        if (media.startsWith("st:") && exo.playWhenReady) return tryAgain(noted == media)
        val id = episode ?: return
        val stop = sleepAtEnd
        if (stop) cancelSleep()
        scope.launch {
            val next = runCatching { Finch.act("finished", "id" to id).text }.getOrDefault("")
            noted = ""
            if (next.isNotEmpty() && !stop) return@launch play(next)
            exo.clearMediaItems()
            // Preparing nothing is how an old error is put away.
            if (exo.playerError != null) exo.prepare()
        }
    }

    private fun stopRetrying() {
        retry?.cancel()
        retry = null
        retries = 0
        player.reconnecting = false
    }

    /**
     * Connections drop in tunnels and parking garages. What was already playing is tried again
     * for ten minutes, and at once when the phone is back online; something that never started
     * gets one more try, so a dead station doesn't leave anyone waiting.
     */
    private fun recover(error: PlaybackException) {
        val item = exo.currentMediaItem ?: return
        val live = item.mediaId.startsWith("st:")
        val started = noted == item.mediaId
        // Servers say "there's nothing there" in one of two ways.
        val past = error.errorCode == PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE ||
            generateSequence<Throwable>(error) { it.cause }.any { it is HttpDataSource.InvalidResponseCodeException && it.responseCode == 416 }
        val nearlyOver = length > 30_000 && exo.currentPosition >= length - 10_000
        val connection = error.errorCode in 2000..2002 || (live && started && error.errorCode in 2000..2999)
        when {
            error.errorCode == PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW -> {
                exo.seekToDefaultPosition()
                exo.prepare()
            }
            // Some stations don't say that they send a segmented stream.
            live && error.errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED && item.localConfiguration?.mimeType == null -> {
                exo.setMediaItem(item.buildUpon().setMimeType(MimeTypes.APPLICATION_M3U8).build())
                exo.prepare()
            }
            // It played up to where the file stops, which can be well before the length it claims. That's
            // its end, so on to the next, or out of the player. Never back to the start. Any trouble in the
            // last seconds is the end too.
            !live && started && (past || nearlyOver) -> ended()
            // The publisher swapped the file for a shorter one while this was away.
            !live && past -> {
                exo.seekTo(0)
                exo.prepare()
            }
            connection && exo.playWhenReady -> tryAgain(started)
            else -> stopRetrying()
        }
    }

    private fun tryAgain(started: Boolean) {
        if (if (started) retries >= 80 else retries >= 1 || !online.value) {
            stopRetrying()
            return
        }
        val id = media
        retries++
        player.reconnecting = true
        retry?.cancel()
        retry = scope.launch {
            val wait = minOf(1500L * retries, 8000L)
            if (online.value) delay(wait) else withTimeoutOrNull(wait) { online.first { it } }
            if (media != id) return@launch
            if (exo.playbackState == Player.STATE_ENDED) {
                exo.stop()
                exo.seekToDefaultPosition()
            }
            exo.prepare()
        }
    }

    // ---- sleep timer -----------------------------------------------------------------------

    private fun startSleep(minutes: Int) {
        cancelSleep()
        when {
            minutes == AT_END -> {
                sleepAtEnd = true
                session.setSessionExtras(bundleOf(SLEEP_END to true))
            }
            minutes > 0 -> {
                val until = SystemClock.elapsedRealtime() + minutes * 60_000L
                session.setSessionExtras(bundleOf(SLEEP_AT to until))
                sleep = scope.launch {
                    // Checked against the clock, because a phone asleep in a pocket stops counting.
                    while (SystemClock.elapsedRealtime() < until - FADE) delay(minOf(until - FADE - SystemClock.elapsedRealtime(), 5000).coerceAtLeast(1))
                    if (exo.isPlaying) {
                        for (i in 20 downTo 1) {
                            exo.volume = i / 20f
                            delay(FADE / 20)
                        }
                        exo.pause()
                    }
                    exo.volume = 1f
                    session.setSessionExtras(Bundle.EMPTY)
                }
            }
        }
    }

    private fun cancelSleep() {
        sleep?.cancel()
        sleep = null
        sleepAtEnd = false
        exo.volume = 1f
        session.setSessionExtras(Bundle.EMPTY)
    }

    // ---- buttons on the lock screen and in the car ------------------------------------------

    private fun skipIcon(back: Boolean, seconds: Int) = when (seconds) {
        5 -> if (back) CommandButton.ICON_SKIP_BACK_5 else CommandButton.ICON_SKIP_FORWARD_5
        10 -> if (back) CommandButton.ICON_SKIP_BACK_10 else CommandButton.ICON_SKIP_FORWARD_10
        15 -> if (back) CommandButton.ICON_SKIP_BACK_15 else CommandButton.ICON_SKIP_FORWARD_15
        30 -> if (back) CommandButton.ICON_SKIP_BACK_30 else CommandButton.ICON_SKIP_FORWARD_30
        else -> if (back) CommandButton.ICON_SKIP_BACK else CommandButton.ICON_SKIP_FORWARD
    }

    private fun speedIcon(speed: Float) = when (speed) {
        1f -> CommandButton.ICON_PLAYBACK_SPEED_1_0
        1.2f -> CommandButton.ICON_PLAYBACK_SPEED_1_2
        1.5f -> CommandButton.ICON_PLAYBACK_SPEED_1_5
        1.8f -> CommandButton.ICON_PLAYBACK_SPEED_1_8
        2f -> CommandButton.ICON_PLAYBACK_SPEED_2_0
        else -> CommandButton.ICON_PLAYBACK_SPEED
    }

    private fun buttons() {
        val set = Finch.settings.value
        val list = when {
            media.startsWith("st:") -> {
                val liked = exo.currentMediaItem?.mediaMetadata?.extras?.getBoolean(Items.FAVORITE) == true
                listOf(
                    CommandButton.Builder(if (liked) CommandButton.ICON_HEART_FILLED else CommandButton.ICON_HEART_UNFILLED)
                        .setDisplayName(if (liked) "Remove from favorites" else "Add to favorites")
                        .setSessionCommand(SessionCommand(FAVORITE, Bundle.EMPTY))
                        .setSlots(CommandButton.SLOT_OVERFLOW)
                        .build(),
                )
            }
            else -> listOf(
                CommandButton.Builder(skipIcon(true, set.skip_back))
                    .setDisplayName("Back ${set.skip_back} seconds")
                    .setPlayerCommand(Player.COMMAND_SEEK_BACK)
                    .setSlots(CommandButton.SLOT_BACK)
                    .build(),
                CommandButton.Builder(skipIcon(false, set.skip_forward))
                    .setDisplayName("Forward ${set.skip_forward} seconds")
                    .setPlayerCommand(Player.COMMAND_SEEK_FORWARD)
                    .setSlots(CommandButton.SLOT_FORWARD)
                    .build(),
                CommandButton.Builder(speedIcon(set.speed))
                    .setDisplayName("Speed ${speedName(set.speed)}")
                    .setSessionCommand(SessionCommand(SPEED, Bundle.EMPTY))
                    .setSlots(CommandButton.SLOT_OVERFLOW)
                    .build(),
                CommandButton.Builder(CommandButton.ICON_CHECK_CIRCLE_UNFILLED)
                    .setDisplayName("Mark played and go on")
                    .setSessionCommand(SessionCommand(DONE, Bundle.EMPTY))
                    .setSlots(CommandButton.SLOT_OVERFLOW)
                    .build(),
            )
        }
        session.setMediaButtonPreferences(list)
    }

    private fun toggleFavorite() {
        val key = media.takeIf { it.startsWith("st:") }?.removePrefix("st:") ?: return
        scope.launch {
            val liked = runCatching { Finch.act("favorite", "key" to key).text == "true" }.getOrNull() ?: return@launch
            val item = exo.currentMediaItem?.takeIf { it.mediaId == "st:$key" } ?: return@launch
            exo.replaceMediaItem(0, item.buildUpon().setMediaMetadata(item.mediaMetadata.buildUpon().setExtras(bundleOf(Items.FAVORITE to liked)).build()).build())
            buttons()
        }
    }

    private fun nextSpeed() {
        val now = Finch.settings.value.speed
        setSpeed(SPEEDS.firstOrNull { it > now + 0.01f } ?: SPEEDS.first())
    }

    private fun setSpeed(speed: Float) {
        if (episode != null) exo.setPlaybackSpeed(speed)
        scope.launch { runCatching { Finch.set("speed" to speed) } }
    }

    // ---- answering the app, the car and the rest ----------------------------------------------

    private inner class Answers : MediaLibrarySession.Callback {
        /** Anyone may press play or pause, but only the phone's own parts and cars see the lists. */
        private fun mayBrowse(c: MediaSession.ControllerInfo) = c.isTrusted || c.uid == Process.myUid() || c.packageName in BROWSERS

        override fun onConnect(s: MediaSession, c: MediaSession.ControllerInfo): MediaSession.ConnectionResult {
            val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS.buildUpon()
            OWN.forEach { commands.add(SessionCommand(it, Bundle.EMPTY)) }
            return MediaSession.ConnectionResult.AcceptedResultBuilder(s).setAvailableSessionCommands(commands.build()).build()
        }

        override fun onCustomCommand(s: MediaSession, c: MediaSession.ControllerInfo, command: SessionCommand, args: Bundle): ListenableFuture<SessionResult> {
            when (command.customAction) {
                FAVORITE -> toggleFavorite()
                SPEED -> if (args.containsKey(VALUE)) setSpeed(args.getFloat(VALUE)) else nextSpeed()
                SLEEP -> startSleep(args.getInt(VALUE))
                DONE -> if (episode != null) ended()
            }
            return com.google.common.util.concurrent.Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }

        // The app and the car ask by id; voice asks in words.
        private var telling: Job? = null

        /**
         * The library shows a car the words and takes them away again at once, and a busy phone can
         * miss them altogether. So they're repeated for the car; the app skips the repeats.
         */
        private fun tell(s: MediaSession, words: String) {
            s.sendError(SessionError(SessionError.ERROR_BAD_VALUE, words))
            telling = scope.launch {
                for (wait in longArrayOf(300, 700, 1500)) {
                    delay(wait)
                    s.sendError(SessionError(SessionError.ERROR_BAD_VALUE, words, Bundle().apply { putBoolean(AGAIN, true) }))
                }
            }
        }

        override fun onSetMediaItems(
            s: MediaSession, c: MediaSession.ControllerInfo, items: List<MediaItem>, index: Int, position: Long,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> = scope.future {
            telling?.cancel()
            val asked = items.getOrNull(index.coerceAtLeast(0)) ?: items.first()
            val words = asked.requestMetadata.searchQuery
            try {
                val id = if (words != null || asked.mediaId.isEmpty()) Finch.ask("voice", "q" to words.orEmpty()).text else asked.mediaId
                if (id.isEmpty()) throw FinchError("There's nothing to play yet. Add a show or a station in Finch.")
                // A playlist becomes its next episode, and goes on from there.
                ready(Finch.ask("line_up", "media" to id).text)
            } catch (e: FinchError) {
                // Say so on the car's screen or in the app, instead of silence.
                tell(s, e.message.orEmpty())
                throw e
            }
        }

        override fun onPlaybackResumption(s: MediaSession, c: MediaSession.ControllerInfo, isForPlayback: Boolean) = scope.future {
            // Play on a headset or in the car: what was left off, or what's next when that was heard to the end.
            ready(if (isForPlayback) Finch.ask("voice", "q" to "").text else Finch.get<Playable>("last").media)
        }

        override fun onGetLibraryRoot(s: MediaLibrarySession, c: MediaSession.ControllerInfo, params: LibraryParams?): ListenableFuture<LibraryResult<MediaItem>> =
            scope.future {
                if (!mayBrowse(c)) return@future LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
                LibraryResult.ofItem(CarLibrary.root(recent = params?.isRecent == true), params)
            }

        override fun onGetItem(s: MediaLibrarySession, c: MediaSession.ControllerInfo, id: String): ListenableFuture<LibraryResult<MediaItem>> = scope.future {
            val item = if (mayBrowse(c)) runCatching { CarLibrary.item(id) }.getOrNull() else null
            if (item == null) LibraryResult.ofError(SessionError.ERROR_BAD_VALUE) else LibraryResult.ofItem(item, null)
        }

        override fun onGetChildren(
            s: MediaLibrarySession, c: MediaSession.ControllerInfo, id: String, page: Int, size: Int, params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = scope.future {
            if (!mayBrowse(c)) return@future LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
            val all = runCatching { CarLibrary.children(id) }.getOrElse { return@future LibraryResult.ofError(SessionError.ERROR_IO) }
                ?: return@future LibraryResult.ofError(SessionError.ERROR_BAD_VALUE)
            LibraryResult.ofItemList(paged(all, page, size), params)
        }

        override fun onSearch(
            s: MediaLibrarySession, c: MediaSession.ControllerInfo, query: String, params: LibraryParams?,
        ): ListenableFuture<LibraryResult<Void>> {
            if (mayBrowse(c)) {
                scope.launch {
                    val found = runCatching { CarLibrary.search(query) }.getOrDefault(emptyList())
                    if (searches.size > 10) searches.clear()
                    searches[query] = found
                    s.notifySearchResultChanged(c, query, found.size, params)
                }
            }
            return com.google.common.util.concurrent.Futures.immediateFuture(LibraryResult.ofVoid())
        }

        override fun onGetSearchResult(
            s: MediaLibrarySession, c: MediaSession.ControllerInfo, query: String, page: Int, size: Int, params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = scope.future {
            if (!mayBrowse(c)) return@future LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
            val found = searches[query] ?: CarLibrary.search(query).also { searches[query] = it }
            LibraryResult.ofItemList(paged(found, page, size), params)
        }

        private fun paged(all: List<MediaItem>, page: Int, size: Int): List<MediaItem> {
            val from = page.toLong() * size
            return if (from >= all.size) emptyList() else all.subList(from.toInt(), minOf(from + size, all.size.toLong()).toInt())
        }
    }

    companion object {
        /** What's in the player, playing or paused, as a media id. */
        @Volatile var playing = ""
            private set

        const val FAVORITE = "finch.favorite"
        const val SPEED = "finch.speed"
        const val SLEEP = "finch.sleep"
        const val DONE = "finch.done"
        const val VALUE = "value"
        const val AGAIN = "again"
        const val AT_END = -1
        const val SLEEP_AT = "sleep_at"
        const val SLEEP_END = "sleep_end"
        private const val FADE = 10_000L
        private val OWN = listOf(FAVORITE, SPEED, SLEEP, DONE)
        val SPEEDS = listOf(1f, 1.2f, 1.5f, 1.8f, 2f)

        fun speedName(x: Float) = (if (x % 1f == 0f) "%.0f" else "%.2f").format(x).let { if ('.' in it) it.trimEnd('0') else it } + "×"

        private val BROWSERS = setOf(
            "com.google.android.projection.gearhead", // Android Auto
            "com.google.android.googlequicksearchbox", // the assistant
            "com.google.android.carassistant",
            "com.google.android.apps.bard",
            "com.google.android.wearable.app", "com.google.android.apps.wear.companion",
            "com.android.car.media", "com.android.car.carlauncher", // cars with Android built in
            "com.google.android.apps.automotive.templates.host",
            "com.android.bluetooth", "com.android.systemui",
        )
    }
}
