package io.github.immanuelijn.onyx

import android.Manifest
import android.app.DownloadManager
import android.app.role.RoleManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.PermissionRequest
import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.webkit.ProfileStore
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewFeature
import java.util.concurrent.Executors

/** Something only the user can decide, asked in a dialog. */
class Question(val title: String, val text: String, val yes: String, val answer: (Boolean) -> Unit)

/** What was long-pressed on a page. */
data class Pressed(val link: String?, val image: String?)

/** All tabs, and everything a tab needs from the phone. */
class Browser(val activity: MainActivity, val store: Store) {
    val tabs = mutableStateListOf<Tab>()
    var active by mutableStateOf<Tab?>(null)
        private set
    var question by mutableStateOf<Question?>(null)
    var pressed by mutableStateOf<Pressed?>(null)
    val background = Executors.newSingleThreadExecutor()
    val canBePrivate = WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)

    /** Fake-looking and http:// sites the user chose to open anyway, until Onyx closes. */
    private val allowedFakes = mutableSetOf<String>()
    private val allowedHttp = mutableSetOf<String>()
    private val upgraded = mutableMapOf<Tab, Upgrade>()

    /** The https address Onyx tried instead of an http one, and when it opened (0: not yet). */
    private class Upgrade(val url: String) { var opened = 0L }

    private var files: ValueCallback<Array<Uri>>? = null
    private var permitted: ((Boolean) -> Unit)? = null
    private var fullscreen: Pair<View, WebChromeClient.CustomViewCallback>? = null
    val isFullscreen get() = fullscreen != null

    private val pickFiles = activity.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val data = result.data
        val clip = data?.clipData
        val chosen = if (clip != null) List(clip.itemCount) { clip.getItemAt(it).uri } else listOfNotNull(data?.data)
        files?.onReceiveValue(chosen.toTypedArray())
        files = null
    }
    private val askPhone = activity.registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { given ->
        permitted?.invoke(given.values.any { it })
        permitted = null
    }
    private val askRole = activity.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {}

    init {
        // Left over if the phone stopped Onyx with private tabs open. Has to happen before the profile is used.
        // While Onyx still runs (only its window was closed) the profile can't be deleted, but it can be emptied.
        if (canBePrivate) try { ProfileStore.getInstance().deleteProfile(PRIVATE_PROFILE) } catch (_: IllegalStateException) { forgetPrivate() }
        ServiceWorkerController.getInstance().setServiceWorkerClient(Workers())
        if (canBePrivate) ProfileStore.getInstance().getOrCreateProfile(PRIVATE_PROFILE).serviceWorkerController.setServiceWorkerClient(Workers())
        val assets = activity.assets
        Thread {
            val read = { name: String -> assets.open(name).use { it.readBytes().decodeToString() } }
            Core.load(read("easylist.txt"), read("easyprivacy.txt"), read("easylist-cookies.txt"))
        }.start()
        val (pages, was) = if (store.prefs.restore) store.session() else emptyList<Page>() to 0
        // Restored tabs load when they're opened; only the one you were on loads now.
        tabs += pages.map { Tab(this, private = false, it.url, it.title) }
        tabs.getOrNull(was)?.let(::activate) ?: newTab()
    }

    // ---------- Tabs ----------

    fun add(tab: Tab, wake: Boolean = false): Tab {
        tabs.add(if (active == null) tabs.size else tabs.indexOf(active) + 1, tab)
        if (wake) tab.wake()
        activate(tab)
        return tab
    }

    fun newTab(private: Boolean = false) = add(Tab(this, private))

    fun activate(tab: Tab) {
        active?.takeIf { it !== tab }?.web?.onPause()
        active = tab
        // A restored address gets the same checks as a new one: it may have been saved behind a warning.
        if (tab.web == null && tab.url.isNotEmpty() && tab.notice == null && !decide(tab, tab.url, gesture = false)) tab.wake()
        tab.web?.onResume()
        // Private pages don't show in the app switcher or in screenshots.
        if (tab.private) activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        saveSession()
    }

    fun close(tab: Tab) {
        val at = tabs.indexOf(tab)
        if (at < 0) return
        tabs.removeAt(at)
        upgraded.remove(tab)
        tab.close()
        if (tab.private && tabs.none { it.private }) forgetPrivate()
        if (active === tab) {
            active = null
            (tabs.getOrNull(at) ?: tabs.lastOrNull())?.let(::activate) ?: newTab()
        }
        saveSession()
    }

    fun closeAll(private: Boolean) {
        for (tab in tabs.filter { it.private == private }) if (tab in tabs) close(tab)
    }

    fun saveSession() {
        val kept = tabs.filter { !it.private && it.url.isNotEmpty() }
        store.saveSession(kept.map { Page(it.url, it.title) }, kept.indexOf(active).coerceAtLeast(0))
    }

    /** The phone is short on memory: tabs in the background let go of theirs. */
    fun saveMemory() = tabs.filter { it !== active }.forEach { it.sleep() }

    // ---------- Where pages may go ----------

    fun shieldsOn(url: String): Boolean = store.live.shields && Core.site(url) !in store.live.off

    fun setShields(tab: Tab, on: Boolean) {
        val site = Core.site(tab.url) ?: return
        store.change(store.prefs.copy(off = if (on) store.prefs.off - site else store.prefs.off + site))
        tab.web?.reload()
    }

    /** Opens what the user typed or tapped in Onyx itself. */
    fun open(typed: String, tab: Tab = active ?: newTab()) {
        val url = Core.address(typed, store.prefs.search)
        if (!url.startsWith("http://") && !url.startsWith("https://")) return toast("Onyx only opens web addresses.")
        tab.notice = null
        if (!decide(tab, url, gesture = true)) tab.load(url)
        if (tab === active) tab.web?.onResume()
    }

    /** Checks an address before it loads. True: handled here, the page itself shouldn't go there. */
    fun decide(tab: Tab, url: String, gesture: Boolean): Boolean {
        val uri = Uri.parse(url)
        when (uri.scheme?.lowercase()) {
            "http", "https" -> {}
            "about", "data", "blob" -> return false
            "javascript", "file", "content" -> return true
            else -> { if (gesture) openElsewhere(url); return true }
        }
        val site = Core.site(url) ?: return false
        Core.imitates(url)?.takeIf { site !in allowedFakes }?.let {
            tab.url = url
            tab.notice = Notice.Fake(url, it)
            return true
        }
        val clean = if (store.prefs.clean && shieldsOn(url)) Core.clean(url) ?: url else url
        if (clean.startsWith("http://") && store.prefs.httpsFirst && site !in allowedHttp && !isLocal(uri.host.orEmpty())) {
            val secure = "https://" + clean.removePrefix("http://")
            val tried = upgraded[tab]
            if (tried?.url == secure && (tried.opened == 0L || SystemClock.elapsedRealtime() - tried.opened < 5000)) { // the site sent us straight back to http
                upgraded.remove(tab)
                tab.notice = Notice.NoHttps(clean, failed = false)
                return true
            }
            upgraded[tab] = Upgrade(secure)
            tab.load(secure)
            return true
        }
        if (clean != url) {
            tab.load(clean)
            return true
        }
        return false
    }

    fun opened(tab: Tab) { upgraded[tab]?.takeIf { it.opened == 0L }?.opened = SystemClock.elapsedRealtime() }

    fun failed(tab: Tab, url: String, why: String) {
        val tried = upgraded.remove(tab)?.takeIf { it.opened == 0L }?.url
        tab.progress = 100
        tab.notice = if (tried != null && Uri.parse(tried).host == Uri.parse(url).host) Notice.NoHttps("http://" + tried.removePrefix("https://"), failed = true)
        else Notice.Failed(url, why)
    }

    /** "Open anyway" on a fake-site or no-https warning. */
    fun openAnyway(tab: Tab, notice: Notice) {
        val url = when (notice) {
            is Notice.Fake -> notice.url.also { u -> Core.site(u)?.let(allowedFakes::add) }
            is Notice.NoHttps -> notice.url.also { u -> Core.site(u)?.let(allowedHttp::add) }
            is Notice.Failed -> notice.url
        }
        open(url, tab)
    }

    /** Phone numbers, mail and app links: another app opens them, after a yes. */
    private fun openElsewhere(url: String) {
        val intent = try {
            if (url.startsWith("intent:")) Intent.parseUri(url, Intent.URI_INTENT_SCHEME) else Intent(Intent.ACTION_VIEW, Uri.parse(url))
        } catch (_: java.net.URISyntaxException) { return }
        // A page may only reach what apps offer to websites, never a chosen part of an app.
        intent.addCategory(Intent.CATEGORY_BROWSABLE)
        intent.component = null
        intent.selector = null
        intent.clipData = null
        intent.flags = Intent.FLAG_ACTIVITY_NEW_TASK
        question = Question("Open another app?", "This page wants to open a \"${url.substringBefore(':')}\" link in another app.", "Open") { yes ->
            if (yes) try { activity.startActivity(intent) } catch (_: Exception) { toast("No app on this phone opens that.") }
        }
    }

    // ---------- What websites ask for ----------

    fun askSite(request: PermissionRequest) {
        val wants = request.resources.mapNotNull {
            when (it) {
                PermissionRequest.RESOURCE_VIDEO_CAPTURE -> Triple(it, Manifest.permission.CAMERA, "camera")
                PermissionRequest.RESOURCE_AUDIO_CAPTURE -> Triple(it, Manifest.permission.RECORD_AUDIO, "microphone")
                else -> null
            }
        }
        if (wants.isEmpty()) return request.deny()
        val what = wants.joinToString(" and ") { it.third }
        question = Question("Allow the $what?", "${request.origin.host} wants to use your $what.", "Allow") { yes ->
            if (!yes) request.deny()
            else phoneAllows(wants.map { it.second }) { ok -> if (ok) request.grant(wants.filter { has(it.second) }.map { it.first }.toTypedArray()) else request.deny() }
        }
    }

    fun askLocation(origin: String, callback: GeolocationPermissions.Callback) {
        question = Question("Share your location?", "${Uri.parse(origin).host} wants to know where you are.", "Share") { yes ->
            if (!yes) callback.invoke(origin, false, false)
            else phoneAllows(listOf(Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION)) { callback.invoke(origin, it, false) }
        }
    }

    private fun has(permission: String) = activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun phoneAllows(permissions: List<String>, then: (Boolean) -> Unit) {
        if (permissions.all(::has)) return then(true)
        permitted = then
        askPhone.launch(permissions.toTypedArray())
    }

    fun chooseFile(callback: ValueCallback<Array<Uri>>, params: WebChromeClient.FileChooserParams): Boolean {
        files?.onReceiveValue(null)
        files = callback
        val intent = params.createIntent().putExtra(Intent.EXTRA_ALLOW_MULTIPLE, params.mode == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE)
        return try {
            pickFiles.launch(intent)
            true
        } catch (_: android.content.ActivityNotFoundException) {
            files = null
            false
        }
    }

    // ---------- Downloads, sharing ----------

    fun download(tab: Tab, url: String, agent: String?, disposition: String?, mime: String?) {
        // shortcut: files a page makes itself (blob:, data:) can't be saved; needs a way for pages to hand bytes over.
        if (!URLUtil.isNetworkUrl(url)) return toast("Onyx can't save this kind of file yet.")
        val name = URLUtil.guessFileName(url, disposition, mime)
        question = Question("Download this file?", "$name\nfrom ${Uri.parse(url).host}", "Download") { yes ->
            if (!yes) return@Question
            try {
                val request = DownloadManager.Request(Uri.parse(url)).setMimeType(mime)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
                tab.cookies().getCookie(url)?.let { request.addRequestHeader("Cookie", it) }
                agent?.let { request.addRequestHeader("User-Agent", it) }
                activity.getSystemService(DownloadManager::class.java).enqueue(request)
                toast("Downloading $name")
            } catch (_: RuntimeException) { // storage missing, or the phone's download service turned off
                toast("This phone's storage isn't available right now, so $name wasn't downloaded.")
            }
        }
    }

    fun showDownloads() = try { activity.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)) } catch (_: Exception) { toast("No app on this phone shows downloads.") }

    fun longPress(tab: Tab): Boolean {
        val view = tab.web ?: return false
        val hit = view.hitTestResult
        when (hit.type) {
            WebView.HitTestResult.SRC_ANCHOR_TYPE -> pressed = Pressed(hit.extra, null)
            WebView.HitTestResult.IMAGE_TYPE -> pressed = Pressed(null, hit.extra)
            WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> {
                val image = hit.extra
                view.requestFocusNodeHref(Handler(Looper.getMainLooper()) { pressed = Pressed(it.data.getString("url"), image); true }.obtainMessage())
            }
            else -> return false
        }
        return true
    }

    fun share(url: String) = activity.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url), null))
    fun copy(url: String) = activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Link", url))
    fun toast(text: String) = Toast.makeText(activity, text, Toast.LENGTH_SHORT).show()

    // ---------- Full-screen video ----------

    fun enterFullscreen(view: View, callback: WebChromeClient.CustomViewCallback) {
        if (fullscreen != null) return callback.onCustomViewHidden()
        fullscreen = view to callback
        view.setBackgroundColor(android.graphics.Color.BLACK)
        (activity.window.decorView as FrameLayout).addView(view, FrameLayout.LayoutParams(-1, -1))
        activity.window.bars { it.hide(WindowInsets.Type.systemBars()) }
    }

    fun exitFullscreen() {
        val (view, callback) = fullscreen ?: return
        fullscreen = null
        (activity.window.decorView as FrameLayout).removeView(view)
        activity.window.bars { it.show(WindowInsets.Type.systemBars()) }
        callback.onCustomViewHidden()
    }

    private fun android.view.Window.bars(use: (WindowInsetsController) -> Unit) {
        if (android.os.Build.VERSION.SDK_INT >= 30) insetsController?.let {
            it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            use(it)
        }
    }

    // ---------- Forgetting ----------

    private fun forgetPrivate() {
        if (!canBePrivate) return
        val profile = ProfileStore.getInstance().getOrCreateProfile(PRIVATE_PROFILE)
        wipe(profile.cookieManager, profile.webStorage)
        profile.geolocationPermissions.clearAll()
    }

    /** Settings → Clear browsing data. */
    fun clearData() {
        store.clearHistory()
        wipe(CookieManager.getInstance(), WebStorage.getInstance())
        GeolocationPermissions.getInstance().clearAll()
        tabs.filter { !it.private }.forEach { it.web?.clearCache(true); it.web?.clearHistory() }
        toast("Browsing data cleared")
    }

    private fun wipe(cookies: CookieManager, storage: WebStorage) {
        cookies.removeAllCookies(null)
        cookies.flush()
        // Also covers the cache and service workers; older WebViews can only delete the sites' storage.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) WebStorageCompat.deleteBrowsingData(storage) {}
        else storage.deleteAllData()
    }

    // ---------- Default browser ----------

    fun becomeDefault() {
        val roles = activity.getSystemService(RoleManager::class.java)
        if (roles.isRoleHeld(RoleManager.ROLE_BROWSER)) return toast("Onyx is your default browser.")
        if (roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) askRole.launch(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER))
        else activity.startActivity(Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS))
    }

    /** Background scripts of websites go through Shields too. */
    inner class Workers : ServiceWorkerClient() {
        override fun shouldInterceptRequest(request: WebResourceRequest) = request.url.toString().let { url ->
            val page = request.requestHeaders["Referer"] ?: url
            if (url.startsWith("http") && shieldsOn(page) && Core.blocks(url, page, kind(request))) blockedResponse() else null
        }
    }
}

fun isLocal(host: String) = host == "localhost" || host.endsWith(".local") || host.startsWith("[") || host.all { it.isDigit() || it == '.' }
