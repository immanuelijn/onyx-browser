import SwiftUI
import WebKit

/// The look of desktop Onyx (ui/onyx.css): black, flat panels, thin lines, small corners.
enum Look {
    static let accent = Color(red: 0.04, green: 0.52, blue: 1)
    static let gold = Color(red: 0.88, green: 0.68, blue: 0.27)
    static let panel = Color(white: 0.075)
    static let raised = Color(white: 0.115)
    static let corner = RoundedRectangle(cornerRadius: 8)
}

/// Puts the active tab's web view on screen.
struct WebArea: UIViewRepresentable {
    let web: WKWebView?

    func makeUIView(context: Context) -> UIView { UIView() }
    func updateUIView(_ area: UIView, context: Context) {
        guard area.subviews.first !== web else { return }
        area.subviews.forEach { $0.removeFromSuperview() }
        guard let web else { return }
        web.frame = area.bounds
        web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        area.addSubview(web)
    }
}

struct BrowserScreen: View {
    let browser: Browser
    @State private var typed = ""
    @State private var editing = false
    @State private var sheet: Sheet?
    @State private var field = ""
    @FocusState private var typing: Bool

    enum Sheet: String, Identifiable { case tabs, bookmarks, history, downloads, settings, shields; var id: Self { self } }

    var body: some View {
        let tab = browser.active
        VStack(spacing: 0) {
            addressBar(tab)
            ProgressView(value: tab.progress).progressViewStyle(.linear).opacity(tab.loading ? 1 : 0).frame(height: 2)
            ZStack {
                Color.black
                if tab.url == nil { NewTab(browser: browser, tab: tab) { startTyping(tab) } } else { WebArea(web: tab.web) }
                if let notice = tab.notice { NoticeScreen(browser: browser, tab: tab, notice: notice) }
                if editing { suggestions(tab) }
            }
            if !editing { bottomBar(tab) }
        }
        .background(Color.black)
        .sheet(item: $sheet) { sheet in
            Group {
                switch sheet {
                case .tabs: TabsSheet(browser: browser)
                case .bookmarks: PagesSheet(title: "Bookmarks", empty: "Pages you bookmark show up here.", pages: browser.store.bookmarks, open: open) { browser.store.toggleBookmark($0.url, $0.title) }
                case .history: PagesSheet(title: "History", empty: "Pages you visit show up here. Private tabs never do.", pages: browser.store.history, open: open, remove: { browser.store.forget($0) })
                case .downloads: DownloadsSheet(downloads: browser.downloads)
                case .settings: SettingsSheet(browser: browser, open: open)
                case .shields: ShieldsSheet(browser: browser, tab: tab).presentationDetents([.medium])
                }
            }
            .preferredColorScheme(.dark).tint(Look.accent)
        }
        .alert(browser.question?.title ?? "", isPresented: .init(get: { browser.question != nil && sheet == nil }, set: { _ in }), presenting: browser.question) { question in
            if question.field != nil { TextField("", text: $field) }
            Button(question.yes) { browser.answer(question.field == nil ? "" : field) }
            if let no = question.no { Button(no, role: .cancel) { browser.answer(nil) } }
        } message: { Text($0.text) }
        .onChange(of: browser.question?.id) { field = browser.question?.field ?? "" }
        .onChange(of: tab.id) { stopTyping() }
    }

    private func open(_ url: URL) { sheet = nil; browser.open(link: url) }

    private func startTyping(_ tab: Tab) {
        typed = tab.url?.absoluteString ?? ""
        editing = true
        typing = true
    }

    private func stopTyping() { typing = false; editing = false }

    private func go() {
        guard !typed.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        stopTyping()
        browser.open(typed: typed)
    }

    // MARK: Bars

