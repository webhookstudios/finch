package io.github.webhookstudios.finch.core

import android.content.Context
import java.io.File
import java.util.Locale
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** A problem worth telling the person about, in words they can use. */
class FinchError(message: String) : Exception(message)

/**
 * The app's one way to its library, settings and directories. [revision] goes up whenever
 * something changed, so screens know to read again.
 */
object Finch {
    val json = Json { ignoreUnknownKeys = true; coerceInputValues = true }
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private val _revision = MutableStateFlow(0L)
    val revision: StateFlow<Long> = _revision

    private val _settings = MutableStateFlow(Settings())
    val settings: StateFlow<Settings> = _settings

    private val ready = CompletableDeferred<Unit>()
    val isReady get() = ready.isCompleted
    private lateinit var looks: android.content.SharedPreferences

    /** The folder in Finch's private storage. Tests use another, so they never touch a real library. */
    var folder = "finch"

    fun begin(context: Context) {
        // The look is needed for the very first frame, before the library has been read.
        looks = context.getSharedPreferences("look", Context.MODE_PRIVATE)
        _settings.value = Settings(
            theme = looks.getString("theme", null) ?: "sedge",
            scheme = looks.getString("scheme", null) ?: "system",
            accent = looks.getString("accent", null) ?: "",
        )
        scope.launch(Dispatchers.IO) {
            raw("start", args("data" to File(context.filesDir, folder).path, "country" to Locale.getDefault().country))
            _settings.value = json.decodeFromJsonElement(raw("settings", "{}"))
            ready.complete(Unit)
            changed()
        }
    }

    suspend fun awaitReady() = ready.await()

    fun changed() = _revision.update { it + 1 }

    private fun raw(method: String, args: String): JsonElement {
        val answer = json.parseToJsonElement(Native.call(method, args)).jsonObject
        answer["err"]?.let { throw FinchError(plain(it.jsonPrimitive.contentOrNull ?: "Something went wrong.")) }
        return answer["ok"] ?: JsonNull
    }

    /** The desktop app shows the technical cause of a failed connection; a phone needs the likely one. */
    private fun plain(message: String) = when {
        "failed to lookup address" in message || "Network is unreachable" in message -> "There's no internet connection. Your downloads still play."
        message.startsWith("Couldn't reach it (") -> "The other end isn't answering. Try again in a moment."
        else -> message
    }

    private fun args(vararg pairs: Pair<String, Any?>): String = JsonObject(pairs.associate { (k, v) -> k to toJson(v) }).toString()

    private fun toJson(v: Any?): JsonElement = when (v) {
        null -> JsonNull
        is JsonElement -> v
        is Boolean -> JsonPrimitive(v)
        is Number -> JsonPrimitive(v)
        is Iterable<*> -> JsonArray(v.map(::toJson))
        else -> JsonPrimitive(v.toString())
    }

    /** Asks for something without changing anything. */
    suspend fun ask(method: String, vararg pairs: Pair<String, Any?>): JsonElement = withContext(Dispatchers.IO) {
        ready.await()
        raw(method, args(*pairs))
    }

    suspend inline fun <reified T> get(method: String, vararg pairs: Pair<String, Any?>): T = json.decodeFromJsonElement(ask(method, *pairs))

    /** Changes something, then lets the screens know. */
    suspend fun act(method: String, vararg pairs: Pair<String, Any?>): JsonElement = ask(method, *pairs).also { changed() }

    /** For places that can't wait politely, such as another app asking for a picture. */
    fun askNow(method: String, vararg pairs: Pair<String, Any?>): JsonElement = runBlocking { ask(method, *pairs) }

    suspend fun set(vararg pairs: Pair<String, Any?>) = settle(ask("set", *pairs))

    /** Automatic downloads for one show, which can change which others are chosen. */
    suspend fun setAuto(feed: String, on: Boolean) = settle(ask("auto_show", "feed" to feed, "on" to on))

    private fun settle(answer: JsonElement) {
        val new: Settings = json.decodeFromJsonElement(answer)
        _settings.value = new
        looks.edit().putString("theme", new.theme).putString("scheme", new.scheme).putString("accent", new.accent).apply()
        changed()
    }
}

val JsonElement.text: String get() = (this as? JsonPrimitive)?.contentOrNull ?: ""
