package io.github.webhookstudios.finch.work

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequest
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.FinchError
import io.github.webhookstudios.finch.play.ArtProvider
import io.github.webhookstudios.finch.core.Refreshed
import io.github.webhookstudios.finch.core.text
import io.github.webhookstudios.finch.play.PlaybackService
import io.github.webhookstudios.finch.ui.MainActivity
import io.github.webhookstudios.finch.ui.say
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

/** Downloads and checks for new episodes, which Android runs even when Finch isn't open. */
object Jobs {
    const val CHANNEL = "downloads"
    private const val TAG = "download"
    private const val REFRESH = "refresh"

    private const val AUTO = "auto"

    private fun request(id: String, auto: Boolean): OneTimeWorkRequest.Builder {
        val set = Finch.settings.value
        val needs = Constraints.Builder()
            .setRequiredNetworkType(if (set.wifi_only) NetworkType.UNMETERED else NetworkType.CONNECTED)
            .setRequiresStorageNotLow(true)
            .setRequiresCharging(auto && set.auto_charging)
            .build()
        return OneTimeWorkRequestBuilder<DownloadWorker>()
            .setInputData(workDataOf("id" to id))
            .setConstraints(needs)
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .addTag(TAG)
            .addTag("id:$id")
            .apply { if (auto) addTag(AUTO) }
    }

    /** With [auto], nobody asked for these in person: they follow the rules in Download settings. */
    suspend fun download(context: Context, ids: List<String>, auto: Boolean = false) {
        if (ids.isEmpty()) return
        Finch.act("download_wait", "ids" to ids, "auto" to auto)
        for (id in ids) WorkManager.getInstance(context).enqueueUniqueWork("download-$id", ExistingWorkPolicy.KEEP, request(id, auto).build())
    }

    private suspend fun unfinished(context: Context) =
        WorkManager.getInstance(context).getWorkInfosByTagFlow(TAG).first().filter { !it.state.isFinished }

    private val WorkInfo.episode get() = tags.firstOrNull { it.startsWith("id:") }?.removePrefix("id:")

    /** Wi-Fi or charging was changed in Settings, and that goes for downloads already waiting too. */
    suspend fun followSettings(context: Context) {
        for (w in unfinished(context)) {
            val id = w.episode ?: continue
            WorkManager.getInstance(context).updateWork(request(id, AUTO in w.tags).setId(w.id).build())
        }
    }

    /** Removes downloads that have had their time, but never the one in the player. */
    suspend fun tidy() {
        if (Finch.ask("tidy", "playing" to PlaybackService.playing).text == "true") Finch.changed()
    }

    /** After marking something as played, once the time for Undo has passed. */
    fun tidySoon() {
        Finch.scope.launch {
            delay(25_000)
            runCatching { tidy() }
        }
    }

    suspend fun stopAll(context: Context) = unfinished(context).mapNotNull { it.episode }.forEach { stop(context, it) }

    suspend fun stop(context: Context, id: String) {
        WorkManager.getInstance(context).cancelUniqueWork("download-$id")
        Finch.act("download_stop", "id" to id)
    }

    /** After Finch was closed, show what's still waiting for Wi-Fi as waiting. */
    suspend fun restoreWaiting(context: Context) {
        val waiting = unfinished(context).mapNotNull { it.episode }
        if (waiting.isNotEmpty()) Finch.act("download_wait", "ids" to waiting)
    }

    /** Sets how often feeds are checked, following Settings. */
    suspend fun keepFresh(context: Context) {
        Finch.awaitReady()
        val hours = Finch.settings.value.refresh_hours.toLong()
        val manager = WorkManager.getInstance(context)
        if (hours <= 0) {
            manager.cancelUniqueWork(REFRESH)
            return
        }
        val work = PeriodicWorkRequestBuilder<RefreshWorker>(hours, TimeUnit.HOURS)
            .setInitialDelay(hours, TimeUnit.HOURS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).setRequiresBatteryNotLow(true).build())
            .build()
        manager.enqueueUniquePeriodicWork(REFRESH, ExistingPeriodicWorkPolicy.UPDATE, work)
    }

    /** Checks every show now. Downloads what Settings says to download. */
    suspend fun refresh(context: Context, feed: String? = null): Refreshed {
        val r = Finch.get<Refreshed>("refresh", "feed" to feed)
        Finch.changed()
        download(context, r.download, auto = true)
        runCatching { tidy() }
        return r
    }
}

class RefreshWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = try {
        Jobs.refresh(applicationContext)
        Result.success()
    } catch (e: FinchError) {
        Result.retry()
    }
}

class DownloadWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    private val id = params.inputData.getString("id").orEmpty()

    private suspend fun title() = runCatching { Finch.get<Episode>("episode", "id" to id).title }.getOrDefault("Episode")

    /** Whether someone pressed stop, rather than the connection going away. Older phones don't say. */
    private val byPerson get() = Build.VERSION.SDK_INT < 31 || stopReason == WorkInfo.STOP_REASON_CANCELLED_BY_APP

    override suspend fun getForegroundInfo(): ForegroundInfo {
        val title = title()
        val open = PendingIntent.getActivity(applicationContext, 1, Intent(applicationContext, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val note = NotificationCompat.Builder(applicationContext, Jobs.CHANNEL)
            .setSmallIcon(R.drawable.ph_download_simple)
            .setContentTitle("Downloading")
            .setContentText(title)
            .setContentIntent(open)
            .setOngoing(true)
            .setProgress(0, 0, true)
            .setGroup(Jobs.CHANNEL)
            .addAction(0, "Stop", WorkManager.getInstance(applicationContext).createCancelPendingIntent(getId()))
            .build()
        return ForegroundInfo(id.hashCode(), note, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
    }

    override suspend fun doWork(): Result = LIMIT.withPermit {
        // Without this, Android stops long downloads once Finch leaves the screen. It isn't
        // always allowed from the background; a short download still finishes without it.
        runCatching { setForeground(getForegroundInfo()) }
        try {
            withContext(Dispatchers.IO) {
                val stopper = launch {
                    try {
                        kotlinx.coroutines.awaitCancellation()
                    } finally {
                        if (isStopped) Finch.askNow("download_stop", "id" to id, "keep" to !byPerson)
                    }
                }
                try {
                    Finch.act("download", "id" to id)
                } finally {
                    stopper.cancel()
                }
            }
            // Keep its cover as well, so the lock screen and car show it without a connection.
            runCatching { Finch.get<Episode>("episode", "id" to id).let { applicationContext.contentResolver.openInputStream(ArtProvider.uri(it.image, it.show))?.close() } }
            // A newer one is here, so an older one may go.
            runCatching { Jobs.tidy() }
            Result.success()
        } catch (e: CancellationException) {
            Finch.scope.launch {
                Finch.act("download_stop", "id" to id, "keep" to !byPerson)
                // Wi-Fi went away, so Android starts this again when it's back.
                if (!byPerson) Finch.act("download_wait", "ids" to listOf(id))
            }
            throw e
        } catch (e: FinchError) {
            Log.w("Finch", "Download, try ${runAttemptCount + 1}: ${e.message}")
            if (runAttemptCount < 3) {
                Finch.act("download_wait", "ids" to listOf(id))
                Result.retry()
            } else {
                Finch.changed()
                say("“${title()}” didn't download. ${e.message}")
                Result.failure()
            }
        }
    }

    private companion object {
        val LIMIT = Semaphore(2)
    }
}
