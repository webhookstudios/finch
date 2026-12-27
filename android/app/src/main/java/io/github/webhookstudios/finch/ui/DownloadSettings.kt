package io.github.webhookstudios.finch.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.Storage
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.play.megabytes
import io.github.webhookstudios.finch.work.Jobs

/** Finch's shared part takes this as "all of them". */
private const val ALL = 9999

fun keeping(n: Int) = when {
    n >= ALL -> "Keeping all of them"
    n == 1 -> "Keeping the newest of each show"
    else -> "Keeping the newest $n of each show"
}

@Composable
fun DownloadSettingsPage(go: Go) {
    val s = rememberSettings()
    val context = LocalContext.current
    val storage = rememberLoaded("storage") { Finch.get<Storage>("storage") }.value ?: Storage()
    val shows = rememberLoaded("shows") { Finch.get<List<Show>>("shows") }.value.orEmpty()
    var pick by remember { mutableStateOf<Pick?>(null) }
    var clear by rememberSaveable { mutableStateOf<String?>(null) }
    val auto = s.auto_download > 0
    Column(Modifier.fillMaxSize()) {
        BackBar("Download settings", go)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
            Section("New episodes")
            Toggle("Download new episodes", "On their own, when Finch finds them", auto) { on ->
                Finch.set("auto_download" to if (on) s.auto_keep else 0)
                if (on && shows.isNotEmpty()) say("New episodes will download from now on", "Get the latest now") {
                    val latest: List<String> = Finch.get("auto_latest")
                    if (latest.isEmpty()) say("You already have the latest episodes") else Jobs.download(context, latest, auto = true)
                }
            }
            AnimatedVisibility(auto) {
                Column {
                    val chosen = shows.count { it.auto }
                    Row2("Shows", if (s.auto_all) "All of them" else if (chosen == 0) "None chosen yet" else "$chosen of ${shows.size}") { go.to("auto-shows") }
                    val counts = listOf(1, 2, 3, 5, 10, ALL).map { it to if (it == ALL) "All of them" else if (it == 1) "The newest of each show" else "The newest $it of each show" }
                    Row2("How many to keep", counts.firstOrNull { it.first == s.auto_keep }?.second ?: "The newest ${s.auto_keep} of each show") {
                        pick = Pick("How many to keep", counts, s.auto_keep) { Finch.set("auto_keep" to it) }
                    }
                    if (s.auto_keep < ALL) Note("Older ones make room for new ones. Episodes you've started, lined up, put in a playlist or downloaded yourself stay.")
                    CheckRow(s) { pick = it }
                    Toggle("Only while charging", null, s.auto_charging) { Finch.set("auto_charging" to it); Jobs.followSettings(context) }
                }
            }
            Toggle("Download Up Next", "Episodes you add to Up Next download too", s.auto_queue) { on ->
                Finch.set("auto_queue" to on)
                if (on) Jobs.download(context, Finch.get<List<Episode>>("queue").filter { !it.downloaded && it.downloading == null }.map { it.id }, auto = true)
            }

            Section("Connection")
            Toggle("Download on Wi-Fi only", "Wait for Wi-Fi instead of using mobile data", s.wifi_only) { Finch.set("wifi_only" to it); Jobs.followSettings(context) }

            Section("Removing")
            val after = listOf(-1 to "Never", 0 to "When it ends", 24 to "A day later", 168 to "A week later")
            Row2("Remove after listening", after.firstOrNull { it.first == s.remove_after }?.second ?: "After ${s.remove_after} hours") {
                pick = Pick("Remove after listening", after, s.remove_after) { Finch.set("remove_after" to it); Jobs.tidy() }
            }
            val sizes = listOf(0, 500, 1000, 2000, 5000, 10_000, 20_000).map { it to if (it == 0) "No limit" else if (it < 1000) "$it MB" else "${it / 1000} GB" }
            Row2("Space for downloads", sizes.firstOrNull { it.first == s.space_limit }?.second ?: "${s.space_limit} MB") { pick = Pick("Space for downloads", sizes, s.space_limit) { Finch.set("space_limit" to it) } }
            if (s.space_limit > 0) Note(
                if (storage.bytes >= s.space_limit * 1_000_000L) "That's full. New episodes wait until there's room." else "New episodes stop downloading on their own at this much. You can still download any episode yourself.",
            )

            Section("On this phone")
            if (storage.episodes == 0) Note("Nothing is downloaded.")
            else {
                Note("${episodes(storage.episodes)}, ${megabytes(storage.bytes)}")
                if (storage.heard > 0) Row2("Remove played downloads", "${episodes(storage.heard)}, ${megabytes(storage.heard_bytes)}") { clear = "played" }
                Row2("Remove all downloads", "Your shows and playlists stay") { clear = "all" }
            }
        }
    }
    pick?.let { p -> PickSheet(p) { pick = null } }
    clear?.let { what ->
        val heard = what == "played"
        Ask(
            if (heard) "Remove played downloads?" else "Remove all downloads?",
            "This frees ${megabytes(if (heard) storage.heard_bytes else storage.bytes)}. The episodes still play from the internet, and you can download them again.", "Remove", { clear = null },
        ) {
            doing {
                if (!heard) Jobs.stopAll(context)
                val n = Finch.act("download_clear", "heard" to heard, "playing" to PlaybackService.playing).text.toIntOrNull() ?: 0
                say(if (n == 1) "Removed 1 download" else "Removed $n downloads")
            }
        }
    }
}

private fun episodes(n: Int) = if (n == 1) "1 episode" else "$n episodes"

@Composable
private fun Note(text: String) = Text(text, Modifier.padding(horizontal = Edge, vertical = 6.dp), style = MaterialTheme.typography.bodySmall, color = sedge.muted)

/** Which shows download their new episodes. */
@Composable
fun AutoShowsPage(go: Go) {
    val s = rememberSettings()
    val page = rememberLoaded("shows") { Finch.get<List<Show>>("shows") }
    Column(Modifier.fillMaxSize()) {
        BackBar("Shows that download", go)
        val list = page.value ?: return@Column Waiting(page)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = ListEnd) {
            item("all") {
                Toggle("All shows", "Also ones you subscribe to later", s.auto_all) { on ->
                    // Turned off, it starts from every show as it is, to take some out.
                    Finch.set("auto_all" to on, "auto_feeds" to list.map { it.feed })
                }
                Rule(Modifier.padding(vertical = 6.dp))
            }
            items(list, key = { it.feed }) { x ->
                Row(
                    Modifier.fillMaxWidth().toggleable(x.auto, role = Role.Switch) { on -> doing { Finch.setAuto(x.feed, on) } }.heightIn(min = 64.dp).padding(horizontal = Edge, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Cover(x.image, x.title, Modifier.size(48.dp), round = 10.dp)
                    Text(x.title, Modifier.weight(1f).padding(horizontal = 14.dp), style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Switch(x.auto, null)
                }
            }
        }
    }
}
