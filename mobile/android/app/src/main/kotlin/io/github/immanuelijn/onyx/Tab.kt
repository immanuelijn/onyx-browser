package io.github.immanuelijn.onyx

import android.graphics.Bitmap
import android.net.Uri
import android.net.http.SslError
import android.os.Bundle
import android.os.Message
import android.view.View
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.webkit.ProfileStore
import androidx.webkit.ScriptHandler
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.util.concurrent.atomic.AtomicInteger

/** Shown in place of the page. */
sealed interface Notice {
    data class Fake(val url: String, val real: String) : Notice
    /** [failed]: the web view sits on its own error page for the https address. */
    data class NoHttps(val url: String, val failed: Boolean) : Notice
    data class Failed(val url: String, val why: String) : Notice
}

const val PRIVATE_PROFILE = "private"

/** One tab. [web] is null for the new tab page, and for a restored tab nobody opened yet. */
class Tab(private val browser: Browser, val private: Boolean, url: String = "", title: String = "") {
    val id = View.generateViewId()
    var url by mutableStateOf(url)
    var title by mutableStateOf(title)
    var progress by mutableIntStateOf(100)
    var canBack by mutableStateOf(false)
    var canForward by mutableStateOf(false)
    var blocked by mutableIntStateOf(0)
    var notice by mutableStateOf<Notice?>(null)
    var desktop by mutableStateOf(false)
        private set
    var web by mutableStateOf<WebView?>(null)
        private set

    /** The page being loaded, for the network threads. */
    @Volatile private var page = url
    private val count = AtomicInteger()
    private var gpc: ScriptHandler? = null
    private var asleep: Bundle? = null

    /** Makes the web view when it's first needed. */
    fun wake(): WebView = web ?: WebView(browser.activity).also {
        setUp(it)
        web = it
        val saved = asleep
        asleep = null
        if ((saved == null || it.restoreState(saved) == null) && url.isNotEmpty()) it.loadUrl(url)
    }

    /** Frees the web view's memory; the tab comes back with its Back list when it's opened. */
    fun sleep() {
        val view = web ?: return
        asleep = Bundle().also { view.saveState(it) }
        close()
    }

    fun close() {
        val view = web ?: return
        web = null
        gpc = null
        progress = 100
        (view.parent as? android.view.ViewGroup)?.removeView(view)
        view.stopLoading()
        view.destroy()
    }

    fun load(url: String) {
        notice = null
        page = url
        this.url = url
        asleep = null
        web?.loadUrl(url) ?: wake()
    }

    /** Back: out of a warning, or to the page before. False when there's nothing to go back to. */
    fun back(): Boolean {
        val left = notice
        val moved = left == null || left is Notice.Failed || left is Notice.NoHttps && left.failed
        if (moved && !canBack && left !is Notice.NoHttps) return false
        notice = null
        when {
            !moved -> url = web?.url.orEmpty() // the page the warning came from, or the new tab page
            canBack -> web?.goBack()
            else -> { url = ""; close() }
        }
        return true
    }

    fun showDesktop(on: Boolean) {
        desktop = on
        web?.let { it.settings.userAgentString = agent(it); it.settings.useWideViewPort = true; it.reload() }
    }

    fun applyGpc() {
        val view = web ?: return
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return
        gpc?.remove()
        gpc = if (browser.store.prefs.gpc) WebViewCompat.addDocumentStartJavaScript(view, GPC_JS, setOf("*")) else null
    }

    private fun agent(view: WebView): String {
        // Without the "embedded in an app" marks: they only help sites tell Onyx's users apart.
        val phone = WebSettings.getDefaultUserAgent(view.context).replace("; wv", "").replace(Regex("Version/\\S+ "), "")
        return if (desktop) phone.replace(Regex("\\(Linux; Android[^)]*\\)"), "(X11; Linux x86_64)").replace(" Mobile", "") else phone
    }

