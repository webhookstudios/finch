package io.github.webhookstudios.finch.play

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.net.Uri
import android.os.ParcelFileDescriptor
import androidx.core.content.res.ResourcesCompat
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.createBitmap
import coil3.SingletonImageLoader
import io.github.webhookstudios.finch.BuildConfig
import io.github.webhookstudios.finch.R
import io.github.webhookstudios.finch.core.Finch
import io.github.webhookstudios.finch.core.text
import java.io.File
import java.io.FileNotFoundException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * Pictures for the car, the lock screen and watches, as content:// addresses. The car screen
 * can't load from the web, and many stations have no logo or a tiny one, so this fetches,
 * sizes and keeps pictures, and draws a lettered tile when there's nothing good to show.
 *
 * Other apps can read from here, so it only ever fetches pictures Finch itself is showing.
 */
class ArtProvider : ContentProvider() {
    override fun onCreate() = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw FileNotFoundException("Read only.")
        val context = context ?: throw FileNotFoundException()
        val key = uri.pathSegments.firstOrNull().orEmpty()
        if (!key.matches(KEY)) throw FileNotFoundException()
        val name = uri.getQueryParameter("n").orEmpty().take(60)
        val dir = File(context.cacheDir, "art").apply { mkdirs() }
        val picture = File(dir, key)
        if (key != NONE && !picture.made() && !recentlyMissed(key)) {
            runCatching { fetch(key) }.getOrNull()?.let { save(it, picture) } ?: missed(key)
        }
        val file = if (picture.made()) picture else File(dir, "tile-${sha1(name)}").also { if (!it.made()) save(tile(context, name), it) }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    private fun fetch(key: String): Bitmap? {
        val url = Finch.askNow("art_url", "key" to key).text
        if (!url.startsWith("http")) return null
        val bytes = seen(url) ?: download(url) ?: return null
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        // A tiny site icon blown up to a car screen looks worse than a tile.
        if (minOf(size.outWidth, size.outHeight) < 90) return null
        var sample = 1
        while (minOf(size.outWidth, size.outHeight) / (sample * 2) >= SIZE) sample *= 2
        val full = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample }) ?: return null
        return square(full)
    }

    /** The copy the app's own screens already keep, so covers show without a connection too. */
    private fun seen(url: String): ByteArray? = runCatching {
        SingletonImageLoader.get(context!!).diskCache?.openSnapshot(url)?.use { it.data.toFile().readBytes() }
    }.getOrNull()

    private fun download(url: String): ByteArray? {
        val c = URL(url).openConnection() as HttpURLConnection
        c.connectTimeout = 6000
        c.readTimeout = 8000
        c.setRequestProperty("User-Agent", USER_AGENT)
        return try {
            if (c.responseCode != 200 || c.contentLengthLong > LIMIT) return null
            c.inputStream.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buffer = ByteArray(32 * 1024)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    out.write(buffer, 0, n)
                    if (out.size() > LIMIT) return null
                }
                out.toByteArray()
            }
        } finally {
            c.disconnect()
        }
    }

    /** Logos come in every shape; they're fitted onto a square so nothing is cut off. */
    private fun square(b: Bitmap): Bitmap {
        val scale = SIZE.toFloat() / maxOf(b.width, b.height)
        if (b.width == b.height && !b.hasAlpha() && scale >= 1f) return b
        val out = createBitmap(SIZE, SIZE)
        val canvas = Canvas(out)
        canvas.drawColor(0xFFF8F9F5.toInt())
        val (w, h) = b.width * scale to b.height * scale
        val at = RectF((SIZE - w) / 2, (SIZE - h) / 2, (SIZE + w) / 2, (SIZE + h) / 2)
        canvas.drawBitmap(b, null, at, Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        return out
    }

    private fun save(b: Bitmap, to: File) {
        val part = File(to.path + ".part${Thread.currentThread().id}")
        part.outputStream().use {
            b.compress(Bitmap.CompressFormat.JPEG, 88, it)
            it.fd.sync()
        }
        part.renameTo(to)
    }

    /** A phone that lost power while saving can leave an empty file behind, which has to be made again. */
    private fun File.made() = length() > 0

    override fun getType(uri: Uri) = "image/jpeg"
    override fun query(uri: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?): Cursor? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun update(uri: Uri, values: ContentValues?, s: String?, a: Array<out String>?) = 0
    override fun delete(uri: Uri, s: String?, a: Array<out String>?) = 0

    companion object {
        private const val SIZE = 512
        private const val LIMIT = 12L * 1024 * 1024
        private const val NONE = "none"
        private val KEY = Regex("none|[0-9a-f]{40}")
        const val USER_AGENT = "Finch/${BuildConfig.VERSION_NAME} (Android; +https://github.com/webhookstudios/finch)"

        /** Don't ask a dead address again and again while a list scrolls. */
        private val misses = java.util.concurrent.ConcurrentHashMap<String, Long>()
        private fun recentlyMissed(key: String) = System.currentTimeMillis() - (misses[key] ?: 0) < 10 * 60_000
        private fun missed(key: String) {
            misses[key] = System.currentTimeMillis()
        }

        private fun sha1(s: String) = MessageDigest.getInstance("SHA-1").digest(s.toByteArray()).joinToString("") { "%02x".format(it) }

        fun uri(url: String, name: String): Uri = Uri.Builder()
            .scheme("content")
            .authority("${BuildConfig.APPLICATION_ID}.art")
            .appendPath(if (url.isEmpty()) NONE else sha1(url))
            .appendQueryParameter("n", name)
            .build()

        /** The tile colors: muted Sedge tones, picked by name so a station always gets the same one. */
        val TONES = intArrayOf(0xFF247268.toInt(), 0xFF8A5A2B.toInt(), 0xFF4F6F8F.toInt(), 0xFF617F28.toInt(), 0xFF8C4A63.toInt(), 0xFF5B6770.toInt())

        fun tone(name: String) = TONES[(name.lowercase().hashCode() and 0x7FFFFFFF) % TONES.size]

        fun initial(name: String) = name.firstOrNull { it.isLetterOrDigit() }?.uppercase() ?: "♪"

        private fun tile(context: Context, name: String): Bitmap {
            val out = createBitmap(SIZE, SIZE)
            val canvas = Canvas(out)
            val tone = tone(name)
            canvas.drawColor(tone)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = ColorUtils.blendARGB(tone, 0xFFF8F9F5.toInt(), 0.9f)
                typeface = ResourcesCompat.getFont(context, R.font.young_serif)
                textSize = SIZE * 0.52f
                textAlign = Paint.Align.CENTER
            }
            val letter = initial(name)
            val box = Rect().also { paint.getTextBounds(letter, 0, letter.length, it) }
            canvas.drawText(letter, SIZE / 2f, SIZE / 2f - box.exactCenterY(), paint)
            return out
        }
    }
}
