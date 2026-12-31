package io.github.immanuelijn.onyx

import android.content.Context
import android.util.AtomicFile
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

data class Page(val url: String, val title: String, val time: Long = 0)

/** Settings. Immutable, so the network threads can read a whole copy at any time. */
data class Prefs(
    val search: String = "ddg",
    val shields: Boolean = true,
    val httpsFirst: Boolean = true,
    val clean: Boolean = true,
    val gpc: Boolean = true,
    val restore: Boolean = true,
    /** Sites where the user turned Shields off. */
    val off: Set<String> = emptySet(),
)

val ENGINES = listOf("ddg" to "DuckDuckGo", "brave" to "Brave Search", "startpage" to "Startpage", "mojeek" to "Mojeek", "ecosia" to "Ecosia")

/** What Onyx keeps, in the app's private folder on this phone and nowhere else. */
class Store(context: Context) {
    private val dir: File = context.filesDir
    private val disk = Executors.newSingleThreadExecutor()

    var prefs by mutableStateOf(Prefs())
        private set
    /** The same settings for other threads. */
    @Volatile var live = prefs
        private set
    val bookmarks = mutableStateListOf<Page>()
    val history = mutableStateListOf<Page>()
    var blocked by mutableStateOf(0L)

    init {
        read("prefs.json") { p ->
            change(Prefs(
                p.optString("search", "ddg"), p.optBoolean("shields", true), p.optBoolean("httpsFirst", true), p.optBoolean("clean", true),
                p.optBoolean("gpc", true), p.optBoolean("restore", true), p.optJSONArray("off").strings().toSet(),
            ), save = false)
            blocked = p.optLong("blocked")
        }
        read("bookmarks.json") { bookmarks += it.optJSONArray("pages").pages() }
        read("history.json") { history += it.optJSONArray("pages").pages() }
    }

    fun change(new: Prefs, save: Boolean = true) {
        prefs = new
        live = new
        if (save) savePrefs()
    }

    fun savePrefs() = write("prefs.json", JSONObject()
        .put("search", prefs.search).put("shields", prefs.shields).put("httpsFirst", prefs.httpsFirst).put("clean", prefs.clean)
        .put("gpc", prefs.gpc).put("restore", prefs.restore).put("off", JSONArray(prefs.off.toList())).put("blocked", blocked))

    fun toggleBookmark(url: String, title: String) {
        if (!bookmarks.removeAll { it.url == url }) bookmarks.add(0, Page(url, title.ifBlank { url }))
        write("bookmarks.json", JSONObject().put("pages", bookmarks.json()))
    }

    fun visit(url: String, title: String) {
        // The newest visit of a page is kept; 5,000 pages is months of browsing.
        history.removeAll { it.url == url }
        history.add(0, Page(url, title.ifBlank { url }, System.currentTimeMillis()))
        while (history.size > 5000) history.removeAt(history.lastIndex)
        saveHistory()
    }

    fun forget(page: Page) { history.remove(page); saveHistory() }
    fun clearHistory() { history.clear(); saveHistory() }
    private fun saveHistory() = write("history.json", JSONObject().put("pages", history.json()))

    fun saveSession(tabs: List<Page>, active: Int) = write("session.json", JSONObject().put("pages", tabs.json()).put("active", active))
    fun session(): Pair<List<Page>, Int> {
        var found: Pair<List<Page>, Int> = emptyList<Page>() to 0
        read("session.json") { found = it.optJSONArray("pages").pages() to it.optInt("active") }
        return found
    }

    private fun read(name: String, use: (JSONObject) -> Unit) {
        val file = AtomicFile(File(dir, name))
        if (!file.baseFile.exists()) return
        try {
            use(JSONObject(file.readFully().decodeToString()))
        } catch (e: Exception) {
            Log.w("Onyx", "cannot read $name, starting empty", e)
        }
    }

    private fun write(name: String, json: JSONObject) {
        val bytes = json.toString().encodeToByteArray()
        disk.execute {
            val file = AtomicFile(File(dir, name))
            var out: java.io.FileOutputStream? = null
            try {
                out = file.startWrite()
                out.write(bytes)
                file.finishWrite(out)
            } catch (e: java.io.IOException) {
                Log.w("Onyx", "cannot save $name", e)
                file.failWrite(out)
            }
        }
    }
}

private fun JSONArray?.strings() = if (this == null) emptyList() else List(length()) { getString(it) }
private fun JSONArray?.pages() = if (this == null) emptyList() else List(length()) { i -> getJSONObject(i).let { Page(it.getString("u"), it.optString("t"), it.optLong("d")) } }
private fun List<Page>.json() = JSONArray(map { JSONObject().put("u", it.url).put("t", it.title).put("d", it.time) })
