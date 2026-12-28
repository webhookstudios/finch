package io.github.webhookstudios.finch.ui

import kotlinx.coroutines.Job
import androidx.compose.animation.core.animate
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Playable
import io.github.webhookstudios.finch.core.placeName
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.play.clock
import io.github.webhookstudios.finch.play.day
import io.github.webhookstudios.finch.play.megabytes
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What's playing, with its cover and show, from the library. */
@Composable
private fun rememberPlaying(now: Now): Playable? = if (!now.active) null else rememberLoaded("playing:${now.media}") { Finch.get<Playable>("resolve", "media" to now.media) }.value

@Composable
fun MiniPlayer(now: Now, drag: Modifier, onOpen: () -> Unit) {
    val x = rememberPlaying(now)
    val length = if (now.duration > 0) now.duration else (x?.duration ?: 0) * 1000
    SwipeAway(now.media, drag) { Column(Modifier.fillMaxWidth().background(sedge.bar).clickable(onClickLabel = "Open player", onClick = onOpen)) {
        if (!now.live) Bar(if (length > 0) rememberPosition().value.toFloat() / length else 0f, Modifier.fillMaxWidth().height(2.dp)) else Box(Modifier.fillMaxWidth().height(2.dp).background(sedge.soft))
        Row(Modifier.padding(start = 12.dp, end = 6.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(x?.image.orEmpty(), if (now.live) x?.title ?: now.station else x?.show ?: now.artist, Modifier.size(46.dp), round = 9.dp, letter = 20, logo = now.live)
            Column(Modifier.weight(1f).padding(start = 12.dp, end = 4.dp)) {
                Text(now.song ?: x?.title ?: now.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    now.problem ?: if (now.song != null) now.station else if (now.live) placeName(x?.code.orEmpty()).ifEmpty { x?.show.orEmpty() } else x?.show ?: now.artist,
                    style = MaterialTheme.typography.bodySmall, color = if (now.problem != null) MaterialTheme.colorScheme.error else sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            if (!now.live) SkipButton(rememberSettings().skip_back, back = true, size = 48.dp) { PlayerLink.back() }
            PlayGlyph(now, 48.dp, plain = true)
            if (!now.live) SkipButton(rememberSettings().skip_forward, back = false, size = 48.dp) { PlayerLink.forward() }
            else GlyphButton(R.drawable.ph_x, "Stop", size = 20.dp, tint = sedge.muted) { PlayerLink.stop() }
        }
    } }
}

/** How much of the bar's width a swipe has to cover. */
private const val FAR = 0.45f

/**
 * Takes what's in the player out of it with a long swipe to the left. Only how far it was pulled
 * counts, never how fast, so a brush or a flick springs back.
 */
@Composable
private fun SwipeAway(media: String, drag: Modifier, content: @Composable () -> Unit) {
    var width by remember { mutableIntStateOf(0) }
    // Set straight from the finger. Queued up instead, its last move would arrive after the lift and call the rest off.
    var slid by remember { mutableFloatStateOf(0f) }
    var settling by remember { mutableStateOf<Job?>(null) }
    var leaving by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val touch = LocalHapticFeedback.current
    val far by remember { derivedStateOf { width > 0 && -slid >= width * FAR } }
    LaunchedEffect(media) {
        if (media.isEmpty()) return@LaunchedEffect
        settling?.cancel()
        leaving = false
        slid = 0f
    }
    LaunchedEffect(far) { if (far) touch.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate) }
    Box(
        Modifier.fillMaxWidth().clipToBounds().onSizeChanged { width = it.width }.then(drag)
            .draggable(
                rememberDraggableState { by -> if (!leaving) slid = (slid + by).coerceIn(-width.toFloat(), 0f) },
                Orientation.Horizontal,
                onDragStarted = { if (!leaving) settling?.cancel() },
                onDragStopped = {
                    if (!leaving) {
                        val gone = far
                        leaving = gone
                        settling = scope.launch {
                            try {
                                if (gone) animate(slid, -width.toFloat(), animationSpec = tween(160)) { x, _ -> slid = x }
                            } finally {
                                // Whatever cuts the slide short, letting go here removes it, unless something else plays by now.
                                if (gone && PlayerLink.now.value.media == media) PlayerLink.dismiss()
                            }
                            // The bar closes over this. If it's still here after all, it comes back.
                            if (gone) delay(1000)
                            leaving = false
                            animate(slid, 0f, animationSpec = spring(dampingRatio = 0.8f)) { x, _ -> slid = x.coerceAtMost(0f) }
                        }
                    }
                },
            )
            .semantics { customActions = listOf(CustomAccessibilityAction("Remove from the player") { PlayerLink.dismiss(); true }) },
    ) {
        if (slid < 0f) {
            // Redder the further it's pulled, and fully red exactly when letting go removes it.
            val pull = if (width > 0) (-slid / (width * FAR)).coerceIn(0f, 1f) else 0f
            // The theme's own is a pale pink in the dark.
            val red = Color(0xFFB3261E)
            val ink = lerp(sedge.muted, Color.White, pull)
            Row(
                Modifier.matchParentSize().background(if (far) red else lerp(sedge.soft, red, pull * 0.8f)).padding(end = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalAlignment = Alignment.CenterVertically,
            ) {
                if (far) Text("Let go to remove", style = MaterialTheme.typography.labelLarge, color = ink)
                Glyph(R.drawable.ph_x, null, Modifier.scale(0.8f + 0.3f * pull), size = 20.dp, tint = ink)
            }
        }
        Box(Modifier.offset { IntOffset(slid.toInt(), 0) }) { content() }
    }
}

@Composable
private fun PlayGlyph(now: Now, size: Dp, plain: Boolean = false) {
    val going = now.wantsToPlay
    val press by animateFloatAsState(if (going) 1f else 0.96f, spring(dampingRatio = 0.5f), label = "play")
    Box(
        Modifier.size(size).scale(if (plain) 1f else press).clip(CircleShape).background(if (plain) androidx.compose.ui.graphics.Color.Transparent else sedge.accentBg)
            .clickable(role = Role.Button) { PlayerLink.toggle() }.semantics { contentDescription = if (going) "Pause" else "Play" },
        contentAlignment = Alignment.Center,
    ) {
        val ink = if (plain) sedge.ink else sedge.accentFg
        if (now.loading) CircularProgressIndicator(Modifier.size(size * 0.42f), color = ink, strokeWidth = 2.5.dp)
        else Glyph(if (going) R.drawable.ph_pause_fill else R.drawable.ph_play_fill, null, size = if (plain) 24.dp else size * 0.42f, tint = ink)
    }
}

@Composable
fun NowPlaying(now: Now, drag: Modifier, open: Boolean, onClose: () -> Unit, onShow: (String) -> Unit, onEpisode: (String) -> Unit, onQueue: () -> Unit) {
    BackHandler(open, onClose)
    val x = rememberPlaying(now)
    var sheet by remember { mutableStateOf<String?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize().background(sedge.page).then(drag).clickable(remember { MutableInteractionSource() }, null) {}.windowInsetsPadding(WindowInsets.safeDrawing)) {
        val sideways = maxWidth > maxHeight
        val art = if (sideways) minOf(maxHeight - 72.dp, maxWidth * 0.4f) else minOf(maxWidth - 72.dp, maxHeight * 0.42f, 420.dp)
        // A folded phone's cover screen or half a screen: too narrow for the buttons beside the cover, too low for them under it.
        val small = if (sideways) maxWidth - art - 80.dp < BUTTONS else maxHeight < 580.dp
        val top = @Composable {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphButton(R.drawable.ph_caret_down, "Close player", onClick = onClose)
                Text(if (now.live) "Live radio" else "", Modifier.weight(1f), style = MaterialTheme.typography.labelMedium, color = sedge.muted, textAlign = TextAlign.Center)
                if (now.live) GlyphButton(if (x?.favorite == true) R.drawable.ph_heart_fill else R.drawable.ph_heart, if (x?.favorite == true) "Remove from favorites" else "Add to favorites", tint = if (x?.favorite == true) sedge.accent else sedge.ink) { PlayerLink.favorite() }
                else GlyphButton(R.drawable.ph_queue, "Up Next", onClick = onQueue)
            }
        }
        if (small) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                top()
                Column(Modifier.weight(1f).widthIn(max = 520.dp).padding(horizontal = 24.dp).padding(bottom = 8.dp)) {
                    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.CenterStart) {
                        val side = minOf(maxHeight - 8.dp, maxWidth * 0.42f)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (side >= 40.dp) Box(Modifier.padding(end = 16.dp)) { Art(now, x, side, small = true) }
                            Column(Modifier.weight(1f)) { Heading(now, x, onShow, lines = if (side < 72.dp) 1 else 2, middle = false) }
                        }
                    }
                    Controls(now, x, { sheet = it }, onEpisode, roomy = false)
                }
            }
        } else if (sideways) {
            Column {
                top()
                Row(Modifier.weight(1f).padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
                    Art(now, x, art)
                    Column(Modifier.weight(1f).padding(start = 32.dp), verticalArrangement = Arrangement.Center) { Heading(now, x, onShow, lines = 2); Controls(now, x, { sheet = it }, onEpisode, roomy = false) }
                }
            }
        } else {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                top()
                Spacer(Modifier.weight(0.6f))
                Art(now, x, art)
                Spacer(Modifier.weight(0.8f))
                Column(Modifier.widthIn(max = 520.dp).padding(horizontal = 26.dp)) { Heading(now, x, onShow, lines = 3, least = 64.dp); Controls(now, x, { sheet = it }, onEpisode, roomy = true) }
                Spacer(Modifier.weight(0.5f))
            }
        }
    }
    when (sheet) {
        "speed" -> SpeedSheet(now) { sheet = null }
        "sleep" -> SleepSheet(now) { sheet = null }
    }
}

