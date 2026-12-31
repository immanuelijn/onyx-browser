package io.github.immanuelijn.onyx

import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView

/** What covers the page right now. */
enum class Screen { Page, Address, Tabs, Bookmarks, History, Settings }

private const val HOME = "https://github.com/immanuelijn/onyx-browser"

@Composable
fun OnyxApp(browser: Browser) = MaterialTheme(Look.colors) {
    var screen by remember { mutableStateOf(Screen.Page) }
    val tab = browser.active ?: return@MaterialTheme
    val leave = { screen = Screen.Page }

    BackHandler {
        when {
            browser.isFullscreen -> browser.exitFullscreen()
            screen != Screen.Page -> leave()
            tab.back() -> {}
            else -> browser.activity.moveTaskToBack(true)
        }
    }

    Box(Modifier.fillMaxSize().background(Color.Black).windowInsetsPadding(WindowInsets.safeDrawing)) {
        PageScreen(browser, tab) { screen = it }
        when (screen) {
            Screen.Page -> {}
            Screen.Address -> AddressScreen(browser, tab, leave)
            Screen.Tabs -> TabsScreen(browser, leave)
            Screen.Bookmarks -> PagesScreen("Bookmarks", browser.store.bookmarks, "Pages you bookmark show up here.", { browser.store.toggleBookmark(it.url, it.title) }, { leave(); browser.open(it.url) }, leave)
            Screen.History -> PagesScreen("History", browser.store.history, "Pages you visit show up here. Private tabs never do.", browser.store::forget, { leave(); browser.open(it.url) }, leave)
            Screen.Settings -> SettingsScreen(browser, leave)
        }
    }
    browser.question?.let { q ->
        val answer = { yes: Boolean -> browser.question = null; q.answer(yes) }
        AlertDialog(
            onDismissRequest = { answer(false) }, shape = Look.corner, containerColor = Look.panel,
            title = { Text(q.title) }, text = { Text(q.text) },
            confirmButton = { TextButton({ answer(true) }) { Text(q.yes) } },
            dismissButton = { TextButton({ answer(false) }) { Text("Cancel") } },
        )
    }
    browser.pressed?.let { PressedMenu(browser, tab, it) }
}

// ---------- The page, with the bars around it ----------

