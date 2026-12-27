package io.github.webhookstudios.finch.ui

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.core.net.toUri
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Downloaded
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.play.megabytes
import io.github.webhookstudios.finch.work.Jobs
import kotlinx.coroutines.delay

val SHOW_SORTS = listOf("az" to "Name, A to Z", "za" to "Name, Z to A", "recent" to "Recently updated", "left" to "Most left to play")
val BADGES = listOf("new" to "New episodes", "left" to "Episodes left to play")

private fun List<Show>.sorted(by: String): List<Show> {
    val names = sortedBy { it.title.lowercase() }
    return when (by) {
        "za" -> names.reversed()
        "recent" -> names.sortedByDescending { it.newest }
        "left" -> names.sortedByDescending { it.left }
        else -> names
    }
}

@Composable
fun ShowsPage(go: Go) {
    val shows = rememberLoaded("shows") { Finch.get<List<Show>>("shows") }
    val s = rememberSettings()
    var sorting by remember { mutableStateOf(false) }
    val list = remember(shows.value, s.show_sort) { shows.value?.sorted(s.show_sort) }
    Column(Modifier.fillMaxSize()) {
        PageTitle("Shows") {
            if (!list.isNullOrEmpty()) GlyphButton(R.drawable.ph_sort_ascending, "Sort", tint = sedge.muted) { sorting = true }
            GlyphButton(R.drawable.ph_queue, "Up Next", tint = sedge.muted) { go.to("queue") }
            GlyphButton(R.drawable.ph_download_simple, "Downloads", tint = sedge.muted) { go.to("downloads") }
        }
        when {
            list == null -> Waiting(shows)
            list.isEmpty() -> Quiet(R.drawable.ph_squares_four, "No shows yet", "Shows you subscribe to are kept here.") {
                Pill("Find shows", icon = R.drawable.ph_magnifying_glass, filled = true) { go.tab(Tab.Discover) }
                ImportButton()
            }
            else -> ShowGrid(list, s.show_sort) { x, modifier -> if (s.show_badge == "left") ShowTile(x, x.left, "left to play", modifier) { go.show(x.feed) } else ShowTile(x, x.fresh, "new", modifier) { go.show(x.feed) } }
        }
    }
    if (sorting) ModalBottomSheet({ sorting = false }, containerColor = sedge.popover) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 20.dp)) {
            val title = @Composable { text: String -> Text(text, Modifier.fillMaxWidth().padding(bottom = 6.dp), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center) }
            title("Sort shows")
            SHOW_SORTS.forEach { (id, name) -> PickRow(name, id == s.show_sort) { sorting = false; doing { Finch.set("show_sort" to id) } } }
            Spacer(Modifier.height(14.dp))
            title("Number on covers")
            BADGES.forEach { (id, name) -> PickRow(name, id == s.show_badge) { sorting = false; doing { Finch.set("show_badge" to id) } } }
        }
    }
}

