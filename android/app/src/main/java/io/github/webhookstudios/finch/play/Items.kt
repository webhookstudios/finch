package io.github.webhookstudios.finch.play

import android.content.ContentResolver
import android.net.Uri
import android.os.Bundle
import androidx.core.os.bundleOf
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.session.MediaConstants
import io.github.webhookstudios.finch.BuildConfig
import io.github.webhookstudios.finch.core.Episode
import io.github.webhookstudios.finch.core.Playable
import io.github.webhookstudios.finch.core.Playlist
import io.github.webhookstudios.finch.core.Show
import io.github.webhookstudios.finch.core.Station
import io.github.webhookstudios.finch.core.placeName
import java.io.File

/** Turns Finch's records into the items Android's media system, the car and watches understand. */
object Items {
    private const val DOWNLOAD_STATUS = "android.media.extra.DOWNLOAD_STATUS"
    private const val DOWNLOADED = 2L

    fun drawable(name: String): Uri =
        Uri.Builder().scheme(ContentResolver.SCHEME_ANDROID_RESOURCE).authority(BuildConfig.APPLICATION_ID).appendPath("drawable").appendPath(name).build()

    private fun style(browsable: Int? = null, playable: Int? = null, group: String? = null) = Bundle().apply {
        browsable?.let { putInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_BROWSABLE, it) }
        playable?.let { putInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_PLAYABLE, it) }
        group?.let { putString(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_GROUP_TITLE, it) }
    }

    fun folder(
        id: String,
        title: String,
        subtitle: String? = null,
        art: Uri? = null,
        type: Int = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED,
        browsable: Int? = null,
        playable: Int? = null,
        group: String? = null,
    ): MediaItem = MediaItem.Builder().setMediaId(id).setMediaMetadata(
        MediaMetadata.Builder()
            .setTitle(title)
            .setSubtitle(subtitle)
            .setArtworkUri(art)
            .setMediaType(type)
            .setIsBrowsable(true)
            .setIsPlayable(false)
            .setExtras(style(browsable, playable, group))
            .build(),
    ).build()

    fun show(x: Show, group: String? = null): MediaItem = folder(
        id = "show:${x.feed}",
        title = x.title,
        subtitle = if (x.fresh > 0) "${x.fresh} new" else x.author,
        art = ArtProvider.uri(x.image, x.title),
        type = MediaMetadata.MEDIA_TYPE_PODCAST,
        playable = MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_LIST_ITEM,
        group = group,
    )

    /** A show's tile in Downloads, which opens only what's on the phone. */
    fun downloads(x: Show): MediaItem = folder(
        id = "dl:${x.feed}",
        title = x.title,
        subtitle = if (x.episodes == 1) "1 episode" else "${x.episodes} episodes",
        art = ArtProvider.uri(x.image, x.title),
        type = MediaMetadata.MEDIA_TYPE_PODCAST,
        playable = MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_LIST_ITEM,
    )

    fun playlist(x: Playlist, group: String? = null): MediaItem = folder(
        id = x.media,
        title = x.name,
        subtitle = if (x.count == 1) "1 episode" else "${x.count} episodes",
        art = ArtProvider.uri(x.images.firstOrNull().orEmpty(), x.name),
        type = MediaMetadata.MEDIA_TYPE_PLAYLIST,
        playable = MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_LIST_ITEM,
        group = group,
    )

    /** With [from], playing it goes on through that playlist. */
    fun episode(x: Episode, group: String? = null, underShow: Boolean = false, from: Playlist? = null): MediaItem {
        val length = if (x.duration > 0) (if (x.started) "${minutes(x.left)} left" else minutes(x.duration)) else null
        val line = listOfNotNull(if (underShow) day(x.date).ifEmpty { null } else x.show, length).joinToString(" · ")
        val extras = style(group = group).apply {
            putInt(
                MediaConstants.EXTRAS_KEY_COMPLETION_STATUS,
                when {
                    x.played -> MediaConstants.EXTRAS_VALUE_COMPLETION_STATUS_FULLY_PLAYED
                    x.started -> MediaConstants.EXTRAS_VALUE_COMPLETION_STATUS_PARTIALLY_PLAYED
                    else -> MediaConstants.EXTRAS_VALUE_COMPLETION_STATUS_NOT_PLAYED
                },
            )
            if (x.started) putDouble(MediaConstants.EXTRAS_KEY_COMPLETION_PERCENTAGE, x.fraction.toDouble())
            if (x.downloaded) putLong(DOWNLOAD_STATUS, DOWNLOADED)
        }
        return MediaItem.Builder().setMediaId(if (from != null) "${from.media}/${x.id}" else x.media).setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(x.title)
                .setSubtitle(line)
                .setArtist(x.show)
                .setArtworkUri(ArtProvider.uri(x.image, x.show))
                .setMediaType(MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE)
                .setIsBrowsable(false)
                .setIsPlayable(true)
                .setExtras(extras)
                .build(),
        ).build()
    }

    fun station(x: Station, group: String? = null): MediaItem = MediaItem.Builder().setMediaId(x.media).setMediaMetadata(
        MediaMetadata.Builder()
            .setTitle(x.name)
            .setSubtitle(x.place.ifEmpty { x.tags.firstOrNull() })
            .setStation(x.name)
            .setArtworkUri(ArtProvider.uri(x.image, x.name))
            .setMediaType(MediaMetadata.MEDIA_TYPE_RADIO_STATION)
            .setIsBrowsable(false)
            .setIsPlayable(true)
            .setExtras(style(group = group))
            .build(),
    ).build()

    /** The item handed to the player, with its real address. */
    fun playable(x: Playable): MediaItem {
        val path = x.uri
        val uri = if (path.startsWith("/")) Uri.fromFile(File(path)) else Uri.parse(path)
        val meta = MediaMetadata.Builder()
            .setTitle(x.title)
            .setArtist(if (x.live) x.title else x.show)
            .setSubtitle(if (x.live) placeName(x.code).ifEmpty { x.show } else x.show)
            .setArtworkUri(ArtProvider.uri(x.image, if (x.live) x.title else x.show))
            .setMediaType(if (x.live) MediaMetadata.MEDIA_TYPE_RADIO_STATION else MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE)
            .setIsBrowsable(false)
            .setIsPlayable(true)
            .setExtras(bundleOf(FAVORITE to x.favorite))
        if (x.live) meta.setStation(x.title) else meta.setAlbumTitle(x.show)
        return MediaItem.Builder()
            .setMediaId(x.media)
            .setUri(uri)
            .setMimeType(if (x.live && path.substringBefore('?').endsWith(".m3u8", true)) MimeTypes.APPLICATION_M3U8 else null)
            .setMediaMetadata(meta.build())
            .build()
    }

    const val FAVORITE = "finch.favorite"
}
