package io.github.webhookstudios.finch.ui

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

private const val SITE = "https://webhookstudioapps.netlify.app"
private const val SOURCE = "https://github.com/webhookstudios/finch/tree/main/android"
private const val UPDATED = "December 26, 2026"

// The same wording as the desktop Finch (app/src/policies.rs), changed where a phone differs.
// Keep the two in step when Finch starts talking to a new service.
private val PRIVACY = listOf(
    "The short version" to listOf("Finch has no accounts, no ads, no analytics and no tracking. Everything it keeps stays on your phone, and nothing is sent to webhookstudios."),
    "What Finch keeps on your phone" to listOf(
        "• Your subscriptions, episode progress, Up Next, playlists, favorite and recent stations, and your settings, in Finch's own private storage.",
        "• Episodes you download, in the same place.",
        "• Copies of cover art and station logos, so they load quickly.",
        "Removing Finch deletes all of it. If your phone's own backup is turned on, Android includes your subscriptions, playlists and settings in it, but not downloads. You control that in your phone's settings.",
    ),
    "Who Finch talks to, and why" to listOf(
        "Finch connects to other services to find and play shows and stations. Each one receives the usual technical details of a web request, such as your IP address, and the name and version of Finch. We don't receive or control that data; each service's own policy applies.",
        "• Apple's public podcast directory (itunes.apple.com and rss.applemarketingtools.com): for the Top Shows chart and searches, including ones you make by voice or in your car. It receives your search words and your chosen country. No Apple account is used.",
        "• Radio Browser (radio-browser.info), a volunteer-run station directory: for finding stations. When you play a station, Finch tells Radio Browser that it was played, as Radio Browser asks players to do, so its popularity lists stay useful.",
        "• Podcast publishers and their hosting services: when you subscribe, check for new episodes, play, or download. If you turn on automatic downloads, that includes downloading new episodes in the background. Many podcast links pass through measurement services the publisher chose, which may count downloads.",
        "• Radio stations' own servers: when you play a station.",
        "• The servers that hold cover art and station logos: when they're first shown.",
        "Some podcasts and many stations only offer unencrypted (http) addresses. Others on the same network could see which ones you play.",
    ),
    "Your car, watch and assistant" to listOf(
        "When you connect Android Auto, a watch or a voice assistant, Finch shares the names and artwork of your shows, episodes and stations with it, so it can list and control them. If you ask for something by voice, the assistant's maker handles your voice under its own policy, and Finch receives only the words.",
    ),
    "Children" to listOf("Finch is not directed at children under 13 and does not knowingly collect information from anyone. Podcasts and stations come from independent publishers and are not reviewed by us; some may contain material meant for adults."),
    "Changes" to listOf("If this changes, the date at the top changes too, and the update ships with a new version of Finch."),
)

private val TERMS = listOf(
    "Free software" to listOf("Finch is free software released under the GNU General Public License, version 2 or later (GPL-2.0-or-later). You may use, study, share and change it under that license."),
    "No warranty" to listOf("As the license says, Finch is provided “as is”, without warranty of any kind, express or implied, including fitness for a particular purpose. To the extent the law allows, webhookstudios is not liable for any loss or damage from using it."),
    "While driving" to listOf("Keep your attention on the road. Set up what you want to hear before you leave, and follow the law where you drive."),
    "Shows and stations belong to their creators" to listOf(
        "Finch is a player. It does not host, own, review or endorse any podcast or station. All episodes, artwork, descriptions and streams belong to their publishers and are delivered straight from them. Their own terms apply.",
        "Downloads are for your own listening. Please respect publishers' rights and don't redistribute what you download.",
    ),
    "Outside services" to listOf("Finch relies on services we don't run, including Apple's public podcast directory and Radio Browser. They can change or stop at any time, which may affect parts of Finch."),
    "Trademarks and affiliation" to listOf("Android and Android Auto are trademarks of Google LLC. Apple is a trademark of Apple Inc. Other names belong to their owners. webhookstudios is an independent project and is not affiliated with or endorsed by Google, Apple, Radio Browser, or any podcast publisher or station."),
)

private val CREDITS = listOf(
    "Finch" to listOf("© webhookstudios. Licensed under GPL-2.0-or-later."),
    "Fonts and icons" to listOf(
        "• Young Serif, by Bastien Sozeau, under the SIL Open Font License 1.1.",
        "• Public Sans, by the U.S. Web Design System, under the SIL Open Font License 1.1.",
        "• Phosphor Icons, under the MIT License.",
    ),
    "Open-source libraries" to listOf(
        "Finch is built with these projects, among others. Thank you to everyone who works on them.",
        "• AndroidX, including Jetpack Compose, Media3 and WorkManager (Apache-2.0).",
        "• Kotlin and its coroutines and serialization libraries (Apache-2.0).",
        "• Coil and OkHttp (Apache-2.0): pictures.",
        "• jni (MIT or Apache-2.0): joins the app to its shared Rust code.",
        "• ureq (MIT or Apache-2.0), rustls (Apache-2.0, ISC or MIT): web connections.",
        "• quick-xml (MIT), serde (MIT or Apache-2.0), chrono (MIT or Apache-2.0), Lofty (MIT or Apache-2.0).",
    ),
    "Directories" to listOf("Station listings come from the Radio Browser community. Podcast search and charts come from Apple's public podcast directory."),
)

@Composable
fun PoliciesPage(go: Go) {
    var tab by rememberSaveable { mutableIntStateOf(0) }
    val context = LocalContext.current
    // The license itself, which has to come with the app.
    val license = remember { context.assets.open("license.txt").bufferedReader().use { it.readText() }.split(Regex("\\n\\s*\\n")).map { it.trim().replace(Regex("\\s+"), " ") }.filter { it.isNotEmpty() } }
    Column(Modifier.fillMaxSize()) {
        BackBar("Policies", go)
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Edge), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("Privacy", "Terms", "Credits", "License").forEachIndexed { i, name -> Choice(name, tab == i) { tab = i } }
        }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Edge).padding(bottom = 32.dp)) {
            if (tab == 3) {
                license.forEach { Para(it) }
                return@Column
            }
            Text("Last updated $UPDATED", Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodySmall, color = sedge.muted)
            listOf(PRIVACY, TERMS, CREDITS)[tab].forEach { (title, body) ->
                Head(title)
                body.forEach { Para(it) }
            }
            FlowRow(Modifier.padding(top = 16.dp)) {
                QuietButton("Website privacy") { open(context, "$SITE/privacy.html") }
                QuietButton("Website terms") { open(context, "$SITE/terms.html") }
                QuietButton("Source code") { open(context, SOURCE) }
            }
        }
    }
}