    private func addressBar(_ tab: Tab) -> some View {
        HStack(spacing: 0) {
            if editing {
                TextField("Search or type an address", text: $typed)
                    .focused($typing).keyboardType(.webSearch).textContentType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                    .submitLabel(.go).onSubmit(go).padding(.leading, 14)
                    .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidBeginEditingNotification)) { note in
                        (note.object as? UITextField)?.selectAll(nil)
                    }
                    .onAppear { typing = true }
                Button("Cancel", action: stopTyping).padding(.horizontal, 14).frame(minHeight: 46)
            } else {
                if tab.site != nil {
                    let on = browser.shieldsOn(tab.url)
                    icon(on ? "checkmark.shield" : "shield.slash", on ? "Shields on" : "Shields off") { sheet = .shields }.foregroundStyle(on ? Look.gold : .secondary)
                }
                Button { startTyping(tab) } label: {
                    HStack(spacing: 6) {
                        if tab.url?.scheme == "http" { Text("Not secure").font(.caption).foregroundStyle(.red) }
                        Text(tab.url?.host()?.replacing(#/^www\./#, with: "") ?? (tab.isPrivate ? "Private: search or type an address" : "Search or type an address"))
                            .foregroundStyle(tab.url == nil ? .secondary : .primary).lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .padding(.leading, tab.site == nil ? 14 : 0).frame(minHeight: 46).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityHint("Edits the address").keyboardShortcut("l")
                if tab.url != nil {
                    if tab.loading { icon("xmark", "Stop") { tab.web?.stopLoading() } } else { icon("arrow.clockwise", "Reload") { reload(tab) }.keyboardShortcut("r") }
                }
            }
        }
        .background(Look.raised, in: Look.corner).padding(8)
    }

    private func reload(_ tab: Tab) {
        if tab.notice != nil { tab.openAnyway() } else if tab.web?.url == nil, let url = tab.url { tab.load(url) } else { tab.web?.reload() }
    }

    private func bottomBar(_ tab: Tab) -> some View {
        HStack {
            icon("chevron.left", "Back") { if tab.notice != nil { tab.leaveNotice() } else { tab.web?.goBack() } }.disabled(!tab.canGoBack && tab.notice == nil).keyboardShortcut("[")
            Spacer()
            icon("chevron.right", "Forward") { tab.web?.goForward() }.disabled(!tab.canGoForward).keyboardShortcut("]")
            Spacer()
            icon("plus", "New tab") { browser.newTab(isPrivate: tab.isPrivate) }.keyboardShortcut("t")
            Spacer()
            Button { sheet = .tabs } label: {
                Text(browser.tabs.count > 99 ? "99" : "\(browser.tabs.count)").font(.footnote.bold()).frame(minWidth: 24, minHeight: 22).padding(.horizontal, 3)
                    .overlay(Look.corner.stroke(lineWidth: 1.5)).frame(width: 46, height: 46).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityLabel("\(browser.tabs.count) open tabs")
            Spacer()
            menu(tab)
        }
        .padding(.horizontal, 10).background(Look.panel)
    }

    private func menu(_ tab: Tab) -> some View {
        Menu {
            Button("New Tab", systemImage: "plus") { browser.newTab() }
            Button("New Private Tab", systemImage: "eyeglasses") { browser.newTab(isPrivate: true) }
            Button("Close Tab", systemImage: "xmark") { browser.close(tab) }.keyboardShortcut("w")
            if let url = tab.url {
                Section {
                    Button(browser.store.isBookmarked(url) ? "Remove Bookmark" : "Bookmark This Page", systemImage: browser.store.isBookmarked(url) ? "star.fill" : "star") { browser.store.toggleBookmark(url, tab.title.isEmpty ? url.absoluteString : tab.title) }
                    Button("Find in Page", systemImage: "magnifyingglass") { tab.web?.findInteraction?.presentFindNavigator(showingReplace: false) }.keyboardShortcut("f")
                    ShareLink(item: url)
                    Button(tab.desktop ? "Mobile Version of This Site" : "Desktop Version of This Site", systemImage: "desktopcomputer") { tab.desktop.toggle() }
                }
            }
            Section {
                Button("Bookmarks", systemImage: "book") { sheet = .bookmarks }
                Button("History", systemImage: "clock") { sheet = .history }
                Button("Downloads", systemImage: "arrow.down.circle") { sheet = .downloads }
                Button("Settings", systemImage: "gearshape") { sheet = .settings }
            }
        } label: { Image(systemName: "line.3.horizontal").font(.title3).frame(width: 46, height: 46).contentShape(.rect) }
            .buttonStyle(.plain).accessibilityLabel("Menu")
    }

    private func icon(_ name: String, _ label: String, press: @escaping () -> Void) -> some View {
        Button(action: press) { Image(systemName: name).font(.title3).frame(width: 46, height: 46).contentShape(.rect) }.buttonStyle(.plain).accessibilityLabel(label)
    }

    /// From this device only: what you type goes nowhere until you press Go.
    private func suggestions(_ tab: Tab) -> some View {
        let query = typed.trimmingCharacters(in: .whitespaces)
        var seen = Set<URL>()
        let known = query.isEmpty || query == tab.url?.absoluteString ? [] : browser.store.bookmarks + browser.store.history
        let found = known.filter { $0.url.absoluteString.localizedCaseInsensitiveContains(query) || $0.title.localizedCaseInsensitiveContains(query) }
            .filter { seen.insert($0.url).inserted }
        return List(found.prefix(12)) { page in
            Button { stopTyping(); tab.load(page.url) } label: { PageLine(page: page) }.listRowBackground(Color.black)
        }
        .listStyle(.plain).background(Color.black)
    }
}

struct PageLine: View {
    let page: Page
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(page.title).foregroundStyle(Color.primary).lineLimit(1)
            Text(page.url.absoluteString.replacing(#/^https?:\/\//#, with: "")).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
        }
    }
}

struct NewTab: View {
    let browser: Browser
    let tab: Tab
    let edit: () -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                Image("Logo").resizable().scaledToFit().frame(width: 110).padding(.top, 48).accessibilityHidden(true)
                if tab.isPrivate {
                    Text("Private tab").font(.title2.bold())
                    Text("Onyx forgets the pages, cookies and logins of private tabs when you close the last one. Websites, your internet provider and your employer or school can still see your visits.").font(.subheadline).foregroundStyle(.secondary)
                }
                Button(action: edit) {
                    Label("Search with \(Address.engines.first { $0.id == browser.store.prefs.search }?.name ?? "DuckDuckGo")", systemImage: "magnifyingglass")
                        .foregroundStyle(.secondary).frame(maxWidth: .infinity, minHeight: 54, alignment: .leading).padding(.horizontal, 16)
                        .background(Look.panel, in: Look.corner).overlay(Look.corner.stroke(.white.opacity(0.08)))
                }
                .buttonStyle(.plain).padding(.top, 14)
                if !tab.isPrivate {
                    ForEach(browser.store.bookmarks.prefix(8)) { page in
                        Button { tab.load(page.url) } label: { PageLine(page: page).frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect) }.buttonStyle(.plain)
                    }
                }
            }
            .frame(maxWidth: 520).padding(20).frame(maxWidth: .infinity)
        }
    }
}

