package io.github.webhookstudios.finch.ui

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.AnchoredDraggableDefaults
import androidx.compose.foundation.gestures.AnchoredDraggableState
import androidx.compose.foundation.gestures.DraggableAnchors
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.anchoredDraggable
import androidx.compose.foundation.gestures.animateTo
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import io.github.webhookstudios.finch.R
import kotlinx.coroutines.launch

enum class Tab(val route: String, val label: String, @DrawableRes val icon: Int, @DrawableRes val chosen: Int) {
    Listen("listen", "Listen", R.drawable.ph_headphones, R.drawable.ph_headphones_fill),
    Shows("shows", "Shows", R.drawable.ph_squares_four, R.drawable.ph_squares_four_fill),
    Playlists("playlists", "Playlists", R.drawable.ph_playlist, R.drawable.ph_playlist_fill),
    Discover("discover", "Discover", R.drawable.ph_magnifying_glass, R.drawable.ph_magnifying_glass_fill),
    Radio("radio", "Radio", R.drawable.ph_radio, R.drawable.ph_radio_fill),
}

/** Where a screen can send a person. */
class Go(private val nav: NavHostController, val episode: (String) -> Unit) {
    /** Only what's downloaded of a show. */
    fun downloaded(feed: String) = nav.navigate("downloaded?feed=${android.net.Uri.encode(feed)}") { launchSingleTop = true }
    fun show(feed: String) = nav.navigate("show?feed=${android.net.Uri.encode(feed)}") { launchSingleTop = true }
    fun playlist(id: String) = to("playlist?id=$id")
    fun to(route: String) = nav.navigate(route) { launchSingleTop = true }
    fun back() {
        nav.popBackStack()
    }

    /** Told of a tab as it's picked: it may open on a page further in, where it was left. */
    var onTab: (Tab) -> Unit = {}

    fun tab(t: Tab) {
        onTab(t)
        nav.navigate(t.route) {
            popUpTo(nav.graph.findStartDestination().id) { saveState = true }
            launchSingleTop = true
            restoreState = true
        }
    }
}

enum class Sheet { Closed, Open }

@Composable
fun App() {
    val nav = rememberNavController()
    var details by rememberSaveable { mutableStateOf<String?>(null) }
    val go = remember(nav) { Go(nav) { details = it } }
    val now by rememberNow()
    val scope = rememberCoroutineScope()
    val bars = remember { SnackbarHostState() }
    // Kept through turning the phone, so the full player stays open.
    val sheet = rememberSaveable(saver = AnchoredDraggableState.Saver<Sheet>()) { AnchoredDraggableState(Sheet.Closed) }
    val fling = AnchoredDraggableDefaults.flingBehavior(sheet)
    fun open() {
        scope.launch { sheet.animateTo(Sheet.Open, tween(320)) }
    }
    fun close() {
        scope.launch { sheet.animateTo(Sheet.Closed, tween(260)) }
    }

    LaunchedEffect(Unit) {
        for (n in notices) {
            bars.currentSnackbarData?.dismiss()
            launch {
                val r = bars.showSnackbar(n.text, n.action, duration = if (n.action != null) SnackbarDuration.Long else SnackbarDuration.Short)
                if (r == SnackbarResult.ActionPerformed) n.run?.let(::doing)
            }
        }
    }
    val request by MainActivity.requests.collectAsStateWithLifecycle()
    LaunchedEffect(request, now.active) {
        when (val r = request) {
            is Request.Feed -> go.show(r.url)
            Request.Playing -> if (now.active) open() else return@LaunchedEffect
            null -> return@LaunchedEffect
        }
        MainActivity.requests.value = null
    }
    var wasActive by remember { mutableStateOf(false) }
    LaunchedEffect(now.active) {
        if (wasActive && !now.active && sheet.currentValue == Sheet.Open) close()
        wasActive = now.active
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(sedge.page)) {
        val wide = maxWidth >= 640.dp
        val tall = constraints.maxHeight.toFloat()
        LaunchedEffect(tall) {
            sheet.updateAnchors(DraggableAnchors { Sheet.Closed at tall; Sheet.Open at 0f }, sheet.currentValue)
        }
        val drag = Modifier.anchoredDraggable(sheet, Orientation.Vertical, flingBehavior = fling)
        val showing by remember { derivedStateOf { !sheet.offset.isNaN() && sheet.offset < tall - 1 } }
        val entry by nav.currentBackStackEntryAsState()
        val route = entry?.destination?.route.orEmpty()
        var tab by rememberSaveable { mutableStateOf(Tab.Listen) }
        LaunchedEffect(route) { Tab.entries.firstOrNull { it.route == route }?.let { tab = it } }
        SideEffect { go.onTab = { tab = it } }
        // Pressing the tab you're on goes back to its first page.
        val pick: (Tab) -> Unit = { if (it == tab && route != it.route) nav.popBackStack(it.route, false) else if (it != tab) go.tab(it) }

        if (wide) {
            Row(Modifier.fillMaxSize()) {
                Rail(tab, pick)
                Column(Modifier.weight(1f).windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.End))) {
                    Pages(nav, go, Modifier.weight(1f))
                    AnimatedVisibility(now.active, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                        Box(Modifier.background(sedge.bar).windowInsetsPadding(WindowInsets.navigationBars)) { MiniPlayer(now, drag, ::open) }
                    }
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                Pages(nav, go, Modifier.weight(1f))
                Column(Modifier.fillMaxWidth().background(sedge.bar)) {
                    AnimatedVisibility(now.active, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) { MiniPlayer(now, drag, ::open) }
                    TabBar(tab, pick)
                }
            }
        }

        if (showing) {
            Box(Modifier.offset { IntOffset(0, sheet.requireOffset().toInt().coerceAtLeast(0)) }) {
                NowPlaying(now, drag, open = sheet.targetValue == Sheet.Open, onClose = ::close, onShow = { close(); go.show(it) }, onEpisode = { details = it }, onQueue = { close(); go.to("queue") })
            }
        }
        // Above the full player, so a notice is seen there too.
        Notices(
            bars,
            Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = if (showing) 12.dp else if (wide) 72.dp else if (now.active) 136.dp else 72.dp),
        )
        details?.let { id -> EpisodeSheet(id, now, bars, onShow = { close(); details = null; go.show(it) }, onClose = { details = null }) }
    }
}

