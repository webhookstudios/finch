package io.github.webhookstudios.finch.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Country
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Radio
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.Station
import io.github.webhookstudios.finch.core.placeName
import java.util.Locale

fun countryName(code: String): String = placeName(code).ifEmpty { code }

private fun address(text: String) = text.trim().takeIf { it.startsWith("http://", true) || it.startsWith("https://", true) }

@Composable
fun DiscoverPage(go: Go) {
    var typed by rememberSaveable { mutableStateOf("") }
    var asked by rememberSaveable { mutableStateOf("") }
    val country = rememberSettings().country
    val subscribed = rememberLoaded("shows") { Finch.get<List<Show>>("shows") }.value.orEmpty().map { it.feed }.toSet()
    Column(Modifier.fillMaxSize()) {
        PageTitle("Discover")
        SearchField(typed, "Search podcasts, or paste a feed", Modifier.padding(horizontal = Edge), { typed = it; if (it.isEmpty()) asked = "" }) {
            val feed = address(typed)
            if (feed != null) go.show(feed) else asked = typed.trim()
        }
        val page = if (asked.isEmpty()) rememberLoaded("top:$country", watch = false) { Finch.get<List<Show>>("top") }
        else rememberLoaded("find:$country:$asked", watch = false) { Finch.get<List<Show>>("search_podcasts", "q" to asked) }
        val list = page.value
        when {
            list == null -> Waiting(page)
            list.isEmpty() -> Quiet(R.drawable.ph_magnifying_glass, "No shows found", if (asked.isEmpty()) "The chart is empty right now." else "Nothing matches “$asked”. Try fewer words.")
            else -> LazyColumn(Modifier.fillMaxSize().padding(top = 4.dp), contentPadding = ListEnd) {
                item("title") {
                    if (asked.isEmpty()) Section("Top shows", action = countryName(country)) { go.to("settings") } else Section("Results")
                }
                itemsIndexed(list, key = { i, x -> "$i${x.feed}" }) { i, x ->
                    FoundRow(x, if (asked.isEmpty()) i + 1 else null, x.feed in subscribed) { go.show(x.feed) }
                }
            }
        }
    }
}

@Composable
private fun FoundRow(x: Show, place: Int?, subscribed: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(start = if (place == null) Edge else 8.dp, end = 8.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (place != null) Text("$place", Modifier.width(38.dp).padding(end = 6.dp), style = MaterialTheme.typography.titleLarge, color = if (place <= 3) sedge.accent else sedge.muted, textAlign = TextAlign.Center, maxLines = 1)
        Cover(x.image, x.title, Modifier.size(60.dp), round = 10.dp)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Text(x.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(listOf(x.author, x.genre).filter { it.isNotEmpty() }.joinToString("  ·  "), style = MaterialTheme.typography.bodySmall, color = sedge.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (subscribed) GlyphButton(R.drawable.ph_check_circle_fill, "Subscribed. Unsubscribe", tint = sedge.accent) { Act.unsubscribe(x.feed, x.title) }
        else if (x.feed in Act.joining) Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(20.dp), color = sedge.accent, strokeWidth = 2.dp) }
        else GlyphButton(R.drawable.ph_plus, "Subscribe to ${x.title}", size = 22.dp, tint = sedge.muted) { Act.subscribe(x.feed, x.title) }
    }
}