struct NoticeScreen: View {
    let browser: Browser
    let tab: Tab
    let notice: Notice

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                switch notice {
                case .fake(let url, let real):
                    words("Did you mean \(real)?", "You’re about to open \(url.host() ?? ""). It looks like \(real), but it’s a different website. Fake sites like this are used to steal passwords and payment details.")
                    solid("Go to \(real)") { if let url = URL(string: "https://\(real)") { tab.load(url) } }
                    Button("Go back", action: { tab.leaveNotice() }).frame(minHeight: 44)
                    Button("Open it anyway", action: { tab.openAnyway() }).foregroundStyle(.secondary).frame(minHeight: 44)
                case .noHTTPS(let url):
                    words("This site isn’t secure", "\(url.host() ?? "") doesn’t offer a secure connection. Others on your network could read or change what you see and type there.")
                    solid("Go back") { tab.leaveNotice() }
                    Button("Open it anyway", action: { tab.openAnyway() }).foregroundStyle(.secondary).frame(minHeight: 44)
                case .failed(_, let why):
                    words("This page didn’t open", why)
                    solid("Try again") { tab.openAnyway() }
                }
            }
            .frame(maxWidth: 520, alignment: .leading).padding(28).frame(maxWidth: .infinity).padding(.top, 60)
        }
        .background(Color.black)
    }

    @ViewBuilder private func words(_ title: String, _ text: String) -> some View {
        Text(title).font(.title.bold())
        Text(text).foregroundStyle(.secondary)
    }

    private func solid(_ title: String, press: @escaping () -> Void) -> some View {
        Button(action: press) { Text(title).fontWeight(.medium).foregroundStyle(.white).padding(.horizontal, 22).frame(minHeight: 48).background(Look.accent, in: Look.corner) }.buttonStyle(.plain)
    }
}