@Composable
private fun PageScreen(browser: Browser, tab: Tab, go: (Screen) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    var shields by remember { mutableStateOf(false) }
    var finding by remember(tab) { mutableStateOf(false) }

    Column(Modifier.fillMaxSize()) {
        AddressBar(browser, tab, { shields = true }) { go(Screen.Address) }
        Box(Modifier.fillMaxWidth().height(2.dp)) {
            if (tab.progress < 100) LinearProgressIndicator({ tab.progress / 100f }, Modifier.fillMaxSize(), color = Look.accent, trackColor = Color.Transparent, drawStopIndicator = {})
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (tab.url.isEmpty()) NewTab(browser, tab) { go(Screen.Address) }
            else AndroidView({ FrameLayout(it) }, Modifier.fillMaxSize()) { frame ->
                val web = tab.web
                if (frame.getChildAt(0) !== web) {
                    frame.removeAllViews()
                    web?.let { (it.parent as? ViewGroup)?.removeView(it); frame.addView(it, FrameLayout.LayoutParams(-1, -1)) }
                }
            }
            tab.notice?.let { NoticeScreen(browser, tab, it) }
        }
        if (finding) FindBar(tab) { finding = false }
        Row(Modifier.fillMaxWidth().background(Look.panel), Arrangement.SpaceAround, Alignment.CenterVertically) {
            Press(Icons.back, "Back", on = tab.canBack || tab.notice is Notice.Fake || tab.notice is Notice.NoHttps) { tab.back() }
            Press(Icons.forward, "Forward", on = tab.canForward) { tab.notice = null; tab.web?.goForward() }
            Press(Icons.plus, "New tab") { browser.newTab(tab.private) }
            val open = browser.tabs.size
            Box(Modifier.size(48.dp).clickable(role = Role.Button) { go(Screen.Tabs) }.semantics { contentDescription = "$open open tabs" }, Alignment.Center) {
                Text(if (open > 99) "99" else "$open", Modifier.border(1.5.dp, Look.text, Look.corner).widthIn(min = 24.dp).padding(horizontal = 6.dp, vertical = 2.dp), Look.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            }
            Press(Icons.more, "Menu") { menu = true }
        }
    }
    if (menu) PageMenu(browser, tab, { menu = false }, { finding = true }, go)
    if (shields) ShieldsPanel(browser, tab) { shields = false }
}

@Composable
private fun AddressBar(browser: Browser, tab: Tab, shields: () -> Unit, edit: () -> Unit) {
    val site = remember(tab.url) { Core.site(tab.url) }
    Row(Modifier.fillMaxWidth().padding(8.dp).clip(Look.corner).background(Look.raised), verticalAlignment = Alignment.CenterVertically) {
        if (site != null) {
            val on = browser.shieldsOn(tab.url).also { browser.store.prefs }
            Press(if (on) Icons.shield else Icons.shieldOff, if (on) "Shields on, ${tab.blocked} blocked" else "Shields off", tint = if (on) Look.gold else Look.muted, press = shields)
        } else Press(if (tab.private) Icons.mask else Icons.search, "Search or type an address", tint = Look.muted, press = edit)
        Text(
            if (site == null) (if (tab.private) "Private: search or type an address" else "Search or type an address") else tab.url.substringAfter("://").substringBefore('/').removePrefix("www."),
            Modifier.weight(1f).heightIn(min = 48.dp).clickable(onClickLabel = "Edit the address", onClick = edit).wrapContentHeight(),
            if (site == null) Look.muted else Look.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        if (tab.url.startsWith("http://")) Text("Not secure", color = Look.danger, fontSize = 12.sp)
        if (site != null) {
            if (tab.progress < 100) Press(Icons.close, "Stop") { tab.web?.stopLoading() } else Press(Icons.reload, "Reload") { tab.notice = null; tab.web?.reload() ?: tab.wake() }
        }
    }
}

@Composable
private fun NewTab(browser: Browser, tab: Tab, edit: () -> Unit) = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
    Spacer(Modifier.height(32.dp))
    Image(painterResource(R.drawable.icon_foreground), null, Modifier.size(132.dp))
    if (tab.private) {
        Text("Private tab", color = Look.text, fontSize = 24.sp, fontWeight = FontWeight.SemiBold)
        Text(
            "Onyx forgets the pages, cookies and logins of private tabs when you close the last one. Websites, your internet provider and your employer or school can still see your visits.",
            Modifier.padding(top = 10.dp).widthIn(max = 420.dp), Look.muted, fontSize = 15.sp, lineHeight = 21.sp,
        )
    } else Text("${"%,d".format(browser.store.blocked)} ads and trackers blocked", color = Look.muted, fontSize = 15.sp)
    Row(
        Modifier.padding(top = 28.dp).widthIn(max = 520.dp).fillMaxWidth().heightIn(min = 54.dp).clip(Look.corner).border(1.dp, Look.line, Look.corner).background(Look.panel).clickable(role = Role.Button, onClick = edit).padding(horizontal = 16.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Icon(Icons.search, null, tint = Look.muted)
        Text("Search with ${ENGINES.first { it.first == browser.store.prefs.search }.second}", color = Look.muted, fontSize = 16.sp)
    }
    if (!tab.private) Column(Modifier.padding(top = 20.dp).widthIn(max = 520.dp)) {
        browser.store.bookmarks.take(8).forEach { Line(it.title, icon = Icons.star, below = it.url.substringAfter("://")) { browser.open(it.url) } }
    }
}

@Composable
private fun NoticeScreen(browser: Browser, tab: Tab, notice: Notice) = Column(
    Modifier.fillMaxSize().background(Color.Black).verticalScroll(rememberScrollState()).padding(28.dp), Arrangement.spacedBy(14.dp, Alignment.CenterVertically),
) {
    val (title, text) = when (notice) {
        is Notice.Fake -> "Did you mean ${notice.real}?" to "You're about to open ${notice.url.substringAfter("://").substringBefore('/')}. It looks like ${notice.real}, but it's a different website. Fake sites like this are used to steal passwords and payment details."
        is Notice.NoHttps -> "This site isn't secure" to "${notice.url.substringAfter("://").substringBefore('/')} doesn't offer a secure connection. Others on your network could read or change what you see and type there."
        is Notice.Failed -> "This page didn't open" to notice.why
    }
    Text(title, color = Look.text, fontSize = 26.sp, fontWeight = FontWeight.SemiBold, lineHeight = 32.sp)
    Text(text, color = Look.muted, fontSize = 16.sp, lineHeight = 23.sp)
    Spacer(Modifier.height(6.dp))
    when (notice) {
        is Notice.Fake -> {
            Solid("Go to ${notice.real}") { browser.open("https://${notice.real}", tab) }
            Quiet("Go back", press = { tab.back() })
            TextButton({ browser.openAnyway(tab, notice) }) { Text("Open it anyway", color = Look.muted) }
        }
        is Notice.NoHttps -> {
            Solid("Go back", press = { tab.back() })
            TextButton({ browser.openAnyway(tab, notice) }) { Text("Open it anyway", color = Look.muted) }
        }
        is Notice.Failed -> Solid("Try again") { browser.openAnyway(tab, notice) }
    }
}

@Composable
private fun FindBar(tab: Tab, close: () -> Unit) {
    var text by remember { mutableStateOf("") }
    var found by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    DisposableEffect(tab.web) {
        tab.web?.setFindListener { at, of, done -> if (done) found = if (of == 0) "None" else "${at + 1} of $of" }
        onDispose { tab.web?.clearMatches(); tab.web?.setFindListener(null) }
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Row(Modifier.fillMaxWidth().background(Look.raised).padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        Field(TextFieldValue(text, TextRange(text.length)), "Find in page", Modifier.weight(1f).focusRequester(focus), ImeAction.Search, { tab.web?.findNext(true) }) { text = it.text; if (text.isEmpty()) found = ""; tab.web?.findAllAsync(text) }
        Text(found, color = Look.muted, fontSize = 13.sp)
        Press(Icons.up, "Previous match") { tab.web?.findNext(false) }
        Press(Icons.down, "Next match") { tab.web?.findNext(true) }
        Press(Icons.close, "Close find", press = close)
    }
}

@Composable
private fun Field(value: TextFieldValue, hint: String, modifier: Modifier, action: ImeAction, done: () -> Unit, change: (TextFieldValue) -> Unit) = BasicTextField(
    value, change, modifier.heightIn(min = 48.dp).semantics { contentDescription = hint }, singleLine = true, textStyle = TextStyle(Look.text, 16.sp), cursorBrush = SolidColor(Look.accent),
    keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Uri, imeAction = action), keyboardActions = KeyboardActions { done() },
    decorationBox = { field -> Box(contentAlignment = Alignment.CenterStart) { if (value.text.isEmpty()) Text(hint, color = Look.muted, fontSize = 16.sp); field() } },
)

// ---------- Panels ----------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Panel(close: () -> Unit, content: @Composable ColumnScope.() -> Unit) =
    ModalBottomSheet(close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), shape = Look.corner, containerColor = Look.panel) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 12.dp), content = content)
    }

