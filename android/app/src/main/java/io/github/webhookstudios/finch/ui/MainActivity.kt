package io.github.webhookstudios.finch.ui

import android.app.SearchManager
import android.content.Intent
import android.graphics.Color as AndroidColor
import android.os.Bundle
import android.provider.MediaStore
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.work.Jobs
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        val splash = installSplashScreen()
        super.onCreate(savedInstanceState)
        splash.setKeepOnScreenCondition { !Finch.isReady }
        enableEdgeToEdge()
        // Not again when the phone is turned.
        if (savedInstanceState == null) take(intent)
        setContent {
            val settings = rememberSettings()
            FinchTheme(settings) {
                val dark = sedge.dark
                LaunchedEffect(dark) {
                    val style = if (dark) SystemBarStyle.dark(AndroidColor.TRANSPARENT) else SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                    enableEdgeToEdge(style, style)
                }
                App()
            }
        }
        if (savedInstanceState == null) {
            Finch.scope.launch {
                // Quietly: if the phone is offline, the shows are simply as they were.
                if (Finch.ask("refresh_due").toString() == "true") runCatching { Jobs.refresh(applicationContext) }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        PlayerLink.connect(applicationContext)
        // Android lets a paused player go while Finch is out of sight, so this is for every return.
        Finch.scope.launch { PlayerLink.offerLastWhenReady() }
    }

    override fun onStop() {
        PlayerLink.disconnect()
        Finch.scope.launch { runCatching { Finch.ask("save") } }
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }

    private fun take(intent: Intent?) {
        if (intent?.getBooleanExtra(PLAYING, false) == true) requests.value = Request.Playing
        if (intent?.action == MediaStore.INTENT_ACTION_MEDIA_PLAY_FROM_SEARCH) {
            requests.value = Request.Playing
            PlayerLink.search(intent.getStringExtra(SearchManager.QUERY).orEmpty())
            return
        }
        val link = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.dataString ?: return
        // feed:https://… and pcast://host/… both mean "this podcast feed".
        val rest = link.substringAfter(':').removePrefix("//")
        requests.value = Request.Feed(if (rest.startsWith("http://") || rest.startsWith("https://")) rest else "https://$rest")
    }

    companion object {
        const val PLAYING = "playing"
        val requests = MutableStateFlow<Request?>(null)
    }
}

sealed interface Request {
    data object Playing : Request
    data class Feed(val url: String) : Request
}
