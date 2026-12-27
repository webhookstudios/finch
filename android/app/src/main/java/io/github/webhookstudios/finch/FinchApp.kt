package io.github.webhookstudios.finch

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.disk.directory
import coil3.request.crossfade
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.work.Jobs
import kotlinx.coroutines.launch

class FinchApp : Application(), SingletonImageLoader.Factory {
    override fun onCreate() {
        super.onCreate()
        Finch.begin(this)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(Jobs.CHANNEL, getString(R.string.channel_downloads), NotificationManager.IMPORTANCE_LOW),
        )
        Finch.scope.launch {
            Jobs.keepFresh(this@FinchApp)
            Jobs.restoreWaiting(this@FinchApp)
            Jobs.tidy()
        }
    }

    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .diskCache { DiskCache.Builder().directory(cacheDir.resolve("pictures")).maxSizeBytes(150L * 1024 * 1024).build() }
            .crossfade(180)
            .build()
}