@Composable
private fun ShowGrid(list: List<Show>, sort: String, tile: @Composable (Show, Modifier) -> Unit) {
    val state = rememberLazyGridState()
    // In a new order, start again from the top.
    var was by rememberSaveable { mutableStateOf(sort) }
    LaunchedEffect(sort) { if (was != sort) { was = sort; state.scrollToItem(0) } }
    LazyVerticalGrid(
        GridCells.Adaptive(104.dp), Modifier.fillMaxSize(), state, contentPadding = PaddingValues(start = Edge, end = Edge, top = 8.dp, bottom = 28.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(list, key = { it.feed }) { tile(it, Modifier.animateItem()) }
    }
}

@Composable
fun BackBar(title: String, go: Go, actions: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(start = 6.dp, end = 8.dp, top = 6.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphButton(R.drawable.ph_arrow_left, "Back") { go.back() }
        Text(title, Modifier.weight(1f).padding(start = 6.dp).semantics { heading() }, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        actions()
    }
}

@Composable
fun ShowPage(feed: String, go: Go) {
    val page = rememberLoaded("show:$feed") { Finch.get<Show>("show", "feed" to feed) }
    val now by rememberNow()
    val settings = rememberSettings()
    val context = LocalContext.current
    var menu by remember { mutableStateOf(false) }
    var finding by rememberSaveable { mutableStateOf(false) }
    var words by rememberSaveable { mutableStateOf("") }
    var sure by rememberSaveable { mutableStateOf(false) }
    var played by rememberSaveable { mutableStateOf(false) }
    val x = page.value
    val heard = x != null && x.items.isNotEmpty() && x.items.all { it.played }
    BackHandler(finding) { finding = false; words = "" }
    Column(Modifier.fillMaxSize()) {
        BackBar("", go) {
            if (x != null && x.items.size > 8) GlyphButton(R.drawable.ph_magnifying_glass, "Find an episode", size = 22.dp) { finding = !finding; words = "" }
            if (x != null) Box {
                GlyphButton(R.drawable.ph_dots_three_vertical, "More") { menu = true }
                DropdownMenu(menu, { menu = false }) {
                    val item = @Composable { text: String, icon: Int, run: () -> Unit -> DropdownMenuItem({ Text(text, style = MaterialTheme.typography.bodyMedium) }, { menu = false; run() }, leadingIcon = { Glyph(icon, null, size = 20.dp, tint = sedge.muted) }) }
                    val switch = @Composable { text: String, icon: Int, on: Boolean, run: () -> Unit ->
                        DropdownMenuItem(
                            { Text(text, style = MaterialTheme.typography.bodyMedium) }, { menu = false; run() }, Modifier.semantics { toggleableState = ToggleableState(on) },
                            leadingIcon = { Glyph(icon, null, size = 20.dp, tint = sedge.muted) }, trailingIcon = { if (on) Glyph(R.drawable.ph_check, null, size = 18.dp, tint = sedge.accent) },
                        )
                    }
                    if (x.subscribed) {
                        item("Check for new episodes", R.drawable.ph_arrows_clockwise) { doing { val r = Jobs.refresh(context, feed); say(if (r.new == 0) "No new episodes" else "${r.new} new") } }
                        item(if (heard) "Mark all as not played" else "Mark all as played", R.drawable.ph_check_circle) { sure = true }
                        switch("Download new episodes", R.drawable.ph_download_simple, x.auto) { Act.autoShow(x, !x.auto) }
                    }
                    switch("Hide played episodes", R.drawable.ph_eye_slash, settings.hide_played) { doing { Finch.set("hide_played" to !settings.hide_played) } }
                    if (x.link.startsWith("http")) item("Open website", R.drawable.ph_arrow_square_out) { open(context, x.link) }
                    item("Share", R.drawable.ph_share_network) { share(context, x.title, x.link.ifEmpty { x.feed }) }
                    if (x.subscribed) item("Unsubscribe", R.drawable.ph_trash) { Act.unsubscribe(feed, x.title) }
                }
            }
        }
        if (x == null) {
            Waiting(page)
            return
        }
        if (finding) {
            val focus = remember { FocusRequester() }
            LaunchedEffect(Unit) { focus.requestFocus() }
            SearchField(words, "Find in ${x.title}", Modifier.padding(horizontal = Edge, vertical = 4.dp).focusRequester(focus), { words = it }) {}
        }
        // With played ones hidden, "all" means all that's left, and they get a filter of their own.
        val hiding = settings.hide_played
        val filter = if (hiding && played) "played" else settings.episode_filter.takeIf { it != "all" || !hiding } ?: "unplayed"
        val list = remember(x.items, filter, hiding, words) {
            if (words.isNotBlank()) {
                val each = words.trim().split(Regex("\\s+"))
                x.items.filter { e -> each.all { e.title.contains(it, ignoreCase = true) } }
            } else when (filter) {
                "unplayed" -> x.items.filter { !it.played }
                "played" -> x.items.filter { it.played }
                "downloaded" -> x.items.filter { (it.downloaded || it.downloading != null) && !(hiding && it.played) }
                else -> x.items
            }
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
            if (!finding) item("about") { About(x) }
            val resume = if (finding) null else x.items.firstOrNull { it.id == x.resume }
            if (resume != null) item("resume") { GoingCard(resume, now, Modifier.animateItem().fillMaxWidth().padding(start = Edge, end = Edge, top = 14.dp, bottom = 4.dp), resume = true) { go.episode(resume.id) } }
            if (!finding) item("filter") {
                Row(Modifier.padding(start = Edge, top = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOfNotNull(if (hiding) null else "all" to "All", "unplayed" to "Not played", "downloaded" to "Downloaded", if (hiding) "played" to "Played" else null).forEach { (id, name) ->
                        Choice(name, filter == id) {
                            // Looking at the played ones is for now, not for every show from here on.
                            played = id == "played"
                            if (!played) doing { Finch.set("episode_filter" to id) }
                        }
                    }
                }
            }
            if (list.isEmpty() && words.isNotBlank()) item("none") { Quiet(R.drawable.ph_magnifying_glass, "No episodes match", "Try fewer words.", inList = true) }
            else if (list.isEmpty()) item("none") {
                when (filter) {
                    "downloaded" -> Quiet(R.drawable.ph_download_simple, "Nothing downloaded", "Downloaded episodes play without a connection.", inList = true)
                    "played" -> Quiet(R.drawable.ph_check_circle, "Nothing played yet", "Episodes you've heard are kept here.", inList = true)
                    else -> Quiet(R.drawable.ph_check_circle, "Nothing here", "Every episode has been played.", inList = true)
                }
            }
            itemsIndexed(list, key = { _, e -> e.id }) { i, e ->
                Column(Modifier.animateItem()) {
                    if (i > 0) Rule()
                    EpisodeRow(e, now, cover = false, onOpen = { go.episode(e.id) }, onDownload = { Act.download(context, e) }) { PlayedMark(e) }
                }
            }
        }
    }
    if (sure && x != null) {
        if (heard) Ask("Mark all as not played?", "All ${x.items.size} episodes of ${x.title} will show as not played.", "Mark all", { sure = false }) { Act.allPlayed(feed, false) }
        else {
            val left = x.items.filter { !it.played }
            val started = left.count { it.started }
            val going = if (settings.remove_after == 0) x.items.count { it.downloaded && !it.played } else 0
            Ask(
                "Mark all as played?",
                listOfNotNull(
                    if (left.size == 1) "One episode of ${x.title} will be marked as played." else "${left.size} episodes of ${x.title} will be marked as played.",
                    if (started > 0) "That includes ${if (started == 1) "one" else "$started"} you've started." else null,
                    if (going > 0) "${if (going == 1) "One download" else "$going downloads"} will be removed, as you chose in Download settings." else null,
                ).joinToString(" "),
                "Mark all", { sure = false },
            ) { Act.allPlayed(feed, true) }
        }
    }
}

@Composable
private fun About(x: Show) {
    var all by rememberSaveable(x.feed) { mutableStateOf(false) }
    Column(Modifier.padding(horizontal = Edge)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Cover(x.image, x.title, Modifier.size(124.dp), round = 18.dp, letter = 52)
            Column(Modifier.padding(start = 18.dp)) {
                Text(x.title, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall, maxLines = 4, overflow = TextOverflow.Ellipsis)
                if (x.author.isNotEmpty()) Text(x.author, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        Row(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            if (x.subscribed) Pill("Subscribed", icon = R.drawable.ph_check) { Act.unsubscribe(x.feed, x.title) }
            else Pill(if (x.feed in Act.joining) "Adding…" else "Subscribe", icon = R.drawable.ph_plus, filled = true) { Act.subscribe(x.feed, x.title) }
            Text(if (x.auto) "${x.items.size} episodes. New ones download." else "${x.items.size} episodes", style = MaterialTheme.typography.bodySmall.steady, color = sedge.muted)
        }
        if (x.description.isNotEmpty()) {
            Text(
                if (all) x.description else x.description.replace(Regex("\\s+"), " "), Modifier.clickable(onClickLabel = if (all) "Show less" else "Show more") { all = !all }.animateContentSize().padding(vertical = 8.dp),
                style = MaterialTheme.typography.bodyMedium, color = sedge.muted, maxLines = if (all) Int.MAX_VALUE else 3, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

fun open(context: android.content.Context, link: String) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, link.toUri())) }.onFailure { say("No app on this phone opens that link.") }
}

fun share(context: android.content.Context, title: String, link: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_TEXT, "$title\n$link")
    context.startActivity(Intent.createChooser(send, null))
}

/** Downloads by show, laid out like the Shows page. Shows without any aren't there. */
@Composable
fun DownloadsPage(go: Go) {
    val page = rememberLoaded("downloaded") { Finch.get<Downloaded>("downloaded") }
    val sort = rememberSettings().show_sort
    val shows = remember(page.value, sort) { page.value?.episodes?.groupBy { it.from }?.map { (feed, e) -> Show(feed, e[0].show, image = e[0].show_image, episodes = e.size, left = e.count { !it.played }, newest = e.maxOf { it.date }) }?.sorted(sort) }
    Column(Modifier.fillMaxSize()) {
        BackBar("Downloads", go) {
            page.value?.bytes?.takeIf { it > 0 }?.let { Text(megabytes(it), Modifier.padding(end = 4.dp), style = MaterialTheme.typography.bodySmall, color = sedge.muted) }
            GlyphButton(R.drawable.ph_gear_six, "Download settings", size = 22.dp, tint = sedge.muted) { go.to("download-settings") }
        }
        when {
            shows == null -> Waiting(page)
            shows.isEmpty() -> Quiet(R.drawable.ph_download_simple, "Nothing downloaded", "Download an episode to hear it without a connection. Handy for flights, and for drives with poor signal.")
            else -> ShowGrid(shows, sort) { x, modifier -> ShowTile(x, x.episodes, "downloaded", modifier) { go.downloaded(x.feed) } }
        }
    }
}

/** The show an episode belongs to, also when there's no subscription to it. */
private val Episode.from get() = feed.ifEmpty { show }

/** A show's page with only what's downloaded, or on its way. */
@Composable
fun DownloadedShowPage(feed: String, go: Go) {
    val page = rememberLoaded("downloaded") { Finch.get<Downloaded>("downloaded") }
    val now by rememberNow()
    val context = LocalContext.current
    val list = remember(page.value) { page.value?.episodes?.filter { it.from == feed }?.sortedByDescending { it.date } }
    // Stays up when the last one is removed.
    var show by rememberSaveable { mutableStateOf("") }
    var image by rememberSaveable { mutableStateOf("") }
    list?.firstOrNull()?.let { SideEffect { show = it.show; image = it.show_image } }
    Column(Modifier.fillMaxSize()) {
        BackBar("Downloads", go)
        if (list == null) return@Column Waiting(page)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
            item("about") {
                Row(Modifier.padding(horizontal = Edge).padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    val e = list.firstOrNull()
                    Cover(e?.show_image ?: image, e?.show ?: show, Modifier.size(124.dp), round = 18.dp, letter = 52)
                    Column(Modifier.padding(start = 18.dp)) {
                        Text(e?.show ?: show, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
                        if (list.isNotEmpty()) Text(if (list.size == 1) "1 episode downloaded" else "${list.size} episodes downloaded", Modifier.padding(top = 4.dp), style = MaterialTheme.typography.bodySmall.steady, color = sedge.muted)
                        if (feed.startsWith("http")) QuietButton("All episodes", Modifier.offset(x = (-12).dp)) { go.show(feed) }
                    }
                }
            }
            if (list.isEmpty()) item("none") { Quiet(R.drawable.ph_download_simple, "Nothing downloaded", "Downloaded episodes play without a connection.", inList = true) }
            itemsIndexed(list, key = { _, e -> e.id }) { i, e ->
                Column(Modifier.animateItem()) {
                    if (i > 0) Rule()
                    EpisodeRow(e, now, cover = false, onOpen = { go.episode(e.id) }, onDownload = { Act.download(context, e) }) { PlayedMark(e) }
                }
            }
        }
    }
}

@Composable
fun QueuePage(go: Go) {
    val page = rememberLoaded("queue") { Finch.get<List<Episode>>("queue") }
    val now by rememberNow()
    val context = LocalContext.current
    val list = page.value.orEmpty()
    Column(Modifier.fillMaxSize()) {
        BackBar("Up Next", go) { if (list.isNotEmpty()) QuietButton("Clear") { doing {
            val before = list.map { it.id }
            Finch.act("clear_queue")
            say("Up Next cleared", "Undo") { before.forEach { Finch.act("enqueue", "id" to it) } }
        } } }
        when {
            page.value == null -> Waiting(page)
            list.isEmpty() -> Quiet(R.drawable.ph_queue, "Up Next is empty", "Add episodes to line them up. They play one after another.")
            else -> OrderedEpisodes(list, onMove = { id, by, _ -> doing { Finch.act("move", "id" to id, "by" to by) } }) { e, modifier, handle ->
                EpisodeRow(e, now, modifier, onOpen = { go.episode(e.id) }, onDownload = { Act.download(context, e) }, trailing = handle)
            }
        }
    }
}

/**
 * Episodes in an order that's changed by dragging the handle at the end of a row. [onMove] gets
 * the one that moved, by how many places, and the whole new order.
 */
@Composable
fun OrderedEpisodes(
    episodes: List<Episode>, onMove: (String, Int, List<String>) -> Unit, top: LazyListScope.() -> Unit = {},
    row: @Composable (Episode, Modifier, @Composable () -> Unit) -> Unit,
) {
    val touch = LocalHapticFeedback.current
    val list = remember { mutableStateListOf<Episode>().apply { addAll(episodes) } }
    var held by remember { mutableStateOf<String?>(null) }
    var from by remember { mutableStateOf(0) }
    var shift by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(episodes) { if (held == null) { list.clear(); list.addAll(episodes) } }
    val state = rememberLazyListState()
    val current by rememberUpdatedState(onMove)
    LazyColumn(Modifier.fillMaxSize(), state, contentPadding = ListEnd) {
        top()
        itemsIndexed(list, key = { _, e -> e.id }) { i, e ->
            val mine = held == e.id
            val move = { by: Int -> current(e.id, by, list.map { it.id }.toMutableList().apply { add((i + by).coerceIn(0, size - 1), removeAt(i)) }) }
            row(
                e,
                (if (mine) Modifier else Modifier.animateItem()).zIndex(if (mine) 1f else 0f).graphicsLayer { translationY = if (mine) shift else 0f; alpha = if (mine) 0.92f else 1f }.semantics {
                    customActions = listOfNotNull(
                        if (i > 0) CustomAccessibilityAction("Move up") { move(-1); true } else null,
                        if (i < list.size - 1) CustomAccessibilityAction("Move down") { move(1); true } else null,
                    )
                },
            ) {
                Box(
                    Modifier.size(48.dp).pointerInput(e.id) {
                        detectDragGestures(
                            onDragStart = {
                                held = e.id
                                from = list.indexOfFirst { it.id == e.id }
                                shift = 0f
                                touch.performHapticFeedback(HapticFeedbackType.LongPress)
                            },
                            onDragEnd = {
                                val by = list.indexOfFirst { it.id == e.id } - from
                                held = null
                                shift = 0f
                                if (by != 0) current(e.id, by, list.map { it.id })
                            },
                            onDragCancel = { held = null; shift = 0f },
                        ) { change, amount ->
                            change.consume()
                            shift += amount.y
                            val at = list.indexOfFirst { it.id == e.id }
                            val place = state.layoutInfo.visibleItemsInfo.firstOrNull { it.key == e.id } ?: return@detectDragGestures
                            // Swap once the row is more than halfway over its neighbor.
                            if (shift > place.size / 2f && at < list.size - 1) {
                                list.add(at + 1, list.removeAt(at))
                                shift -= place.size
                            } else if (shift < -place.size / 2f && at > 0) {
                                list.add(at - 1, list.removeAt(at))
                                shift += place.size
                            }
                        }
                    },
                    contentAlignment = Alignment.Center,
                ) { Glyph(R.drawable.ph_dots_six_vertical, "Drag to reorder", size = 22.dp, tint = sedge.muted) }
            }
        }
    }
}