/** The cover. A station's sits between Finch's song arcs, which sing while it plays. */
@Composable
private fun Art(now: Now, x: Playable?, size: Dp, small: Boolean = false) {
    val grow by animateFloatAsState(if (now.wantsToPlay) 1f else 0.93f, spring(dampingRatio = 0.7f, stiffness = 260f), label = "cover")
    val name = if (now.live) x?.title ?: now.station else x?.show ?: now.artist
    if (small) {
        Cover(x?.image.orEmpty(), name, Modifier.size(size).scale(grow), round = 16.dp, letter = 48, logo = now.live)
    } else if (now.live) {
        val inner = size * 0.68f
        Row(Modifier.height(size), verticalAlignment = Alignment.CenterVertically) {
            SongArcs(now.playing, Modifier.width(size * 0.15f).height(size * 0.3f), mirrored = true)
            Cover(x?.image.orEmpty(), name, Modifier.padding(horizontal = 6.dp).size(inner).scale(grow), round = 26.dp, letter = 92, logo = true)
            SongArcs(now.playing, Modifier.width(size * 0.15f).height(size * 0.3f))
        }
    } else {
        Cover(x?.image.orEmpty(), name, Modifier.size(size).scale(grow), round = 24.dp, letter = 120)
    }
}

/** The room four tools side by side need at full size. */
private val BUTTONS = 272.dp