@Composable
private fun PageMenu(browser: Browser, tab: Tab, close: () -> Unit, find: () -> Unit, go: (Screen) -> Unit) = Panel(close) {
    val then = { act: () -> Unit -> { close(); act() } }
    Line("New tab", icon = Icons.plus, press = then { browser.newTab() })
    if (browser.canBePrivate) Line("New private tab", icon = Icons.mask, press = then { browser.newTab(private = true) })
    if (tab.url.startsWith("http")) {
        val saved = browser.store.bookmarks.any { it.url == tab.url }
        Line(if (saved) "Remove bookmark" else "Bookmark this page", icon = Icons.star, tint = if (saved) Look.gold else Look.text, press = then { browser.store.toggleBookmark(tab.url, tab.title) })
        Line("Find in page", icon = Icons.search, press = then(find))
        Line("Share", icon = Icons.open, press = then { browser.share(tab.url) })
        Line(if (tab.desktop) "Phone version of this site" else "Computer version of this site", icon = Icons.desktop, press = then { tab.showDesktop(!tab.desktop) })
    }
    HorizontalDivider(color = Look.line)
    Line("Bookmarks", icon = Icons.star, press = then { go(Screen.Bookmarks) })
    Line("History", icon = Icons.history, press = then { go(Screen.History) })
    Line("Downloads", icon = Icons.download, press = then { browser.showDownloads() })
    Line("Settings", icon = Icons.settings, press = then { go(Screen.Settings) })
}

