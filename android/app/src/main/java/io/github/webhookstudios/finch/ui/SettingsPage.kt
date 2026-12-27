package io.github.webhookstudios.finch.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.finch.BuildConfig
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.FinchError
import io.github.webhookstudios.finch.core.Imported
import io.github.webhookstudios.finch.core.Settings
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.work.Jobs

class Pick(val title: String, val options: List<Pair<Any, String>>, val chosen: Any, val run: suspend (Any) -> Unit)

@Composable
fun SettingsPage(go: Go) {
    val s = rememberSettings()
    val context = LocalContext.current
    var pick by remember { mutableStateOf<Pick?>(null) }
    var country by remember { mutableStateOf(false) }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/x-opml")) { to ->
        if (to != null) doing {
            val text = Finch.ask("opml_export").text
            context.contentResolver.openOutputStream(to)?.use { it.write(text.toByteArray()) } ?: throw FinchError("Couldn't write that file.")
            say("Subscriptions saved")
        }
    }
    val seconds = listOf(5, 10, 15, 30, 45, 60).map { it to "$it seconds" }
    Column(Modifier.fillMaxSize()) {
        BackBar("Settings", go)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
            Section("Look")
            Look()

            Section("Playing")
            Row2("Skip back", "${s.skip_back} seconds") { pick = Pick("Skip back", seconds, s.skip_back) { Finch.set("skip_back" to it) } }
            Row2("Skip forward", "${s.skip_forward} seconds") { pick = Pick("Skip forward", seconds, s.skip_forward) { Finch.set("skip_forward" to it) } }
            Toggle("Keep playing", "Start the next episode in Up Next when one ends", s.continuous) { Finch.set("continuous" to it) }

            Section("Podcasts")
            CheckRow(s) { pick = it }
            Row2("Number on covers", BADGES.first { (id, _) -> id == s.show_badge || id == "new" && s.show_badge != "left" }.second) { pick = Pick("Number on covers", BADGES, s.show_badge) { Finch.set("show_badge" to it) } }
            Toggle("Hide played episodes", "On a podcast's page. A Played filter still shows them.", s.hide_played) { Finch.set("hide_played" to it) }
            Row2("Downloads", if (s.auto_download > 0) "New episodes download, ${keeping(s.auto_download).lowercase()}" else "Automatic downloads, how many to keep, and space") { go.to("download-settings") }

            Section("Shows")
            Row2("Country for charts and search", countryName(s.country)) { country = true }
            Row(Modifier.padding(horizontal = Edge - 4.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ImportButton()
                Pill("Export", icon = R.drawable.ph_file_arrow_up, label = "Export subscriptions") { save.launch("finch-subscriptions.opml") }
            }

            Section("In the car")
            Row2("Set up Android Auto", "How to show Finch on your car's screen", R.drawable.ph_car) { go.to("car") }

            Section("About")
            Row2("Policies", "Privacy, terms and credits", R.drawable.ph_info) { go.to("policies") }
            Text("Finch ${BuildConfig.VERSION_NAME} for Android, by webhookstudios", Modifier.padding(horizontal = Edge, vertical = 12.dp), style = MaterialTheme.typography.bodySmall, color = sedge.muted)
        }
    }
    pick?.let { p -> PickSheet(p) { pick = null } }
    if (country) CountrySheet(s.country, any = false, onClose = { country = false }) { country = false; doing { Finch.set("country" to it) } }
}

/** One choice out of a few, from the bottom of the screen. */
@Composable
fun PickSheet(p: Pick, onClose: () -> Unit) = ModalBottomSheet(onClose, containerColor = sedge.popover) {
    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 20.dp)) {
        Text(p.title, Modifier.fillMaxWidth().padding(bottom = 6.dp), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        p.options.forEach { (id, name) -> PickRow(name, id == p.chosen) { onClose(); doing { p.run(id) } } }
    }
}

@Composable
fun CheckRow(s: Settings, onPick: (Pick) -> Unit) {
    val context = LocalContext.current
    val hours = listOf(0 to "Only when asked", 1 to "Every hour", 3 to "Every 3 hours", 6 to "Every 6 hours", 12 to "Every 12 hours", 24 to "Once a day")
    Row2("Check for new episodes", hours.firstOrNull { it.first == s.refresh_hours }?.second ?: "Every ${s.refresh_hours} hours") {
        onPick(Pick("Check for new episodes", hours, s.refresh_hours) { Finch.set("refresh_hours" to it); Jobs.keepFresh(context) })
    }
}