@Composable
private fun Heading(now: Now, x: Playable?, onShow: (String) -> Unit, lines: Int, least: Dp = 0.dp, middle: Boolean = now.live) {
    AnimatedContent(now.song ?: x?.title ?: now.title, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "title") { title ->
        Text(title, Modifier.fillMaxWidth().heightIn(min = least), style = MaterialTheme.typography.headlineSmall, maxLines = lines, overflow = TextOverflow.Ellipsis, textAlign = if (middle) TextAlign.Center else TextAlign.Start)
    }
    val under = if (now.song != null) now.station else if (now.live) placeName(x?.code.orEmpty()).ifEmpty { x?.show.orEmpty() } else x?.show ?: now.artist
    Text(
        under,
        Modifier.then(if (middle) Modifier.fillMaxWidth() else Modifier).clip(MaterialTheme.shapes.small)
            .then(if (!now.live && !x?.feed.isNullOrEmpty()) Modifier.clickable(onClickLabel = "Open show") { onShow(x.feed) } else Modifier).padding(vertical = 8.dp),
        style = MaterialTheme.typography.titleSmall, color = if (now.live) sedge.muted else sedge.accent, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = if (middle) TextAlign.Center else TextAlign.Start,
    )
}

@Composable
private fun Controls(now: Now, x: Playable?, onSheet: (String) -> Unit, onEpisode: (String) -> Unit, roomy: Boolean) = BoxWithConstraints {
    val settings = rememberSettings()
    val context = LocalContext.current
    // Smaller on a narrow screen, so nothing is cut off.
    val fit = (maxWidth / BUTTONS).coerceIn(0.5f, 1f)
    val tool = minOf(68.dp, maxWidth / 4)
    Column {
    if (now.problem != null) Text(now.problem, Modifier.fillMaxWidth().padding(bottom = 6.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error, textAlign = if (now.live) TextAlign.Center else TextAlign.Start)
    if (!now.live) SeekBar(now, x)
    Spacer(Modifier.height(if (roomy) 12.dp else 2.dp))
    // The play button sits exactly in the middle, whatever is beside it.
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
            if (now.live) GlyphButton(R.drawable.ph_skip_back_fill, "Previous station", Modifier.size(56.dp), size = 26.dp) { PlayerLink.previous() } else SkipButton(settings.skip_back, back = true, size = 64.dp) { PlayerLink.back() }
        }
        PlayGlyph(now, 78.dp * fit)
        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
            if (now.live) GlyphButton(R.drawable.ph_skip_forward_fill, "Next station", Modifier.size(56.dp), size = 26.dp) { PlayerLink.next() } else SkipButton(settings.skip_forward, back = false, size = 64.dp) { PlayerLink.forward() }
        }
    }
    Spacer(Modifier.height(if (roomy) 20.dp else 4.dp))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = if (now.live) Arrangement.spacedBy(28.dp, Alignment.CenterHorizontally) else Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
        if (!now.live) Tool(PlaybackService.speedName(now.speed), "Speed", null, now.speed != 1f, tool) { onSheet("speed") }
        Tool(sleepLeft(now), "Sleep timer", if (now.sleepAt > 0 || now.sleepEnd) R.drawable.ph_moon_fill else R.drawable.ph_moon, now.sleepAt > 0 || now.sleepEnd, tool) { onSheet("sleep") }
        if (now.live) {
            if (x?.homepage?.startsWith("http") == true) Tool("Website", "Station website", R.drawable.ph_arrow_square_out, false, tool) { open(context, x.homepage) }
        } else {
            Tool("Notes", "Episode notes", R.drawable.ph_note, false, tool) { onEpisode(now.media.removePrefix("ep:")) }
            Tool("Done", "Mark played and go on", R.drawable.ph_check_circle, false, tool) { PlayerLink.done() }
        }
    }
    }
}