// MARK: - Sheets

struct ShieldsSheet: View {
    let browser: Browser
    let tab: Tab

    var body: some View {
        let on = browser.shieldsOn(tab.url)
        Form {
            Section {
                if browser.store.prefs.shields {
                    Toggle("Shields for this site", isOn: .init(get: { on }, set: { browser.setShields($0, for: tab) }))
                } else { Text("Shields are off for all sites in Settings.") }
            } header: { Text(tab.site ?? "") } footer: {
                Text(on ? "Ads, trackers and cookie notices are blocked. Turn Shields off if the site doesn’t work right." : "Ads and trackers are allowed on this site.")
            }
        }
    }
}

struct TabsSheet: View {
    let browser: Browser
    @State private var isPrivate = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let shown = browser.tabs.filter { $0.isPrivate == isPrivate }
        NavigationStack {
            ScrollView {
                Picker("Kind of tab", selection: $isPrivate) { Text("Tabs").tag(false); Text("Private").tag(true) }.pickerStyle(.segmented).padding(.horizontal)
                if shown.isEmpty { Text(isPrivate ? "No private tabs. Onyx has forgotten the ones you had." : "No open tabs.").foregroundStyle(.secondary).padding(40) }
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), spacing: 10)], spacing: 10) { ForEach(shown) { card($0) } }.padding()
            }
            .navigationTitle("Tabs").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } }
                ToolbarItemGroup(placement: .primaryAction) {
                    if !shown.isEmpty { Button("Close All") { browser.closeAll(isPrivate: isPrivate) } }
                    Button(isPrivate ? "New Private Tab" : "New Tab", systemImage: "plus") { browser.newTab(isPrivate: isPrivate); dismiss() }
                }
            }
        }
        .onAppear { isPrivate = browser.active.isPrivate }
    }

    private func card(_ tab: Tab) -> some View {
        let name = tab.title.isEmpty ? tab.url?.absoluteString ?? "New tab" : tab.title
        return Button { browser.activate(tab); dismiss() } label: {
            VStack(alignment: .leading, spacing: 6) {
                Text(tab.site ?? "Onyx").font(.footnote).foregroundStyle(Look.gold).lineLimit(1).padding(.trailing, 30)
                Text(name).font(.subheadline).lineLimit(2, reservesSpace: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(14).background(Look.panel, in: Look.corner)
            .overlay(Look.corner.stroke(tab.id == browser.active.id ? Look.accent : .white.opacity(0.08), lineWidth: tab.id == browser.active.id ? 2 : 1))
        }
        .buttonStyle(.plain)
        .overlay(alignment: .topTrailing) {
            Button { browser.close(tab) } label: { Image(systemName: "xmark").font(.footnote).foregroundStyle(.secondary).frame(width: 44, height: 44).contentShape(.rect) }.buttonStyle(.plain).accessibilityLabel("Close \(name)")
        }
    }
}

struct PagesSheet: View {
    let title: String
    let empty: String
    let pages: [Page]
    let open: (URL) -> Void
    let remove: (Page) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                ForEach(pages) { page in Button { open(page.url) } label: { PageLine(page: page) } }.onDelete { $0.map { pages[$0] }.forEach(remove) }
            }
            .overlay { if pages.isEmpty { Text(empty).foregroundStyle(.secondary).padding(40) } }
            .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } }; ToolbarItem { EditButton() } }
        }
    }
}

