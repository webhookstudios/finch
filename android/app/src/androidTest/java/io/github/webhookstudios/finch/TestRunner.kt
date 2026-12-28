package io.github.webhookstudios.finch

import android.app.Application
import androidx.test.runner.AndroidJUnitRunner
import io.github.webhookstudios.finch.core.Finch
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.concurrent.thread
import kotlin.math.PI
import kotlin.math.sin

/** Starts Finch with a made-up library in its own folder, played from a server on the phone itself. */
class TestRunner : AndroidJUnitRunner() {
    override fun callApplicationOnCreate(app: Application) {
        Finch.folder = "finch-test"
        val dir = File(app.filesDir, Finch.folder)
        dir.deleteRecursively()
        dir.mkdirs()
        val now = System.currentTimeMillis() / 1000
        fun ep(id: String, title: String, secs: Int, age: Int) =
            """{"id":"$id","title":"$title","date":${now - age * 3600},"duration":$secs,"url":"$SITE/$id.wav","mime":"audio/wav"}"""
        File(dir, "library.json").writeText(
            """{"podcasts":[
              {"feed":"$SITE/birds","title":"The Bird Hour","author":"Ada","image":"$SITE/cover.png?run=$now","refreshed":$now,"episodes":[${ep("dusk", "Finches at dusk", 300, 1)},${ep("short", "A very short one", 4, 2)},${ep("owls", "Owls", 200, 3)}]},
              {"feed":"$SITE/news","title":"Morning News Daily","refreshed":$now,"episodes":[${ep("monday", "Monday", 100, 5)}]}],
              "favorites":[
                {"uuid":"river","name":"Jazz River","url":"$SITE/radio?song=Blue%20Finch","countrycode":"US"},
                {"uuid":"gone","name":"Closed Station","url":"$SITE/nothing"},
                {"uuid":"unreachable","name":"Silent Station","url":"http://127.0.0.1:8999/radio"},
                {"uuid":"harbor","name":"Harbor Radio","url":"$SITE/radio?song=Low%20Tide"}]}""",
        )
        TestServer.tone = context.assets.open("tone.mp3").use { it.readBytes() }
        TestServer.start()
        super.callApplicationOnCreate(app)
    }

    companion object {
        const val SITE = "http://127.0.0.1:8931"
    }
}

/** Podcast episodes and an endless radio stream that names its songs, as real stations do. */
object TestServer {
    private const val RATE = 8000
    lateinit var tone: ByteArray
    /** While true, radio connections are cut and new ones refused, as in a tunnel. */
    @Volatile var tunnel = false
    /** While true, episodes stop forty seconds short of what they claim to be. */
    @Volatile var cut = false
    val asked = java.util.Collections.synchronizedList(mutableListOf<String>())

    fun start() {
        val server = ServerSocket(8931, 50, InetAddress.getByName("127.0.0.1"))
        thread(isDaemon = true) { while (true) { val s = server.accept(); thread(isDaemon = true) { runCatching { s.use(::answer) } } } }
    }

    private fun answer(s: Socket) {
        val lines = s.getInputStream().bufferedReader().let { r -> generateSequence { r.readLine()?.ifEmpty { null } }.toList() }
        val path = lines.first().split(' ')[1]
        asked += path
        val from = lines.firstOrNull { it.startsWith("Range:", true) }?.let { Regex("bytes=(\\d+)").find(it)?.groupValues?.get(1)?.toInt() } ?: 0
        val out = s.getOutputStream()
        when {
            path.startsWith("/radio") && tunnel -> return
            path.startsWith("/radio") -> radio(out, android.net.Uri.parse(path).getQueryParameter("song").orEmpty())
            path.startsWith("/cover.png") -> {
                val b = android.graphics.Bitmap.createBitmap(300, 300, android.graphics.Bitmap.Config.ARGB_8888).apply { eraseColor(0xFFCC4400.toInt()) }
                file(out, ByteArrayOutputStream().also { b.compress(android.graphics.Bitmap.CompressFormat.PNG, 90, it) }.toByteArray(), "image/png", 0)
            }
            path.endsWith(".wav") -> file(out, wav(if ("short" in path) 4 else 200), "audio/wav", from)
            else -> out.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".toByteArray())
        }
        out.flush()
    }

    private fun file(out: OutputStream, body: ByteArray, type: String, from: Int) {
        val end = if (cut && type == "audio/wav") body.size - 40 * RATE * 2 else body.size
        if (from >= end) return out.write("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
        val head = if (from > 0) "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes $from-${body.size - 1}/${body.size}\r\n" else "HTTP/1.1 200 OK\r\n"
        out.write("${head}Content-Type: $type\r\nAccept-Ranges: bytes\r\nContent-Length: ${body.size - from}\r\nConnection: close\r\n\r\n".toByteArray())
        out.write(body, from, end - from)
    }

    private fun header(bytes: Int) = ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN).apply {
        put("RIFF".toByteArray()); putInt(bytes + 36); put("WAVEfmt ".toByteArray()); putInt(16); putShort(1); putShort(1)
        putInt(RATE); putInt(RATE * 2); putShort(2); putShort(16); put("data".toByteArray()); putInt(bytes)
    }.array()

    private fun tone(samples: Int): ByteArray = ByteBuffer.allocate(samples * 2).order(ByteOrder.LITTLE_ENDIAN).apply {
        repeat(samples) { putShort((sin(2 * PI * 440 * it / RATE) * 3000).toInt().toShort()) }
    }.array()

    private fun wav(seconds: Int) = header(seconds * RATE * 2) + tone(seconds * RATE)

    /** MP3 at 4000 bytes a second, three seconds ahead, with the song's name in between. */
    private fun radio(out: OutputStream, song: String) {
        val every = 1000
        out.write("HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-name: Test\r\nicy-metaint: $every\r\nConnection: close\r\n\r\n".toByteArray())
        val words = "StreamTitle='$song';".toByteArray()
        val blocks = (words.size + 15) / 16
        val note = byteArrayOf(blocks.toByte()) + words.copyOf(blocks * 16)
        var at = 0
        while (!tunnel) {
            out.write(ByteArray(every) { tone[(at + it) % tone.size] })
            out.write(note)
            out.flush()
            at += every
            if (at > 12_000) Thread.sleep(230)
        }
    }
}