@Composable
private fun sleepLeft(now: Now): String {
    if (now.sleepEnd) return "At end"
    if (now.sleepAt == 0L) return "Sleep"
    var left by remember(now.sleepAt) { mutableLongStateOf(now.sleepAt - android.os.SystemClock.elapsedRealtime()) }
    LaunchedEffect(now.sleepAt) {
        while (left > 0) {
            left = now.sleepAt - android.os.SystemClock.elapsedRealtime()
            delay(1000)
        }
    }
    return clock(left)
}

@Composable
private fun Tool(text: String, label: String, icon: Int?, lit: Boolean, width: Dp, onClick: () -> Unit) {
    val tint = if (lit) sedge.accent else sedge.ink
    Column(
        Modifier.clip(MaterialTheme.shapes.medium).clickable(role = Role.Button, onClick = onClick).widthIn(min = width).heightIn(min = 56.dp).padding(horizontal = if (width < 68.dp) 0.dp else 6.dp, vertical = 6.dp)
            .semantics(mergeDescendants = true) { contentDescription = "$label, $text" },
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Box(Modifier.height(26.dp), contentAlignment = Alignment.Center) {
            if (icon != null) Glyph(icon, null, size = 23.dp, tint = tint) else Text(text, style = MaterialTheme.typography.titleMedium.steady, color = tint)
        }
        Text(if (icon != null) text else label, style = MaterialTheme.typography.labelSmall.steady, color = if (lit) sedge.accent else sedge.muted, maxLines = 1)
    }
}

