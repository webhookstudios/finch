package io.github.webhookstudios.finch.ui

import androidx.annotation.DrawableRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import coil3.compose.AsyncImagePainter
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.FinchError
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.Station
import io.github.webhookstudios.finch.play.ArtProvider
import io.github.webhookstudios.finch.play.day
import io.github.webhookstudios.finch.play.minutes
import kotlinx.coroutines.launch

val Edge = 20.dp

@Composable
fun Glyph(@DrawableRes id: Int, label: String?, modifier: Modifier = Modifier, size: Dp = 24.dp, tint: Color = sedge.ink) =
    Icon(painterResource(id), label, modifier.size(size), tint)

@Composable
fun GlyphButton(@DrawableRes id: Int, label: String, modifier: Modifier = Modifier, size: Dp = 24.dp, tint: Color = sedge.ink, enabled: Boolean = true, onClick: () -> Unit) =
    IconButton(onClick, modifier, enabled) { Glyph(id, label, size = size, tint = if (enabled) tint else tint.copy(alpha = 0.35f)) }

/**
 * Cover art. Many stations have no logo, or a tiny one, so underneath there's always a tile
 * with the first letter in the same muted tone the car screen uses.
 */
@Composable
fun Cover(url: String, name: String, modifier: Modifier = Modifier, round: Dp = 12.dp, letter: Int = 24, logo: Boolean = false) {
    var shown by remember(url) { mutableStateOf(false) }
    val tone = Color(ArtProvider.tone(name))
    val shape = RoundedCornerShape(round)
    Box(modifier.clip(shape).background(if (shown && logo) Color(0xFFF8F9F5) else tone), contentAlignment = Alignment.Center) {
        if (!shown) Text(ArtProvider.initial(name), color = lerp(tone, Color(0xFFF8F9F5), 0.9f), fontFamily = YoungSerif, fontSize = letter.sp)
        if (url.isNotEmpty()) {
            AsyncImage(
                model = url,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = if (logo) ContentScale.Fit else ContentScale.Crop,
                alpha = if (shown) 1f else 0f,
                onState = { s ->
                    if (s is AsyncImagePainter.State.Success) shown = minOf(s.result.image.width, s.result.image.height) >= if (logo) 60 else 1
                },
            )
        }
    }
}

/** The two song arcs from Finch's icon. They sing while something plays. */
@Composable
fun SongArcs(singing: Boolean, modifier: Modifier = Modifier, color: Color = sedge.accent, mirrored: Boolean = false, arcs: Int = 2) {
    val beat = if (singing) {
        rememberInfiniteTransition(label = "song").animateFloat(0f, 1f, infiniteRepeatable(tween(1500, easing = LinearEasing), RepeatMode.Restart), label = "beat").value
    } else {
        -1f
    }
    Canvas(modifier) {
        val stroke = size.height * 0.085f
        for (i in 0 until arcs) {
            val reach = size.height * (0.24f + 0.26f * i)
            // Each arc brightens in turn, from the beak outward.
            val since = (beat - i * 0.22f + 1f) % 1f
            val alpha = if (beat < 0) 0.45f else 0.3f + 0.7f * (1f - since).coerceIn(0f, 1f)
            val center = Offset(if (mirrored) size.width else 0f, size.height / 2)
            drawArc(
                color.copy(alpha = color.alpha * alpha),
                startAngle = if (mirrored) 142f else -38f,
                sweepAngle = 76f,
                useCenter = false,
                topLeft = Offset(center.x - reach, center.y - reach),
                size = Size(reach * 2, reach * 2),
                style = Stroke(stroke, cap = StrokeCap.Round),
            )
        }
    }
}

@Composable
fun PageTitle(text: String, modifier: Modifier = Modifier, actions: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth().padding(start = Edge, end = 8.dp, top = 14.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.displaySmall)
        actions()
    }
}

@Composable
fun Section(text: String, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}) {
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = Edge, end = 8.dp, top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleLarge)
        if (action != null) QuietButton(action, onClick = onAction)
    }
}

@Composable
fun QuietButton(text: String, modifier: Modifier = Modifier, color: Color = sedge.accent, onClick: () -> Unit) =
    Box(modifier.clip(CircleShape).clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
        Text(text, color = color, style = MaterialTheme.typography.labelLarge)
    }