@Composable
fun RadioPage() {
    var typed by rememberSaveable { mutableStateOf("") }
    var name by rememberSaveable { mutableStateOf("") }
    var genre by rememberSaveable { mutableStateOf("") }
    var country by rememberSaveable { mutableStateOf("") }
    var choosing by remember { mutableStateOf(false) }
    val mine = rememberLoaded("radio") { Finch.get<Radio>("radio") }
    val now by rememberNow()
    val touch = LocalHapticFeedback.current
    val searching = name.isNotEmpty() || genre.isNotEmpty() || country.isNotEmpty()
    val liked = mine.value?.favorites.orEmpty().map { it.key }.toSet()
    val only = rememberSettings().radio_favorites
    val showAll = { doing { Finch.set("radio_favorites" to false) } }
    val tap = { x: Station -> if (now.media == x.media && now.problem == null) PlayerLink.toggle() else PlayerLink.play(x.media) }

    Column(Modifier.fillMaxSize()) {
        PageTitle("Radio")
        SearchField(typed, if (only) "Find in your favorites" else "Search stations", Modifier.padding(horizontal = Edge), { typed = it; if (it.isEmpty()) name = "" }) { name = typed.trim() }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Edge, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Choice("Favorites", only, if (only) R.drawable.ph_heart_fill else R.drawable.ph_heart) { doing { Finch.set("radio_favorites" to !only) } }
            Choice(if (country.isEmpty()) "Any country" else countryName(country), country.isNotEmpty(), R.drawable.ph_globe_simple) { choosing = true }
            mine.value?.genres.orEmpty().forEach { g -> Choice(g.replaceFirstChar(Char::uppercase), genre == g) { genre = if (genre == g) "" else g } }
        }
        if (only) {
            val r = mine.value
            // What's typed narrows favorites at once; there's nothing to go and ask for.
            val each = typed.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }
            val list = r?.favorites.orEmpty().filter { x ->
                each.all { x.name.contains(it, ignoreCase = true) } && (country.isEmpty() || x.code.equals(country, true)) && (genre.isEmpty() || x.tags.any { it.contains(genre, ignoreCase = true) })
            }
            when {
                r == null -> Waiting(mine)
                r.favorites.isEmpty() -> Quiet(R.drawable.ph_heart, "No favorites yet", "Tap the heart next to a station to keep it here and in your car.") { Pill("Show all stations", onClick = showAll) }
                list.isEmpty() -> Quiet(R.drawable.ph_heart, "No favorites match", "None of your ${r.favorites.size} favorites fit that.") { Pill("Search all stations") { name = typed.trim(); showAll() } }
                else -> LazyVerticalGrid(
                    GridCells.Adaptive(98.dp), Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Edge, end = Edge, top = 8.dp, bottom = 28.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    items(list, key = { it.key }) { x ->
                        StationTile(x, now, Modifier.animateItem().padding(bottom = 8.dp), onLongClick = { touch.performHapticFeedback(HapticFeedbackType.LongPress); Act.favorite(x.key) }) { tap(x) }
                    }
                }
            }
        } else if (searching) {
            val found = rememberLoaded("stations:$name:$genre:$country", watch = false) { Finch.get<List<Station>>("stations", "name" to name, "tag" to genre, "country" to country) }
            val list = found.value
            when {
                list == null -> Waiting(found)
                list.isEmpty() -> Quiet(R.drawable.ph_radio, "No stations found", "Try another word, genre or country.")
                else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
                    items(list, key = { it.key }) { x -> StationRow(x.copy(favorite = x.key in liked), now) { tap(x) } }
                }
            }
        } else {
            val r = mine.value
            val here = rememberSettings().country
            val popular = rememberLoaded("stations:::$here", watch = false) { Finch.get<List<Station>>("stations", "name" to "", "tag" to "", "country" to here) }
            val many = popular.value.orEmpty().take(30)
            when {
                r == null -> Waiting(mine)
                r.favorites.isEmpty() && r.recent.isEmpty() && many.isEmpty() ->
                    if (popular.problem == null && popular.value == null) Waiting(popular)
                    else Quiet(R.drawable.ph_radio, "Tune in", "Pick a genre above, or search for a station by name. Tap the heart to keep one here and in your car.")
                else -> LazyVerticalGrid(
                    GridCells.Adaptive(98.dp), Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Edge, end = Edge, bottom = 28.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    val whole: LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }
                    if (r.favorites.isNotEmpty()) {
                        item("f", whole) { Section("Favorites", Modifier.toEdges()) }
                        items(r.favorites, key = { "f" + it.key }) { x ->
                            StationTile(x, now, Modifier.animateItem().padding(bottom = 8.dp), onLongClick = { touch.performHapticFeedback(HapticFeedbackType.LongPress); Act.favorite(x.key) }) { tap(x) }
                        }
                    }
                    val recent = r.recent.filter { it.key !in liked }
                    if (recent.isNotEmpty()) {
                        item("r", whole) { Section("Recently played", Modifier.toEdges(), "Clear") { doing { Finch.act("clear_recent") } } }
                        items(recent, key = { "r" + it.key }) { x ->
                            StationTile(x, now, Modifier.animateItem().padding(bottom = 8.dp), onLongClick = { touch.performHapticFeedback(HapticFeedbackType.LongPress); Act.favorite(x.key) }) { tap(x) }
                        }
                    }
                    if (many.isNotEmpty()) {
                        item("p", whole) { Section("Popular stations", Modifier.toEdges()) }
                        items(many, key = { "p" + it.key }, span = { whole() }) { x -> StationRow(x.copy(favorite = x.key in liked), now, Modifier.toEdges()) { tap(x) } }
                    }
                }
            }
        }
    }
    if (choosing) CountrySheet(country, any = true, onClose = { choosing = false }) { country = it; choosing = false }
}

/** Full-width rows inside a grid whose tiles keep to the page's margins. */
private fun Modifier.toEdges() = layout { m, c ->
    val edge = Edge.roundToPx()
    val width = c.maxWidth + 2 * edge
    val p = m.measure(c.copy(minWidth = width, maxWidth = width))
    layout(c.maxWidth, p.height) { p.place(-edge, 0) }
}

/** Countries for radio come from the directory itself; the podcast chart uses the phone's list. */
@Composable
fun CountrySheet(chosen: String, any: Boolean, onClose: () -> Unit, onPick: (String) -> Unit) {
    var typed by remember { mutableStateOf("") }
    val page = if (any) rememberLoaded("countries", watch = false) { Finch.get<List<Country>>("countries").map { it.copy(name = countryName(it.code).takeIf { n -> n != it.code } ?: it.name) }.sortedBy { it.name } }
    else rememberLoaded("regions", watch = false) { Locale.getISOCountries().map { Country(it, countryName(it)) }.sortedBy { it.name } }
    ModalBottomSheet(onClose, containerColor = sedge.popover) {
        SearchField(typed, "Find a country", Modifier.padding(horizontal = Edge, vertical = 4.dp), { typed = it }) {}
        val list = page.value
        if (list == null) Waiting(page)
        else LazyColumn(Modifier.heightIn(min = 420.dp), contentPadding = ListEnd) {
            if (any && typed.isEmpty()) item { PickRow("Any country", chosen.isEmpty()) { onPick("") } }
            items(list.filter { it.name.contains(typed.trim(), ignoreCase = true) }, key = { it.code + it.name }) { PickRow(it.name, it.code == chosen) { onPick(it.code) } }
        }
    }
}

@Composable
fun PickRow(text: String, chosen: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).heightIn(min = 52.dp).padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, color = if (chosen) sedge.accent else sedge.ink)
        if (chosen) Glyph(R.drawable.ph_check, "Chosen", size = 20.dp, tint = sedge.accent)
    }
}