/** A slim bar with a small knob. The time follows the finger, and playback jumps on release. */
@Composable
private fun SeekBar(now: Now, x: Playable?) {
    val at by rememberPosition()
    val length = if (now.duration > 0) now.duration else (x?.duration ?: 0) * 1000
    var held by remember { mutableFloatStateOf(-1f) }
    val shown = if (held >= 0) (held * length).toLong() else at
    val touch = remember { MutableInteractionSource() }
    val dragging by touch.collectIsDraggedAsState()
    val thick by animateDpAsState(if (dragging) 6.dp else 4.dp, label = "bar")
    val knob by animateDpAsState(if (dragging) 18.dp else 12.dp, label = "knob")
    val (full, empty) = sedge.accent to sedge.soft
    Column {
        Slider(
            value = if (length > 0) (shown.toFloat() / length).coerceIn(0f, 1f) else 0f,
            onValueChange = { held = it },
            onValueChangeFinished = { if (held >= 0) PlayerLink.seek((held * length).toLong()); held = -1f },
            enabled = length > 0,
            interactionSource = touch,
            modifier = Modifier.fillMaxWidth().height(36.dp).semantics { contentDescription = "Position"; stateDescription = "${clock(shown)} of ${clock(length)}" },
            thumb = { Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) { Box(Modifier.size(knob).clip(CircleShape).background(full)) } },
            track = { s ->
                Box(Modifier.fillMaxWidth().height(thick).drawBehind {
                    val r = CornerRadius(size.height / 2)
                    drawRoundRect(empty, cornerRadius = r)
                    drawRoundRect(full, size = Size(size.width * s.value, size.height), cornerRadius = r)
                })
            },
        )
        Row(Modifier.fillMaxWidth().padding(horizontal = 2.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(clock(shown), style = MaterialTheme.typography.labelSmall.steady, color = sedge.muted)
            Text(if (length > 0) "-" + clock(length - shown) else "", style = MaterialTheme.typography.labelSmall.steady, color = sedge.muted)
        }
    }
}

@Composable
private fun SpeedSheet(now: Now, onClose: () -> Unit) {
    val set = { x: Float -> PlayerLink.speed((Math.round(x * 20) / 20f).coerceIn(0.5f, 3f)) }
    ModalBottomSheet(onClose, containerColor = sedge.popover) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 28.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Text("Speed", style = MaterialTheme.typography.titleLarge)
            Row(Modifier.padding(vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Pill("−", label = "Slower") { set(now.speed - 0.05f) }
                Text(PlaybackService.speedName(now.speed), Modifier.width(128.dp), style = MaterialTheme.typography.displaySmall, textAlign = TextAlign.Center)
                Pill("+", label = "Faster") { set(now.speed + 0.05f) }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) { PlaybackService.SPEEDS.forEach { s -> Choice(PlaybackService.speedName(s), kotlin.math.abs(now.speed - s) < 0.01f) { set(s) } } }
            Text("Used for every episode. Radio always plays at normal speed.", Modifier.padding(top = 12.dp), style = MaterialTheme.typography.bodySmall, color = sedge.muted, textAlign = TextAlign.Center)
        }
    }
}