@Composable
private fun ShieldsPanel(browser: Browser, tab: Tab, close: () -> Unit) = Panel(close) {
    val site = Core.site(tab.url).orEmpty()
    val on = browser.shieldsOn(tab.url).also { browser.store.prefs }
    Text(site, Modifier.padding(horizontal = 20.dp), Look.text, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
    Text(if (on) "${tab.blocked} ads and trackers blocked on this page" else "Ads and trackers are allowed on this site", Modifier.padding(horizontal = 20.dp, vertical = 6.dp), Look.muted, fontSize = 15.sp)
    if (browser.store.prefs.shields) Toggle("Shields for this site", "Turn off if the site doesn't work right.", on) { browser.setShields(tab, it) }
    else Text("Shields are off for all sites in Settings.", Modifier.padding(20.dp), Look.muted)
}

@Composable
private fun PressedMenu(browser: Browser, tab: Tab, on: Pressed) {
    val close = { browser.pressed = null }
    val then = { act: () -> Unit -> { close(); act() } }
    Panel(close) {
        Text(on.link ?: on.image.orEmpty(), Modifier.padding(horizontal = 20.dp, vertical = 4.dp), Look.muted, fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        on.link?.let { link ->
            Line("Open in new tab", icon = Icons.plus, press = then { browser.open(link, browser.newTab(tab.private)) })
            if (browser.canBePrivate && !tab.private) Line("Open in private tab", icon = Icons.mask, press = then { browser.open(link, browser.newTab(private = true)) })
            Line("Copy link", icon = Icons.open, press = then { browser.copy(link) })
            Line("Share link", icon = Icons.open, press = then { browser.share(link) })
        }
        on.image?.let { Line("Save image", icon = Icons.download, press = then { browser.download(tab, it, null, null, null) }) }
    }
}

// ---------- Full screens ----------

@Composable
private fun Full(title: String, close: () -> Unit, end: @Composable () -> Unit = {}, content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.fillMaxSize().background(Color.Black)) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Press(Icons.back, "Back to the page", press = close)
            Text(title, Modifier.weight(1f), Look.text, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
            end()
        }
        content()
    }

@Composable
private fun AddressScreen(browser: Browser, tab: Tab, close: () -> Unit) {
    var typed by remember { mutableStateOf(TextFieldValue(tab.url, TextRange(0, tab.url.length))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val go = { text: String -> if (text.isNotBlank()) { close(); browser.open(text, tab) } }
    Column(Modifier.fillMaxSize().background(Color.Black)) {
        Row(Modifier.fillMaxWidth().padding(8.dp).clip(Look.corner).background(Look.raised).padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Field(typed, "Search or type an address", Modifier.weight(1f).focusRequester(focus), ImeAction.Go, { go(typed.text) }) { typed = it }
            if (typed.text.isNotEmpty()) Press(Icons.close, "Clear") { typed = TextFieldValue("") } else Press(Icons.down, "Back to the page", press = close)
        }
        // From this phone only: what you type goes nowhere until you press Go.
        val query = typed.text.trim()
        val matches = remember(query) {
            if (query.isEmpty() || query == tab.url) emptyList()
            else (browser.store.bookmarks + browser.store.history).filter { it.url.contains(query, true) || it.title.contains(query, true) }.distinctBy { it.url }.take(12)
        }
        LazyColumn { items(matches) { page -> Line(page.title, icon = Icons.history, below = page.url.substringAfter("://")) { go(page.url) } } }
    }
}

@Composable
private fun TabsScreen(browser: Browser, close: () -> Unit) {
    var private by remember { mutableStateOf(browser.active?.private == true) }
    val shown = browser.tabs.filter { it.private == private }
    Full("Tabs", close, end = {
        if (shown.isNotEmpty()) TextButton({ browser.closeAll(private) }) { Text("Close all", color = Look.muted) }
        Press(Icons.plus, if (private) "New private tab" else "New tab") { browser.newTab(private); close() }
    }) {
        if (browser.canBePrivate) Row(Modifier.padding(horizontal = 12.dp), Arrangement.spacedBy(8.dp)) {
            for ((name, value) in listOf("Tabs" to false, "Private" to true)) Text(
                name,
                Modifier.clip(Look.corner).background(if (private == value) Look.raised else Color.Transparent).selectable(private == value, role = Role.Tab) { private = value }.heightIn(min = 48.dp).padding(horizontal = 18.dp).wrapContentHeight(),
                if (private == value) Look.text else Look.muted,
            )
        }
        if (shown.isEmpty()) Text(if (private) "No private tabs. Onyx has forgotten the ones you had." else "No open tabs.", Modifier.padding(20.dp), Look.muted)
        LazyVerticalGrid(GridCells.Adaptive(160.dp), contentPadding = PaddingValues(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items(shown, key = { it.id }) { tab ->
                Column(
                    Modifier.clip(Look.corner).background(Look.panel).border(if (tab === browser.active) 2.dp else 1.dp, if (tab === browser.active) Look.accent else Look.line, Look.corner)
                        .clickable(role = Role.Button) { browser.activate(tab); close() }.padding(start = 14.dp, bottom = 14.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(Core.site(tab.url) ?: "Onyx", Modifier.weight(1f), Look.gold, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Press(Icons.close, "Close ${tab.title.ifEmpty { "tab" }}", tint = Look.muted) { browser.close(tab) }
                    }
                    Text(tab.title.ifEmpty { if (tab.url.isEmpty()) "New tab" else tab.url.substringAfter("://") }, Modifier.padding(end = 14.dp).height(44.dp), Look.text, fontSize = 15.sp, lineHeight = 21.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@Composable
private fun PagesScreen(title: String, pages: List<Page>, empty: String, remove: (Page) -> Unit, open: (Page) -> Unit, close: () -> Unit) = Full(title, close) {
    if (pages.isEmpty()) Text(empty, Modifier.padding(20.dp), Look.muted)
    LazyColumn { items(pages, key = { it.url }) { page -> Line(page.title, below = page.url.substringAfter("://"), end = { Press(Icons.close, "Remove ${page.title}", tint = Look.muted) { remove(page) } }) { open(page) } } }
}

@Composable
private fun SettingsScreen(browser: Browser, close: () -> Unit) = Full("Settings", close) {
    val store = browser.store
    val prefs = store.prefs
    var clearing by remember { mutableStateOf(false) }
    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Line("Make Onyx your default browser", icon = Icons.open) { browser.becomeDefault() }
        Heading("Search with")
        ENGINES.forEach { (id, name) ->
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(prefs.search == id, role = Role.RadioButton) { store.change(prefs.copy(search = id)) }.padding(horizontal = 20.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                RadioButton(prefs.search == id, null)
                Text(name, color = Look.text, fontSize = 16.sp)
            }
        }
        Heading("Privacy")
        Toggle("Shields", "Block ads, trackers and cookie notices.", prefs.shields) { store.change(prefs.copy(shields = it)) }
        Toggle("Secure connections first", "Ask before opening a site without https.", prefs.httpsFirst) { store.change(prefs.copy(httpsFirst = it)) }
        Toggle("Clean links", "Remove the parts of an address that only track who clicked it.", prefs.clean) { store.change(prefs.copy(clean = it)) }
        Toggle("Tell sites not to sell my data", "Sends the Global Privacy Control signal. Some laws make sites follow it.", prefs.gpc) { on -> store.change(prefs.copy(gpc = on)); browser.tabs.forEach { it.applyGpc() } }
        Line("Clear browsing data", icon = Icons.trash, below = "History, cookies, logins and saved files", tint = Look.danger) { clearing = true }
        Heading("Tabs")
        Toggle("Reopen my tabs", "Onyx starts with the tabs you had open.", prefs.restore) { store.change(prefs.copy(restore = it)) }
        Heading("About")
        val visit = { url: String -> close(); browser.open(url, browser.newTab()) }
        Line("Privacy policy", icon = Icons.open) { visit("$HOME/blob/main/PRIVACY.md") }
        Line("Help and contact", icon = Icons.open) { visit("$HOME/issues") }
        Line("Source code and licences", icon = Icons.open) { visit("$HOME/blob/main/mobile/LICENCES.md") }
        Text(
            "Onyx ${BuildVersion.of(browser.activity)}. Block lists: EasyList, EasyPrivacy and EasyList Cookie List by The EasyList authors (easylist.to), used under CC BY-SA 3.0 and CC BY 3.0. Pages are shown by Android System WebView.",
            Modifier.padding(20.dp), Look.muted, fontSize = 13.sp, lineHeight = 19.sp,
        )
    }
    if (clearing) AlertDialog(
        onDismissRequest = { clearing = false }, shape = Look.corner, containerColor = Look.panel,
        title = { Text("Clear browsing data?") }, text = { Text("Your history goes, and you'll be signed out of websites. Bookmarks and settings stay.") },
        confirmButton = { TextButton({ clearing = false; browser.clearData() }) { Text("Clear", color = Look.danger) } },
        dismissButton = { TextButton({ clearing = false }) { Text("Cancel") } },
    )
}

private object BuildVersion { fun of(context: android.content.Context) = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
