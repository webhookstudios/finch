package io.github.webhookstudios.finch.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.FinchError
import io.github.webhookstudios.finch.core.Playlist
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.play.day
import io.github.webhookstudios.finch.play.megabytes
import io.github.webhookstudios.finch.play.minutes
import kotlinx.coroutines.delay

private fun Playlist.words() = listOfNotNull(
    if (count == 1) "1 episode" else "$count episodes",
    when {
        count == 0 -> null
        unheard == 0 -> "all played"
        left > 0 -> "${minutes(left)} left"
        else -> null
    },
).joinToString("  ·  ")

@Composable
fun PlaylistsPage(go: Go) {
    val page = rememberLoaded("playlists") { Finch.get<List<Playlist>>("playlists") }
    var naming by rememberSaveable { mutableStateOf(false) }
    val list = page.value
    Column(Modifier.fillMaxSize()) {
        PageTitle("Playlists") { GlyphButton(R.drawable.ph_plus, "New playlist", tint = sedge.muted) { naming = true } }
        when {
            list == null -> Waiting(page)
            list.isEmpty() -> Quiet(R.drawable.ph_playlist, "No playlists yet", "Line up episodes from any of your shows, for a trip or a workout. One tap downloads a whole playlist.") {
                Pill("New playlist", icon = R.drawable.ph_plus, filled = true) { naming = true }
            }
            else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
                items(list, key = { it.id }) { p ->
                    Row(
                        Modifier.animateItem().fillMaxWidth().clickable { go.playlist(p.id) }.padding(start = Edge, end = 10.dp, top = 9.dp, bottom = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Mosaic(p, Modifier.size(68.dp), 12.dp, 30)
                        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
                            Text(p.name, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(p.words(), Modifier.padding(top = 2.dp), style = MaterialTheme.typography.bodySmall.steady, color = sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        if (p.count > 0) PlaylistDownload(p, small = true)
                    }
                }
            }
        }
    }
    if (naming) NameDialog("New playlist", "", "Create", { naming = false }) { go.playlist(Finch.act("playlist_new", "name" to it).text) }
}

/** The covers of the shows in a playlist: four when there are that many, otherwise the first. */
@Composable
private fun Mosaic(p: Playlist, modifier: Modifier, round: Dp, letter: Int) {
    if (p.images.size < 4) return Cover(p.images.firstOrNull().orEmpty(), if (p.images.isEmpty()) p.name else p.show, modifier, round, letter)
    Column(modifier.clip(RoundedCornerShape(round))) {
        p.images.chunked(2).forEach { two -> Row(Modifier.weight(1f)) { two.forEach { Cover(it, p.name, Modifier.weight(1f).aspectRatio(1f), 0.dp, letter / 2) } } }
    }
}

/** How much of a playlist is on the phone while it downloads: 0 to 1, or -1 while it all waits. */
@Composable
private fun rememberPart(p: Playlist): Float {
    var part by remember(p.id) { mutableStateOf(-1f) }
    LaunchedEffect(p.going, p.downloaded) {
        while (p.going.isNotEmpty()) {
            val all = runCatching { Finch.get<Map<String, Float>>("download_progress") }.getOrNull().orEmpty()
            val mine = p.going.mapNotNull { all[it] }
            // Below zero is waiting, or a size nobody gave.
            part = if (mine.all { it == -2f }) -1f else (p.downloaded + mine.sumOf { it.coerceAtLeast(0f).toDouble() }).toFloat() / p.count
            delay(600)
        }
    }
    return part
}

/** One tap downloads what's missing. Tapped again it stops, or asks before removing. */
@Composable
private fun PlaylistDownload(p: Playlist, small: Boolean) {
    val context = LocalContext.current
    var sure by rememberSaveable(p.id) { mutableStateOf(false) }
    val busy = p.going.isNotEmpty()
    val part = rememberPart(p)
    val tap = { if (p.kept) sure = true else Act.downloadPlaylist(context, p) }
    val words = when {
        busy -> if (part < 0) "Waiting to download" else "${p.downloaded} of ${p.count} downloaded"
        p.kept -> "Downloaded"
        else -> "Download"
    }
    val ring = @Composable { size: Dp ->
        if (part < 0) CircularProgressIndicator(Modifier.size(size), color = sedge.muted, strokeWidth = 2.dp)
        else {
            val p1 by animateFloatAsState(part, label = "playlist")
            CircularProgressIndicator({ p1 }, Modifier.size(size), color = sedge.accent, strokeWidth = 2.5.dp, trackColor = sedge.line)
        }
    }
    if (small) {
        Box(
            Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = tap)
                .semantics(mergeDescendants = true) { contentDescription = "${p.name}: $words. ${if (busy) "Stop" else if (p.kept) "Remove downloads" else "Download all"}" },
            contentAlignment = Alignment.Center,
        ) { if (busy) ring(24.dp) else Glyph(if (p.kept) R.drawable.ph_download_simple_fill else R.drawable.ph_download_simple, null, size = 24.dp, tint = if (p.kept) sedge.accent else sedge.muted) }
    } else {
        Box(Modifier.clip(CircleShape).clickable(role = Role.Button, onClickLabel = if (busy) "Stop" else null, onClick = tap).heightIn(min = 48.dp), contentAlignment = Alignment.Center) {
            Row(
                Modifier.clip(CircleShape).background(sedge.soft).heightIn(min = 40.dp).padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (busy) ring(18.dp) else Glyph(if (p.kept) R.drawable.ph_check else R.drawable.ph_download_simple, null, size = 20.dp, tint = if (p.kept) sedge.accent else sedge.ink)
                Text(if (!busy && !p.kept && p.need_bytes > 1_000_000) "Download, ${megabytes(p.need_bytes)}" else words, style = MaterialTheme.typography.labelLarge.steady, maxLines = 1)
            }
        }
    }
    if (sure) Ask("Remove the downloads?", "The episodes stay in ${p.name} and play from the internet.", "Remove", { sure = false }) { Act.removePlaylistDownloads(context, p) }
}

@Composable
fun PlaylistPage(id: String, go: Go) {
    val page = rememberLoaded("playlist:$id") { Finch.get<Playlist>("playlist", "id" to id) }
    val now by rememberNow()
    val context = LocalContext.current
    var menu by remember { mutableStateOf(false) }
    var naming by rememberSaveable { mutableStateOf(false) }
    var sure by rememberSaveable { mutableStateOf(false) }
    val p = page.value
    Column(Modifier.fillMaxSize()) {
        BackBar("", go) {
            if (p != null) {
                GlyphButton(R.drawable.ph_plus, "Add episodes") { go.to("playlist-add?id=$id") }
                Box {
                    GlyphButton(R.drawable.ph_dots_three_vertical, "More") { menu = true }
                    DropdownMenu(menu, { menu = false }) {
                        val item = @Composable { text: String, icon: Int, run: () -> Unit -> DropdownMenuItem({ Text(text, style = MaterialTheme.typography.bodyMedium) }, { menu = false; run() }, leadingIcon = { Glyph(icon, null, size = 20.dp, tint = sedge.muted) }) }
                        item("Rename", R.drawable.ph_pencil_simple) { naming = true }
                        if (p.count > 1) {
                            item("Newest first", R.drawable.ph_sort_descending) { Act.sortPlaylist(p, true) }
                            item("Oldest first", R.drawable.ph_sort_ascending) { Act.sortPlaylist(p, false) }
                        }
                        if (p.unheard < p.count) item("Take out played episodes", R.drawable.ph_check_circle) {
                            val left = p.items.filter { !it.played }.map { it.id }
                            Act.arrange(p, left, if (p.count - left.size == 1) "1 episode taken out" else "${p.count - left.size} episodes taken out")
                        }
                        item("Delete playlist", R.drawable.ph_trash) { sure = true }
                    }
                }
            }
        }
        when {
            p == null -> Waiting(page)
            p.count == 0 -> Column {
                Text(p.name, Modifier.padding(horizontal = Edge).semantics { heading() }, style = MaterialTheme.typography.headlineSmall)
                Quiet(R.drawable.ph_playlist, "Nothing in it yet", "Pick episodes here, or open any episode and tap Add to playlist.") { Pill("Add episodes", icon = R.drawable.ph_plus, filled = true) { go.to("playlist-add?id=$id") } }
            }
            else -> OrderedEpisodes(p.items, onMove = { _, _, all -> Act.arrange(p, all) }, top = { item("top") { Top(p) } }) { e, modifier, handle ->
                EpisodeRow(
                    e, now, modifier, onOpen = { go.episode(e.id) }, onDownload = { Act.download(context, e) }, media = "${p.media}/${e.id}",
                    aside = { GlyphButton(R.drawable.ph_x, "Take out of ${p.name}", size = 19.dp, tint = sedge.muted) { Act.arrange(p, p.items.map { it.id } - e.id, "Taken out of ${p.name}") } },
                    trailing = handle,
                )
            }
        }
    }
    if (naming && p != null) NameDialog("Rename playlist", p.name, "Save", { naming = false }) { Finch.act("playlist_rename", "id" to id, "name" to it) }
    if (sure && p != null) Ask(
        "Delete ${p.name}?", if (p.downloaded > 0) "Its episodes stay in their shows, and what's downloaded stays in Downloads." else "Its episodes stay in their shows.", "Delete", { sure = false },
    ) { go.back(); Act.deletePlaylist(p) }
}

@Composable
private fun Top(p: Playlist) {
    Column(Modifier.padding(horizontal = Edge)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Mosaic(p, Modifier.size(104.dp), 18.dp, 46)
            Column(Modifier.padding(start = 18.dp)) {
                Text(p.name, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
                Text(p.words(), Modifier.padding(top = 4.dp), style = MaterialTheme.typography.bodySmall.steady, color = sedge.muted)
            }
        }
        Row(Modifier.padding(top = 10.dp, bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Pill(if (p.unheard == 0) "Play again" else "Play", icon = R.drawable.ph_play_fill, filled = true) { PlayerLink.play(p.media) }
            PlaylistDownload(p, small = false)
        }
    }
}

/** Picks episodes from every show at once, newest first. */
@Composable
fun AddEpisodesPage(id: String, go: Go) {
    val p = rememberLoaded("playlist:$id") { Finch.get<Playlist>("playlist", "id" to id) }.value
    var typed by rememberSaveable { mutableStateOf("") }
    var asked by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(typed) {
        if (typed.isNotEmpty()) delay(200)
        asked = typed.trim()
    }
    val page = rememberLoaded("newest:$asked") { Finch.get<List<Episode>>("newest", "q" to asked) }
    val context = LocalContext.current
    val list = page.value
    val inside = p?.items.orEmpty().map { it.id }.toSet()
    Column(Modifier.fillMaxSize()) {
        BackBar(if (p == null) "" else "Add to ${p.name}", go) { QuietButton("Done") { go.back() } }
        SearchField(typed, "Find an episode or a show", Modifier.padding(horizontal = Edge, vertical = 4.dp), { typed = it }) {}
        when {
            list == null || p == null -> Waiting(page)
            list.isEmpty() && asked.isEmpty() -> Quiet(R.drawable.ph_squares_four, "No shows yet", "Subscribe to a show, then add its episodes here.") { Pill("Find shows", icon = R.drawable.ph_magnifying_glass, filled = true) { go.tab(Tab.Discover) } }
            list.isEmpty() -> Quiet(R.drawable.ph_magnifying_glass, "No episodes match", "Try fewer words.")
            else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
                items(list, key = { it.id }) { e ->
                    val here = e.id in inside
                    Row(
                        Modifier.fillMaxWidth().clickable(onClickLabel = if (here) "Take out" else "Add", role = Role.Checkbox) {
                            if (here) Act.arrange(p, p.items.map { it.id } - e.id) else doing { Act.addTo(context, id, listOf(e.id)) }
                        }.semantics { toggleableState = ToggleableState(here) }.padding(start = Edge, end = Edge, top = 9.dp, bottom = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Cover(e.image, e.show, Modifier.size(52.dp), round = 10.dp, letter = 22)
                        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
                            Text(e.title, style = MaterialTheme.typography.titleSmall, color = if (e.played) sedge.muted else sedge.ink, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(
                                listOfNotNull(e.show, day(e.date).ifEmpty { null }, if (e.duration > 0) minutes(e.duration) else null).joinToString("  ·  "),
                                style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Glyph(if (here) R.drawable.ph_check_circle_fill else R.drawable.ph_plus_circle, null, size = 26.dp, tint = if (here) sedge.accent else sedge.muted)
                    }
                }
            }
        }
    }
}

/** Which playlists an episode is in, each one tap to change. */
@Composable
fun PlaylistSheet(episode: String, onClose: () -> Unit) {
    val page = rememberLoaded("playlists-with:$episode") { Finch.get<List<Playlist>>("playlists", "episode" to episode) }
    var naming by rememberSaveable { mutableStateOf(false) }
    val context = LocalContext.current
    ModalBottomSheet(onClose, containerColor = sedge.popover) {
        LazyColumn(contentPadding = ListEnd) {
            item { Text("Add to playlist", Modifier.fillMaxWidth().padding(bottom = 6.dp).semantics { heading() }, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center) }
            items(page.value.orEmpty(), key = { it.id }) { p ->
                Row(
                    Modifier.fillMaxWidth().clickable(role = Role.Checkbox) {
                        doing {
                            if (p.has) Finch.act("playlist_set", "id" to p.id, "episodes" to Finch.get<Playlist>("playlist", "id" to p.id).items.map { it.id } - episode)
                            else Act.addTo(context, p.id, listOf(episode))
                        }
                    }.semantics { toggleableState = ToggleableState(p.has) }.padding(horizontal = 24.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Mosaic(p, Modifier.size(46.dp), 10.dp, 20)
                    Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
                        Text(p.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(p.words(), style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 1)
                    }
                    Glyph(if (p.has) R.drawable.ph_check_circle_fill else R.drawable.ph_plus_circle, null, size = 26.dp, tint = if (p.has) sedge.accent else sedge.muted)
                }
            }
            item {
                Row(Modifier.fillMaxWidth().clickable { naming = true }.padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(46.dp).clip(RoundedCornerShape(10.dp)).background(sedge.soft), contentAlignment = Alignment.Center) { Glyph(R.drawable.ph_plus, null, size = 22.dp) }
                    Text("New playlist", Modifier.padding(horizontal = 14.dp), style = MaterialTheme.typography.titleSmall)
                }
            }
        }
    }
    if (naming) NameDialog("New playlist", "", "Create", { naming = false }) { Act.addTo(context, Finch.act("playlist_new", "name" to it).text, listOf(episode)) }
}