struct DownloadsSheet: View {
    let downloads: Downloads
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                if downloads.running > 0 { Label("\(downloads.running) downloading", systemImage: "arrow.down.circle").foregroundStyle(.secondary) }
                ForEach(downloads.files, id: \.self) { file in ShareLink(item: file) { Label(file.lastPathComponent, systemImage: "doc") } }.onDelete { $0.map { downloads.files[$0] }.forEach { downloads.delete($0) } }
            }
            .overlay { if downloads.files.isEmpty, downloads.running == 0 { Text("Files you download show up here, and in the Files app under Onyx.").foregroundStyle(.secondary).padding(40) } }
            .navigationTitle("Downloads").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } }; ToolbarItem { EditButton() } }
        }
        .onAppear { downloads.refresh() }
    }
}

struct SettingsSheet: View {
    let browser: Browser
    let open: (URL) -> Void
    @State private var clearing = false
    @Environment(\.dismiss) private var dismiss

    private static let home = "https://github.com/immanuelijn/onyx-browser"

    var body: some View {
        @Bindable var store = browser.store
        NavigationStack {
            Form {
                Picker("Search with", selection: $store.prefs.search) { ForEach(Address.engines) { Text($0.name).tag($0.id) } }
                Section("Privacy") {
                    toggle("Shields", "Block ads, trackers and cookie notices.", $store.prefs.shields)
                    toggle("Secure connections first", "Ask before opening a site without https.", $store.prefs.httpsFirst)
                    toggle("Clean links", "Remove the parts of an address that only track who clicked it.", $store.prefs.clean)
                    toggle("Tell sites not to sell my data", "Sends the Global Privacy Control signal in new tabs. Some laws make sites follow it.", $store.prefs.gpc)
                    Button("Clear Browsing Data", role: .destructive) { clearing = true }
                }
                Section("Tabs") { toggle("Reopen my tabs", "Onyx starts with the tabs you had open.", $store.prefs.restore) }
                Section {
                    link("Privacy Policy", "/blob/main/PRIVACY.md")
                    link("Help and Contact", "/issues")
                    link("Source Code and Licences", "/blob/main/mobile/LICENCES.md")
                } header: { Text("About") } footer: {
                    Text("Onyx \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""). Block lists: EasyList, EasyPrivacy and EasyList Cookie List by The EasyList authors (easylist.to), adapted, used under CC BY-SA 3.0 and CC BY 3.0.")
                }
            }
            .navigationTitle("Settings").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } } }
            .confirmationDialog("Clear browsing data?", isPresented: $clearing, titleVisibility: .visible) {
                Button("Clear", role: .destructive) { Task { await browser.clearData() } }
            } message: { Text("Your history goes, and you’ll be signed out of websites. Bookmarks, downloads and settings stay.") }
        }
    }

    private func toggle(_ title: String, _ below: String, _ on: Binding<Bool>) -> some View {
        Toggle(isOn: on) { VStack(alignment: .leading, spacing: 2) { Text(title); Text(below).font(.footnote).foregroundStyle(.secondary) } }
    }

    @ViewBuilder private func link(_ title: String, _ path: String) -> some View {
        if let url = URL(string: Self.home + path) { Button(title) { open(url) } }
    }
}