@Composable
fun Notices(bars: SnackbarHostState, modifier: Modifier = Modifier) = SnackbarHost(bars, modifier.widthIn(max = 520.dp)) {
    Snackbar(it, shape = RoundedCornerShape(14.dp), actionColor = MaterialTheme.colorScheme.inversePrimary)
}

@Composable
private fun Pages(nav: NavHostController, go: Go, modifier: Modifier) {
    NavHost(
        nav, Tab.Listen.route, modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.statusBars),
        enterTransition = { fadeIn(tween(180, delayMillis = 40)) }, exitTransition = { fadeOut(tween(90)) },
    ) {
        composable(Tab.Listen.route) { ListenPage(go) }
        composable(Tab.Shows.route) { ShowsPage(go) }
        composable(Tab.Discover.route) { DiscoverPage(go) }
        composable(Tab.Radio.route) { RadioPage() }
        composable("show?feed={feed}", listOf(navArgument("feed") { type = NavType.StringType })) { ShowPage(it.arguments?.getString("feed").orEmpty(), go) }
        composable(Tab.Playlists.route) { PlaylistsPage(go) }
        composable("playlist?id={id}", listOf(navArgument("id") { type = NavType.StringType })) { PlaylistPage(it.arguments?.getString("id").orEmpty(), go) }
        composable("playlist-add?id={id}", listOf(navArgument("id") { type = NavType.StringType })) { AddEpisodesPage(it.arguments?.getString("id").orEmpty(), go) }
        composable("queue") { QueuePage(go) }
        composable("downloads") { DownloadsPage(go) }
        composable("downloaded?feed={feed}", listOf(navArgument("feed") { type = NavType.StringType })) { DownloadedShowPage(it.arguments?.getString("feed").orEmpty(), go) }
        composable("settings") { SettingsPage(go) }
        composable("download-settings") { DownloadSettingsPage(go) }
        composable("auto-shows") { AutoShowsPage(go) }
        composable("policies") { PoliciesPage(go) }
        composable("car") { CarPage(go) }
    }
}

@Composable
private fun TabBar(chosen: Tab, onPick: (Tab) -> Unit) {
    Row(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars).height(64.dp)) {
        Tab.entries.forEach { t -> TabItem(t, t == chosen, Modifier.weight(1f).fillMaxHeight()) { onPick(t) } }
    }
}

@Composable
private fun Rail(chosen: Tab, onPick: (Tab) -> Unit) {
    Column(
        Modifier.fillMaxHeight().background(sedge.bar).windowInsetsPadding(WindowInsets.statusBars.union(WindowInsets.navigationBars).union(WindowInsets.displayCutout).only(WindowInsetsSides.Vertical + WindowInsetsSides.Start))
            .width(88.dp).padding(top = 12.dp),
    ) {
        Tab.entries.forEach { t -> TabItem(t, t == chosen, Modifier.fillMaxWidth().weight(1f, fill = false).height(68.dp)) { onPick(t) } }
    }
}

@Composable
private fun TabItem(t: Tab, chosen: Boolean, modifier: Modifier, onClick: () -> Unit) {
    Column(
        modifier.selectable(chosen, role = Role.Tab, onClick = onClick), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
    ) {
        Box(Modifier.size(56.dp, 30.dp).clip(CircleShape).background(if (chosen) sedge.tint else androidx.compose.ui.graphics.Color.Transparent), contentAlignment = Alignment.Center) {
            Glyph(if (chosen) t.chosen else t.icon, null, size = 22.dp, tint = if (chosen) sedge.ink else sedge.muted)
        }
        Text(t.label, Modifier.padding(top = 3.dp), style = MaterialTheme.typography.labelSmall, color = if (chosen) sedge.ink else sedge.muted, maxLines = 1)
    }
}