    private fun setUp(view: WebView) {
        if (private) WebViewCompat.setProfile(view, PRIVATE_PROFILE) // before anything else touches the view
        view.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = true
            displayZoomControls = false
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            setSupportMultipleWindows(true)
            userAgentString = agent(view)
        }
        cookies().setAcceptThirdPartyCookies(view, false)
        view.setBackgroundColor(android.graphics.Color.BLACK) // no white flash before the first page
        view.webViewClient = Client()
        view.webChromeClient = Chrome()
        view.setDownloadListener { url, agent, disposition, mime, _ -> browser.download(this, url, agent, disposition, mime) }
        view.setOnLongClickListener { browser.longPress(this) }
        gpc = null
        web = view
        applyGpc()
    }

    fun cookies(): CookieManager =
        if (private) ProfileStore.getInstance().getOrCreateProfile(PRIVATE_PROFILE).cookieManager else CookieManager.getInstance()

    /** Hides ads that come with the page itself. Twice: named elements first, then by the names it uses. */
    private fun hideAds(view: WebView, url: String) {
        if (!url.startsWith("http") || !browser.shieldsOn(url)) return
        view.evaluateJavascript("(function(){$NAMES_JS})()") { names ->
            if (web !== view) return@evaluateJavascript
            browser.background.execute {
                val css = Core.css(url, null) + Core.css(url, names)
                if (css.isNotEmpty()) view.post { if (web === view) view.evaluateJavascript("($STYLE_JS)(${JSONObject.quote(css)})", null) }
            }
        }
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
            request.isForMainFrame && browser.decide(this@Tab, request.url.toString(), request.hasGesture())

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url.toString()
            if (request.isForMainFrame) {
                page = url
                count.set(0)
                view.post { blocked = 0 }
                return null
            }
            if (!url.startsWith("http") || !browser.shieldsOn(page) || !Core.blocks(url, page, kind(request))) return null
            val n = count.incrementAndGet()
            view.post { blocked = n; browser.store.blocked++ }
            return blockedResponse()
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            page = url
            this@Tab.url = url
            title = ""
            if (notice !is Notice.Fake && notice !is Notice.NoHttps) notice = null
            hideAds(view, url)
        }

        override fun onPageCommitVisible(view: WebView, url: String) {
            browser.opened(this@Tab)
            view.setBackgroundColor(android.graphics.Color.WHITE) // pages that set no background expect white
            hideAds(view, url)
        }

        override fun onPageFinished(view: WebView, url: String) {
            hideAds(view, url)
            // shortcut: ads a page adds itself more than 3 s after loading stay visible; watch the page if users notice.
            view.postDelayed({ if (web === view && this@Tab.url == url) hideAds(view, url) }, 3000)
            browser.store.savePrefs()
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            this@Tab.url = url
            canBack = view.canGoBack()
            canForward = view.canGoForward()
            if (!private && notice == null && url.startsWith("http")) browser.store.visit(url, view.title.orEmpty())
            browser.saveSession()
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (request.isForMainFrame) browser.failed(this@Tab, request.url.toString(), why(error))
        }

        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            handler.cancel() // never opened anyway: someone may be reading along
            if (Core.site(error.url) == Core.site(page)) {
                browser.failed(this@Tab, error.url, "This site's security certificate isn't valid, so Onyx didn't open it. Someone could be pretending to be this site.")
            }
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            val was = url
            close()
            notice = Notice.Failed(was, "This page stopped working.")
            return true
        }
    }

    private inner class Chrome : WebChromeClient() {
        override fun onProgressChanged(view: WebView, now: Int) { progress = now }

        override fun onReceivedTitle(view: WebView, new: String) {
            title = new
            if (!private && notice == null && url.startsWith("http")) browser.store.visit(url, new)
            browser.saveSession()
        }

        override fun onShowCustomView(view: View, callback: CustomViewCallback) = browser.enterFullscreen(view, callback)
        override fun onHideCustomView() = browser.exitFullscreen()

        // Pop-ups open only from a tap.
        override fun onCreateWindow(view: WebView, dialog: Boolean, userGesture: Boolean, result: Message): Boolean {
            if (!userGesture) return false
            val tab = browser.add(Tab(browser, private), wake = true)
            (result.obj as WebView.WebViewTransport).webView = tab.web
            result.sendToTarget()
            return true
        }

        override fun onCloseWindow(window: WebView) = browser.close(this@Tab)

        override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean =
            browser.chooseFile(callback, params)

        override fun onPermissionRequest(request: PermissionRequest) = browser.askSite(request)
        override fun onPermissionRequestCanceled(request: PermissionRequest) { browser.question = null }
        override fun onGeolocationPermissionsShowPrompt(origin: String, callback: GeolocationPermissions.Callback) = browser.askLocation(origin, callback)
        override fun onGeolocationPermissionsHidePrompt() { browser.question = null }
    }
}

private fun why(error: WebResourceError) = when (error.errorCode) {
    WebViewClient.ERROR_HOST_LOOKUP -> "There's no website at this address, or you're offline."
    WebViewClient.ERROR_CONNECT, WebViewClient.ERROR_IO -> "The website can't be reached right now. Check your connection."
    WebViewClient.ERROR_TIMEOUT -> "The website took too long to answer."
    WebViewClient.ERROR_UNSAFE_RESOURCE -> "This website is known to be dangerous, so it wasn't opened."
    WebViewClient.ERROR_REDIRECT_LOOP -> "The website keeps sending you in circles. Clearing its cookies can help."
    else -> "Something went wrong (${error.description.removePrefix("net::")})."
}

/** Blocked requests fail like a refused one, so pages notice and carry on. */
fun blockedResponse() = WebResourceResponse("text/plain", "utf-8", 403, "Blocked by Onyx", emptyMap(), ByteArrayInputStream(ByteArray(0)))

/** WebView doesn't say what a request is for; the headers and the address do. */
fun kind(request: WebResourceRequest): String {
    val accept = request.requestHeaders["Accept"].orEmpty()
    val file = request.url.path.orEmpty().substringAfterLast('/').substringAfterLast('.', "").lowercase()
    return when {
        accept.startsWith("text/css") || file == "css" -> "stylesheet"
        accept.startsWith("image/") || file in setOf("png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "ico") -> "image"
        accept.startsWith("text/html") -> "subdocument"
        file in setOf("js", "mjs") -> "script"
        file in setOf("woff", "woff2", "ttf", "otf") -> "font"
        file in setOf("mp4", "webm", "mp3", "m4a", "ogg", "m3u8", "ts") -> "media"
        "Origin" in request.requestHeaders -> "xmlhttprequest"
        else -> "script"
    }
}

/** "Do not sell or share my data", in the form websites check for. */
private const val GPC_JS = "try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true})}catch(e){}"

/** Class and id names on the page. The answer comes back as text; pages get no way into the app. */
private const val NAMES_JS = "const c=new Set(),i=new Set();for(const e of document.querySelectorAll('[class],[id]')){if(e.id)i.add(String(e.id));for(const n of e.classList)c.add(n)}return{c:[...c].slice(0,6000),i:[...i].slice(0,6000)}"

// A constructed style sheet: a page's own security policy (CSP) would refuse a <style> element.
private const val STYLE_JS = "function(css){let s=[...document.adoptedStyleSheets].find((x)=>x.onyx);if(!s){s=new CSSStyleSheet();s.onyx=true;document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}s.replaceSync(css)}"
