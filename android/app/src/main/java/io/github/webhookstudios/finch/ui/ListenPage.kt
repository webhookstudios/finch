package io.github.webhookstudios.finch.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.graphics.ColorFilter
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Home
import io.github.webhookstudios.finch.play.minutes
import io.github.webhookstudios.finch.work.Jobs

@Composable
fun ListenPage(go: Go) {
    val home = rememberLoaded("home") { Finch.get<Home>("home") }
    val now by rememberNow()
    val context = LocalContext.current
    var checking by remember { mutableStateOf(false) }
    val check = {
        checking = true
        doing {
            try {
                val r = Jobs.refresh(context)
                say(if (r.new == 0) "No new episodes" else if (r.new == 1) "1 new episode" else "${r.new} new episodes")
            } finally {
                checking = false
            }
        }
    }
    Column(Modifier.fillMaxSize()) {
        PageTitle("Listen") { GlyphButton(R.drawable.ph_gear_six, "Settings", tint = sedge.muted) { go.to("settings") } }
        val h = home.value
        when {
            h == null -> Waiting(home)
            h.empty -> Welcome(go)
            else -> PullToRefreshBox(checking, check, Modifier.fillMaxSize()) {
                LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
                    if (h.going.isNotEmpty()) {
                        item("going") {
                            // One card fills the width; more than one peek in from the side.
                            val width = with(androidx.compose.ui.platform.LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
                            val card = if (h.going.size == 1) minOf(width - Edge * 2, 460.dp) else minOf(width * 0.84f, 380.dp)
                            // What was just played moves to the front, so show the front.
                            val row = rememberLazyListState()
                            LaunchedEffect(h.going.firstOrNull()?.id) { row.scrollToItem(0) }
                            LazyRow(state = row, contentPadding = PaddingValues(horizontal = Edge, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                items(h.going, key = { it.id }) { GoingCard(it, now, Modifier.width(card)) { go.episode(it.id) } }
                            }
                        }
                    }
                    if (h.stations.isNotEmpty()) {
                        item("stations") {
                            Section("Stations", action = "All radio") { go.tab(Tab.Radio) }
                            LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                items(h.stations, key = { it.key }) { x ->
                                    StationTile(x, now, Modifier.width(92.dp)) { if (now.media == x.media) PlayerLink.toggle() else PlayerLink.play(x.media) }
                                }
                            }
                        }
                    }
                    if (h.queue.isNotEmpty()) {
                        item("queue-title") { Section("Up Next", action = if (h.queue.size > 3) "All ${h.queue.size}" else "Reorder") { go.to("queue") } }
                        items(h.queue.take(3), key = { "q" + it.id }) { e -> EpisodeRow(e, now, Modifier.animateItem(), onOpen = { go.episode(e.id) }, onDownload = { Act.download(context, e) }) }
                    }
                    item("new-title") {
                        Section("New episodes", action = if (h.fresh.isEmpty()) null else "Clear") { Act.undoable("New episodes cleared", "clear_new") }
                    }
                    if (h.fresh.isEmpty()) {
                        item("caught-up") {
                            if (h.shows > 0) Quiet(R.drawable.ph_check_circle, "You're all caught up", "New episodes from your shows land here.", inList = true)
                            else Quiet(R.drawable.ph_headphones, "No shows yet", "Subscribe to a show and its new episodes land here.", inList = true) { Pill("Find shows", icon = R.drawable.ph_magnifying_glass, filled = true) { go.tab(Tab.Discover) } }
                        }
                    }
                    items(h.fresh, key = { "n" + it.id }) { e -> EpisodeRow(e, now, Modifier.animateItem(), onOpen = { go.episode(e.id) }, onDownload = { Act.download(context, e) }) }
                }
            }
        }
    }
}

/** An episode that was left partway. On its own show's page it says Resume instead of the show's name. */
@Composable
fun GoingCard(e: Episode, now: Now, modifier: Modifier = Modifier, resume: Boolean = false, onOpen: () -> Unit) {
    val current = now.media == e.media
    val going = current && now.wantsToPlay
    val part = if (current && now.duration > 0) rememberPosition().value.toFloat() / now.duration else e.fraction
    val left = if (current && now.duration > 0) (now.duration - rememberPosition().value) / 1000 else e.left
    Column(modifier.clip(RoundedCornerShape(20.dp)).background(sedge.bar).clickable(onClickLabel = "Details", onClick = onOpen)) {
        Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!resume) Cover(e.image, e.show, Modifier.size(84.dp), round = 12.dp, letter = 34)
            Column(Modifier.weight(1f).padding(start = if (resume) 4.dp else 14.dp, end = 8.dp)) {
                if (resume) Text(if (going) "Playing now" else "Resume", style = MaterialTheme.typography.labelLarge, color = sedge.accent)
                else Text(e.show, style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(e.title, Modifier.padding(top = 2.dp), style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(if (left > 0) "${minutes(left)} left" else "In progress", Modifier.padding(top = 5.dp), style = MaterialTheme.typography.labelSmall.steady, color = sedge.muted)
            }
            Box(
                Modifier.size(52.dp).clip(CircleShape).background(sedge.accentBg)
                    .clickable(role = Role.Button) { if (current) PlayerLink.toggle() else PlayerLink.play(e.media) }
                    .semantics { contentDescription = if (going) "Pause" else "Continue" },
                contentAlignment = Alignment.Center,
            ) {
                if (going && now.loading) CircularProgressIndicator(Modifier.size(22.dp), color = sedge.accentFg, strokeWidth = 2.5.dp)
                else Glyph(if (going) R.drawable.ph_pause_fill else R.drawable.ph_play_fill, null, size = 22.dp, tint = sedge.accentFg)
            }
        }
        Bar(part, Modifier.fillMaxWidth().height(4.dp))
    }
}

@Composable
fun Bar(part: Float, modifier: Modifier = Modifier) {
    Box(modifier.background(sedge.soft)) { Box(Modifier.fillMaxWidth(part.coerceIn(0f, 1f)).height(4.dp).background(sedge.accent)) }
}

@Composable
private fun Welcome(go: Go) {
    LazyColumn(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        item {
            Column(Modifier.widthIn(max = 420.dp).padding(horizontal = 32.dp, vertical = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Image(painterResource(R.drawable.ic_finch), null, Modifier.size(132.dp), colorFilter = ColorFilter.tint(sedge.accent))
                Text("Something to listen to", Modifier.padding(top = 10.dp), style = MaterialTheme.typography.headlineMedium, textAlign = TextAlign.Center)
                Text(
                    "Find a podcast or a radio station. The ones you like wait here, and in your car.",
                    Modifier.padding(top = 8.dp, bottom = 22.dp), style = MaterialTheme.typography.bodyLarge, color = sedge.muted, textAlign = TextAlign.Center,
                )
                Pill("Find podcasts", Modifier.fillMaxWidth(), icon = R.drawable.ph_magnifying_glass, filled = true, wide = true) { go.tab(Tab.Discover) }
                Spacer(Modifier.height(4.dp))
                Pill("Browse radio", Modifier.fillMaxWidth(), icon = R.drawable.ph_radio, wide = true) { go.tab(Tab.Radio) }
                Spacer(Modifier.height(4.dp))
                ImportButton(wide = true)
            }
        }
    }
}
