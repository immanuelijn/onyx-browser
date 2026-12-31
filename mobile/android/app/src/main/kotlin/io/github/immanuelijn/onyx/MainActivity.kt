package io.github.immanuelijn.onyx

import android.app.SearchManager
import android.content.ComponentCallbacks2
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

class MainActivity : ComponentActivity() {
    private lateinit var browser: Browser

    override fun onCreate(state: Bundle?) {
        enableEdgeToEdge(SystemBarStyle.dark(0), SystemBarStyle.dark(0))
        super.onCreate(state)
        browser = Browser(this, Store(this))
        if (state == null) follow(intent)
        setContent { OnyxApp(browser) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        follow(intent)
    }

    /** A link or search from another app opens in its own tab. */
    private fun follow(intent: Intent) {
        val wanted = when (intent.action) {
            Intent.ACTION_VIEW -> intent.dataString?.takeIf { it.startsWith("http://", true) || it.startsWith("https://", true) }
            Intent.ACTION_WEB_SEARCH -> intent.getStringExtra(SearchManager.QUERY)
            else -> null
        } ?: return
        browser.open(wanted, browser.active?.takeIf { it.url.isEmpty() && !it.private } ?: browser.newTab())
    }

    override fun onPause() {
        super.onPause()
        browser.active?.web?.onPause()
        browser.saveSession()
    }

    override fun onResume() {
        super.onResume()
        browser.active?.web?.onResume()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) browser.saveMemory()
    }

    override fun onDestroy() {
        browser.tabs.forEach { it.close() }
        super.onDestroy()
    }
}