/** The same twelve themes and ten accents as the desktop apps. */
@Composable
private fun Look() {
    val s = rememberSettings()
    val fixed = Themes.all[s.theme]?.dark
    // Open the row at the theme in use, with the one before it peeking in.
    val step = with(LocalDensity.current) { 94.dp.roundToPx() }
    val row = rememberScrollState((Themes.all.keys.indexOf(s.theme) * step - step / 2).coerceAtLeast(0))
    Column {
        Row(Modifier.horizontalScroll(row).padding(horizontal = Edge), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Themes.all.forEach { (id, def) ->
                val p = remember(id, sedge.dark) { palette(id, s.scheme, "", sedge0(def.dark)) }
                val on = s.theme == id
                Column(Modifier.clip(RoundedCornerShape(14.dp)).clickable(role = Role.RadioButton) { doing { Finch.set("theme" to id) } }.semantics { selected = on }.padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.size(74.dp, 92.dp).clip(RoundedCornerShape(12.dp)).background(p.page).border(if (on) 2.5.dp else 1.dp, if (on) sedge.accent else sedge.line, RoundedCornerShape(12.dp))) {
                        // A tiny page: title, two lines, and the player bar.
                        Text("Aa", Modifier.padding(start = 10.dp, top = 8.dp), color = p.ink, style = MaterialTheme.typography.titleLarge)
                        Column(Modifier.padding(start = 10.dp, top = 40.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                            Box(Modifier.size(42.dp, 4.dp).clip(CircleShape).background(p.muted))
                            Box(Modifier.size(28.dp, 4.dp).clip(CircleShape).background(p.line))
                        }
                        Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(24.dp).background(p.bar).padding(horizontal = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(12.dp).clip(CircleShape).background(p.accentBg))
                            Box(Modifier.padding(start = 6.dp).size(30.dp, 3.dp).clip(CircleShape).background(p.accent))
                        }
                    }
                    Text(def.label, Modifier.padding(top = 5.dp), style = MaterialTheme.typography.labelSmall, color = if (on) sedge.accent else sedge.muted)
                }
            }
        }
        if (fixed == null) {
            Row(Modifier.padding(start = Edge, top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("system" to "Match phone", "light" to "Light", "dark" to "Dark").forEach { (id, name) -> Choice(name, s.scheme == id) { doing { Finch.set("scheme" to id) } } }
            }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Edge - 6.dp, vertical = 4.dp)) {
            Themes.accents.forEach { a ->
                val on = s.accent == a.color
                val c = if (a.color.isEmpty()) palette(s.theme, s.scheme, "", sedge.dark).accentBg else Color(0xFF000000 or a.color.removePrefix("#").toLong(16))
                Box(
                    Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.RadioButton) { doing { Finch.set("accent" to a.color) } }.semantics { contentDescription = a.label; selected = on },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.size(if (on) 38.dp else 32.dp).clip(CircleShape).border(if (on) 2.5.dp else 0.dp, if (on) c else Color.Transparent, CircleShape).padding(if (on) 5.dp else 0.dp).clip(CircleShape).background(c), contentAlignment = Alignment.Center) {
                        if (a.color.isEmpty()) Glyph(R.drawable.ph_palette, null, size = 17.dp, tint = Color.White)
                    }
                }
            }
        }
    }
}

private fun sedge0(dark: Boolean?) = dark ?: false

@Composable
fun Row2(title: String, value: String, icon: Int? = null, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).heightIn(min = 60.dp).padding(horizontal = Edge, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) Glyph(icon, null, Modifier.padding(end = 16.dp), tint = sedge.accent)
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            Text(value, style = MaterialTheme.typography.bodyMedium, color = sedge.muted)
        }
        Glyph(R.drawable.ph_caret_right, null, size = 18.dp, tint = sedge.muted)
    }
}

@Composable
fun Toggle(title: String, about: String?, on: Boolean, onChange: suspend (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().toggleable(on, role = Role.Switch) { doing { onChange(it) } }.heightIn(min = 60.dp).padding(horizontal = Edge, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            if (about != null) Text(about, style = MaterialTheme.typography.bodyMedium, color = sedge.muted)
        }
        Switch(on, null)
    }
}

/** Brings subscriptions from the desktop Finch or another podcast app. */
@Composable
fun ImportButton(wide: Boolean = false) {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { from ->
        if (from != null) doing {
            val text = context.contentResolver.openInputStream(from)?.use { it.readBytes().decodeToString() } ?: throw FinchError("Couldn't open that file.")
            say("Adding your shows…")
            val r = Finch.get<Imported>("opml_import", "text" to text)
            Finch.changed()
            say(listOfNotNull(if (r.added == 1) "1 show added" else "${r.added} shows added", if (r.known > 0) "${r.known} already here" else null, if (r.failed > 0) "${r.failed} didn't load" else null).joinToString(", "))
        }
    }
    Pill("Import subscriptions", if (wide) Modifier.fillMaxWidth() else Modifier, icon = R.drawable.ph_file_arrow_down, wide = wide) { launcher.launch(arrayOf("*/*")) }
}

@Composable
fun CarPage(go: Go) {
    Column(Modifier.fillMaxSize()) {
        BackBar("Android Auto", go)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Edge).padding(bottom = 32.dp)) {
            Para("Finch has its own screens for Android Auto: what you're listening to, your shows and playlists, your stations and your downloads.")
            Head("Show Finch in your car")
            Para("Android Auto hides apps that didn't come from the Play Store until you allow them. You only do this once.")
            listOf(
                "On your phone, open Settings and search for Android Auto.",
                "Scroll to the bottom and tap Version, then tap the version details about ten times until it offers developer settings. Allow it.",
                "Open the ⋮ menu at the top, then Developer settings.",
                "Turn on Unknown sources.",
                "Connect to your car. If Finch isn't there, look in Android Auto's settings under Customize launcher.",
            ).forEachIndexed { i, step ->
                Row(Modifier.padding(vertical = 6.dp)) {
                    Text("${i + 1}", Modifier.width(30.dp), style = MaterialTheme.typography.titleLarge, color = sedge.accent)
                    Text(step, Modifier.padding(top = 1.dp), style = MaterialTheme.typography.bodyLarge)
                }
            }
            Head("Ask for something")
            Para("Say “Play”, the name of a show, playlist or station, then “on Finch”. Your own are tried first.")
            Head("On the steering wheel")
            Para("Next and previous skip forward and back in an episode, and change to your next favorite station on the radio.")
        }
    }
}

@Composable
fun Head(text: String) = Text(text, Modifier.padding(top = 20.dp, bottom = 4.dp), style = MaterialTheme.typography.titleLarge)

@Composable
fun Para(text: String) = Text(text, Modifier.padding(vertical = 5.dp), style = MaterialTheme.typography.bodyLarge)