@Composable
private fun SleepSheet(now: Now, onClose: () -> Unit) {
    val on = now.sleepAt > 0 || now.sleepEnd
    ModalBottomSheet(onClose, containerColor = sedge.popover) {
        Column(Modifier.padding(bottom = 20.dp)) {
            Text("Sleep timer", Modifier.fillMaxWidth().padding(bottom = 6.dp), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
            if (on) PickRow("Turn off", false) { PlayerLink.sleep(0); onClose() }
            if (!now.live) PickRow("When this episode ends", now.sleepEnd) { PlayerLink.sleep(PlaybackService.AT_END); onClose() }
            listOf(10, 20, 30, 45, 60).forEach { m -> PickRow(if (m == 60) "In 1 hour" else "In $m minutes", false) { PlayerLink.sleep(m); onClose() } }
        }
    }
}

@Composable
fun EpisodeSheet(id: String, now: Now, bars: SnackbarHostState, onShow: (String) -> Unit, onClose: () -> Unit) {
    val page = rememberLoaded("episode:$id") { Finch.get<Episode>("episode", "id" to id) }
    val context = LocalContext.current
    var listing by rememberSaveable { mutableStateOf(false) }
    if (listing) PlaylistSheet(id) { listing = false }
    ModalBottomSheet(onClose, containerColor = sedge.popover) {
        val e = page.value
        if (e == null) {
            Waiting(page, Modifier.fillMaxHeight(0.5f))
            return@ModalBottomSheet
        }
        Box {
        LazyColumn(contentPadding = ListEnd) {
            item {
                Row(Modifier.padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
                    Cover(e.image, e.show, Modifier.size(76.dp), round = 12.dp, letter = 32)
                    Column(Modifier.padding(start = 14.dp)) {
                        Text(e.show, Modifier.clip(MaterialTheme.shapes.small).clickable(onClickLabel = "Open show") { onShow(e.feed) }.padding(vertical = 4.dp), style = MaterialTheme.typography.titleSmall, color = sedge.accent, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text(
                            listOfNotNull(day(e.date).ifEmpty { null }, e.size.takeIf { it > 1_000_000 }?.let { megabytes(it) }, if (e.video) "Video, plays its sound" else null).joinToString("  ·  "),
                            style = MaterialTheme.typography.bodySmall, color = sedge.muted,
                        )
                    }
                }
                Text(e.title, Modifier.padding(horizontal = 24.dp, vertical = 12.dp), style = MaterialTheme.typography.headlineSmall)
                Row(Modifier.padding(start = 20.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    PlayPill(e, now)
                    Spacer(Modifier.weight(1f))
                    DownloadMark(e) { Act.download(context, e) }
                    GlyphButton(if (e.queued) R.drawable.ph_queue else R.drawable.ph_list_plus, if (e.queued) "Remove from Up Next" else "Add to Up Next", size = 22.dp, tint = if (e.queued) sedge.accent else sedge.muted) { Act.queue(context, e) }
                    PlayedMark(e, 22.dp)
                    GlyphButton(R.drawable.ph_share_network, "Share", size = 21.dp, tint = sedge.muted) { share(context, "${e.title} (${e.show})", e.link) }
                }
                Row(Modifier.padding(start = 14.dp)) {
                    QuietButton("Add to playlist") { listing = true }
                    if (!e.queued) QuietButton("Play next") { Act.playNext(context, e) }
                }
                Rule(Modifier.padding(vertical = 8.dp))
                Notes(e.notes.ifEmpty { "This episode has no notes." }) { PlayerLink.play(e.media, at = it) }
            }
        }
            // The sheet covers the page's own notices.
            Notices(bars, Modifier.align(Alignment.BottomCenter).padding(bottom = 8.dp))
        }
    }
}