@Composable
fun Pill(
    text: String?,
    modifier: Modifier = Modifier,
    @DrawableRes icon: Int? = null,
    filled: Boolean = false,
    label: String? = null,
    enabled: Boolean = true,
    wide: Boolean = false,
    onClick: () -> Unit,
) {
    val bg by animateColorAsState(if (filled) sedge.accentBg else sedge.soft, label = "pill")
    val fg = if (filled) sedge.accentFg else sedge.ink
    // The pill looks 40 dp tall but answers touches over 48.
    Box(
        modifier.clip(CircleShape).clickable(enabled, role = Role.Button, onClick = onClick).heightIn(min = 48.dp)
            .semantics(mergeDescendants = true) { if (label != null) contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Row(
            (if (wide) Modifier.fillMaxWidth() else Modifier).clip(CircleShape).background(bg).heightIn(min = if (wide) 46.dp else 40.dp).padding(horizontal = if (text == null) 10.dp else 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
        ) {
            if (icon != null) Glyph(icon, null, size = 20.dp, tint = fg)
            if (text != null) Text(text, color = fg, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        }
    }
}

@Composable
fun Choice(text: String, chosen: Boolean, @DrawableRes icon: Int? = null, onClick: () -> Unit) {
    val bg by animateColorAsState(if (chosen) sedge.tint else sedge.soft, label = "choice")
    Box(Modifier.clip(CircleShape).clickable(role = Role.Tab, onClick = onClick).heightIn(min = 48.dp), contentAlignment = Alignment.Center) {
        Row(
            Modifier.clip(CircleShape).background(bg).heightIn(min = 36.dp).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (icon != null) Glyph(icon, null, size = 16.dp)
            Text(text, style = MaterialTheme.typography.labelLarge, color = if (chosen) sedge.ink else sedge.muted, maxLines = 1)
        }
    }
}

/** A play button that says how long is left, and fills up as an episode is heard. */
@Composable
fun PlayPill(e: Episode, now: Now, modifier: Modifier = Modifier, media: String = e.media) {
    val current = now.media == e.media
    val going = current && now.wantsToPlay
    val soft = sedge.soft
    val fill = sedge.tint
    val part = if (current && now.duration > 0) rememberPosition().value.toFloat() / now.duration else if (e.started) e.fraction else 0f
    val left = if (current && now.duration > 0) (now.duration - rememberPosition().value) / 1000 else e.left
    val words = when {
        e.played && !current -> "Played"
        left <= 0 -> "Play"
        part > 0.003f -> "${minutes(left)} left"
        else -> minutes(left)
    }
    Box(
        modifier.clip(CircleShape)
            .clickable(role = Role.Button) { if (current) PlayerLink.toggle() else PlayerLink.play(media) }
            .heightIn(min = 48.dp)
            .semantics(mergeDescendants = true) { contentDescription = "${if (going) "Pause" else "Play"}, $words" },
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier.clip(CircleShape).drawBehind {
                drawRect(soft)
                if (part > 0) drawRect(fill, size = Size(size.width * part.coerceIn(0f, 1f), size.height))
            }.heightIn(min = 36.dp).padding(start = 11.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            when {
                going && now.loading -> CircularProgressIndicator(Modifier.size(15.dp), color = sedge.accent, strokeWidth = 2.dp)
                e.played && !current -> Glyph(R.drawable.ph_check, null, size = 16.dp, tint = sedge.muted)
                else -> Glyph(if (going) R.drawable.ph_pause_fill else R.drawable.ph_play_fill, null, size = 16.dp, tint = sedge.accent)
            }
            Text(words, style = MaterialTheme.typography.labelMedium.steady, color = if (e.played && !current) sedge.muted else sedge.ink, maxLines = 1)
        }
    }
}

@Composable
fun DownloadMark(e: Episode, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val d = rememberDownload(e)
    Box(modifier.size(44.dp, 48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick), contentAlignment = Alignment.Center) {
        when {
            d == null -> Glyph(
                if (e.downloaded) R.drawable.ph_download_simple_fill else R.drawable.ph_download_simple,
                if (e.downloaded) "Downloaded. Remove download" else "Download", size = 20.dp, tint = if (e.downloaded) sedge.accent else sedge.muted,
            )
            d < 0 -> {
                CircularProgressIndicator(Modifier.size(20.dp).semantics { contentDescription = "Waiting to download. Stop" }, color = sedge.muted, strokeWidth = 2.dp)
            }
            else -> {
                val p by animateFloatAsState(d, tween(300), label = "download")
                CircularProgressIndicator({ p }, Modifier.size(20.dp).semantics { contentDescription = "Downloading. Stop" }, color = sedge.accent, strokeWidth = 2.5.dp, trackColor = sedge.soft)
            }
        }
    }
}

/** [media] is what its play button plays, [aside] stands in for the Up Next button, and [trailing] goes at the far end. */
@Composable
fun EpisodeRow(
    e: Episode, now: Now, modifier: Modifier = Modifier, cover: Boolean = true, onOpen: () -> Unit, onDownload: () -> Unit,
    media: String = e.media, aside: (@Composable () -> Unit)? = null, trailing: (@Composable () -> Unit)? = null,
) {
    val current = now.media == e.media
    val context = LocalContext.current
    Row(modifier.fillMaxWidth().clickable(onClickLabel = "Details", onClick = onOpen).padding(start = Edge, end = 8.dp, top = 12.dp, bottom = 4.dp)) {
        if (cover) {
            Cover(e.image, e.show, Modifier.size(58.dp), round = 10.dp)
            Spacer(Modifier.width(14.dp))
        }
        Column(Modifier.weight(1f)) {
            Row(Modifier.padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                if (e.fresh && !cover) {
                    Box(Modifier.padding(end = 6.dp).size(7.dp).clip(CircleShape).background(sedge.accent))
                }
                Text(
                    listOfNotNull(e.show.takeIf { cover }, day(e.date).ifEmpty { null }).joinToString("  ·  "),
                    Modifier.weight(1f, fill = false), style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                if (current) SongArcs(now.playing, Modifier.padding(start = 8.dp).size(14.dp, 16.dp))
            }
            Text(
                e.title, Modifier.padding(top = 2.dp, end = 12.dp), style = MaterialTheme.typography.titleSmall,
                color = if (e.played && !current) sedge.muted else sedge.ink, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                PlayPill(e, now, media = media)
                Spacer(Modifier.width(4.dp))
                DownloadMark(e, onClick = onDownload)
                if (aside != null) {
                    aside()
                } else if (!e.queued) {
                    GlyphButton(R.drawable.ph_list_plus, "Add to Up Next", size = 21.dp, tint = sedge.muted) { Act.queue(context, e, add = true) }
                } else {
                    GlyphButton(R.drawable.ph_queue, "In Up Next. Remove", size = 20.dp, tint = sedge.accent) { Act.queue(context, e, add = false) }
                }
                Spacer(Modifier.weight(1f))
                trailing?.invoke()
            }
        }
    }
}

/** At the far end of a row, away from the other buttons, so it isn't pressed by mistake. */
@Composable
fun PlayedMark(e: Episode, size: Dp = 24.dp) = GlyphButton(
    if (e.played) R.drawable.ph_check_circle_fill else R.drawable.ph_check_circle, if (e.played) "Played. Mark as not played" else "Mark as played",
    size = size, tint = if (e.played) sedge.accent else sedge.muted,
) { Act.played(e) }

/** Makes sure, before something that takes more than one tap to put right. */
@Composable
fun Ask(title: String, text: String, yes: String, onClose: () -> Unit, onYes: () -> Unit) = AlertDialog(
    onClose, containerColor = sedge.popover,
    title = { Text(title, style = MaterialTheme.typography.titleLarge) },
    text = { Text(text, style = MaterialTheme.typography.bodyMedium, color = sedge.ink) },
    confirmButton = { QuietButton(yes) { onClose(); onYes() } },
    dismissButton = { QuietButton("Cancel", color = sedge.muted, onClick = onClose) },
)

/** Asks for a name. A name that won't do is explained in place, with what was typed still there. */
@Composable
fun NameDialog(title: String, start: String, yes: String, onClose: () -> Unit, onName: suspend (String) -> Unit) {
    var name by rememberSaveable { mutableStateOf(start) }
    var problem by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val done = {
        scope.launch {
            try {
                onName(name)
                onClose()
            } catch (e: FinchError) {
                problem = e.message
            }
        }
    }
    AlertDialog(
        onClose, containerColor = sedge.popover,
        title = { Text(title, style = MaterialTheme.typography.titleLarge) },
        text = {
            Column {
                BasicTextField(
                    name, { name = it.take(60); problem = null }, Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = "Name" }, singleLine = true,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = sedge.ink), cursorBrush = SolidColor(sedge.accent),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { done() }),
                    decorationBox = { field ->
                        Box(Modifier.clip(RoundedCornerShape(14.dp)).background(sedge.soft).height(52.dp).padding(horizontal = 16.dp), contentAlignment = Alignment.CenterStart) {
                            if (name.isEmpty()) Text("Name", color = sedge.muted, style = MaterialTheme.typography.bodyLarge)
                            field()
                        }
                    },
                )
                problem?.let { Text(it, Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodySmall, color = sedge.accent) }
            }
        },
        confirmButton = { QuietButton(yes) { done() } },
        dismissButton = { QuietButton("Cancel", color = sedge.muted, onClick = onClose) },
    )
}

@Composable
fun ShowTile(x: Show, count: Int, what: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(14.dp)).clickable(onClick = onClick)) {
        Box {
            Cover(x.image, x.title, Modifier.fillMaxWidth().aspectRatio(1f), round = 14.dp, letter = 44)
            if (count > 0) {
                Box(Modifier.align(Alignment.TopEnd).padding(7.dp).clip(CircleShape).background(sedge.accentBg).heightIn(min = 22.dp).padding(horizontal = 7.dp), contentAlignment = Alignment.Center) {
                    Text(if (count > 999) "999+" else "$count", Modifier.semantics { contentDescription = "$count $what" }, color = sedge.accentFg, style = MaterialTheme.typography.labelSmall.steady)
                }
            }
        }
        Text(x.title, Modifier.padding(top = 7.dp, start = 2.dp, end = 2.dp, bottom = 4.dp), style = MaterialTheme.typography.labelMedium, maxLines = 2, minLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun StationTile(x: Station, now: Now, modifier: Modifier = Modifier, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    val current = now.media == x.media
    Column(
        modifier.clip(RoundedCornerShape(14.dp)).combinedClickable(
            onClickLabel = if (current && now.wantsToPlay) "Pause" else "Play", onLongClickLabel = "Favorite", onLongClick = onLongClick, onClick = onClick,
        ),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Cover(x.image, x.name, Modifier.fillMaxWidth().aspectRatio(1f), round = 14.dp, letter = 34, logo = true)
            if (current) {
                Box(Modifier.matchParentSize().clip(RoundedCornerShape(14.dp)).background(Color.Black.copy(alpha = 0.45f)), contentAlignment = Alignment.Center) {
                    if (now.loading) CircularProgressIndicator(Modifier.size(24.dp), color = Color.White, strokeWidth = 2.5.dp)
                    else SongArcs(now.playing, Modifier.size(26.dp, 34.dp), color = Color.White)
                }
            }
        }
        Text(x.name, Modifier.padding(top = 6.dp, bottom = 4.dp, start = 2.dp, end = 2.dp), style = MaterialTheme.typography.labelMedium, maxLines = 2, minLines = 2, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
    }
}

@Composable
fun StationRow(x: Station, now: Now, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val current = now.media == x.media
    Row(
        modifier.fillMaxWidth().clickable(onClickLabel = if (current && now.wantsToPlay) "Pause" else "Play", onClick = onClick).padding(start = Edge, end = 8.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(x.image, x.name, Modifier.size(52.dp), round = 10.dp, letter = 22, logo = true)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Text(x.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis, color = if (current) sedge.accent else sedge.ink)
            Text(
                listOfNotNull(x.place.ifEmpty { null }, x.tags.take(2).joinToString(", ").ifEmpty { null }).joinToString("  ·  ").ifEmpty { "Radio" },
                style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (current) {
            if (now.loading) CircularProgressIndicator(Modifier.size(18.dp), color = sedge.accent, strokeWidth = 2.dp) else SongArcs(now.playing, Modifier.size(18.dp, 22.dp))
        }
        GlyphButton(
            if (x.favorite) R.drawable.ph_heart_fill else R.drawable.ph_heart, if (x.favorite) "Remove from favorites" else "Add to favorites",
            size = 22.dp, tint = if (x.favorite) sedge.accent else sedge.muted,
        ) { Act.favorite(x.key) }
    }
}

@Composable
fun SearchField(value: String, hint: String, modifier: Modifier = Modifier, onChange: (String) -> Unit, onSearch: () -> Unit) {
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    BasicTextField(
        value, onChange, modifier.fillMaxWidth(), singleLine = true,
        textStyle = MaterialTheme.typography.bodyLarge.copy(color = sedge.ink), cursorBrush = SolidColor(sedge.accent),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { keyboard?.hide(); focus.clearFocus(); onSearch() }),
        decorationBox = { field ->
            Row(Modifier.clip(RoundedCornerShape(16.dp)).background(sedge.soft).height(52.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Glyph(R.drawable.ph_magnifying_glass, null, size = 20.dp, tint = sedge.muted)
                Box(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    if (value.isEmpty()) Text(hint, color = sedge.muted, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    field()
                }
                if (value.isNotEmpty()) GlyphButton(R.drawable.ph_x, "Clear", size = 18.dp, tint = sedge.muted) { onChange("") }
            }
        },
    )
}

@Composable
fun Quiet(@DrawableRes icon: Int, title: String, text: String, modifier: Modifier = Modifier, inList: Boolean = false, actions: @Composable ColumnScope.() -> Unit = {}) {
    // A page of its own scrolls, for a phone on its side or large text; inside a list, the list does.
    Column((if (inList) modifier else modifier.verticalScroll(rememberScrollState())).fillMaxWidth().padding(horizontal = 36.dp, vertical = 44.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Glyph(icon, null, size = 38.dp, tint = sedge.accent)
        Text(title, Modifier.padding(top = 14.dp), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        Text(text, Modifier.padding(top = 6.dp, bottom = 14.dp), style = MaterialTheme.typography.bodyMedium, color = sedge.muted, textAlign = TextAlign.Center)
        actions()
    }
}

/** What to show while a page has nothing yet: a spinner, or what went wrong with a way on. */
@Composable
fun Waiting(state: Loaded<*>, modifier: Modifier = Modifier) {
    val problem = state.problem
    if (problem != null && !state.busy) {
        Quiet(R.drawable.ph_wifi_slash, "That didn't load", problem, modifier) { Pill("Try again", icon = R.drawable.ph_arrow_clockwise) { state.again() } }
    } else {
        Box(modifier.fillMaxWidth().padding(56.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = sedge.accent, strokeWidth = 3.dp) }
    }
}

@Composable
fun Rule(modifier: Modifier = Modifier) = Box(modifier.fillMaxWidth().padding(horizontal = Edge).height(1.dp).background(sedge.line.copy(alpha = 0.6f)))

/** Skip back or forward: a turning arrow with the seconds inside. */
@Composable
fun SkipButton(seconds: Int, back: Boolean, size: Dp = 56.dp, onClick: () -> Unit) {
    var turns by remember { mutableStateOf(0) }
    val turn by animateFloatAsState(turns * (if (back) -30f else 30f), tween(260, easing = FastOutSlowInEasing), finishedListener = { turns = 0 }, label = "skip")
    Box(
        Modifier.size(size).clip(CircleShape).clickable(role = Role.Button) { turns = 1; onClick() }
            .semantics(mergeDescendants = true) { contentDescription = if (back) "Back $seconds seconds" else "Forward $seconds seconds" },
        contentAlignment = Alignment.Center,
    ) {
        val ink = sedge.ink
        Canvas(Modifier.size(size * 0.66f)) {
            val s = this.size.minDimension
            val w = s * 0.066f
            val r = s / 2 - w * 1.4f
            // The arrow ends at the top, pointing the way time moves.
            val top = -90f + turn
            drawArc(ink, top + (if (back) -58f else 58f), if (back) -302f else 302f, false, Offset(center.x - r, center.y - r), Size(r * 2, r * 2), style = Stroke(w, cap = StrokeCap.Round))
            val a = Math.toRadians(top.toDouble())
            val way = a + if (back) -Math.PI / 2 else Math.PI / 2
            fun from(p: Offset, angle: Double, far: Float) = Offset(p.x + far * kotlin.math.cos(angle).toFloat(), p.y + far * kotlin.math.sin(angle).toFloat())
            val tip = from(from(center, a, r), way, s * 0.05f)
            for (side in listOf(0.75, -0.75)) drawLine(ink, tip, from(tip, way + Math.PI + side, s * 0.17f), w, StrokeCap.Round)
        }
        Text("$seconds", style = MaterialTheme.typography.labelMedium.steady, fontSize = with(LocalDensity.current) { (size * 0.21f).toSp() })
    }
}

@Suppress("unused")
val FadeDown @Composable get() = Brush.verticalGradient(listOf(Color.Transparent, sedge.page))

val ListEnd = PaddingValues(bottom = 28.dp)
