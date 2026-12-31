import Observation
import UIKit
import WebKit

/// Something only the user can decide. `field` is the text to edit, when it asks for text.
struct Question: Identifiable {
    let id = UUID()
    var title: String
    var text: String
    var yes: String
    var no: String? = "Cancel"
    var field: String?
}

/// All tabs, and what they share.
@MainActor @Observable
final class Browser {
    let store = Store()
    let downloads = Downloads()
    @ObservationIgnored let shields = Shields()
    private(set) var tabs: [Tab] = []
    private var activeID: Tab.ID?
    private(set) var question: Question?
    @ObservationIgnored private var waiting: [(Question, CheckedContinuation<String?, Never>)] = []

    /// Fake-looking and http:// sites the user chose to open anyway, until Onyx closes.
    @ObservationIgnored var allowedFakes: Set<String> = []
    @ObservationIgnored var allowedHTTP: Set<String> = []

    /// Private tabs share one storage that never touches the disk; closing the last one drops it.
    @ObservationIgnored private var privateData: WKWebsiteDataStore?

    init() {
        shields.prepare()
        downloads.browser = self
        // Restored tabs load when they're opened; only the one you were on loads now.
        let session = store.prefs.restore ? store.session() : Session()
        tabs = session.tabs.map { Tab(self, isPrivate: false, page: $0) }
        if tabs.indices.contains(session.active) { activate(tabs[session.active]) } else { newTab() }
        #if DEBUG
        // Opens a page for the screenshots in .github/workflows/ios.yml. Not in the released app.
        let words = ProcessInfo.processInfo.arguments
        if let at = words.firstIndex(of: "-open"), words.indices.contains(at + 1) { open(typed: words[at + 1]) }
        #endif
    }

    var active: Tab { tabs.first { $0.id == activeID } ?? tabs[0] }

    func configuration(isPrivate: Bool) -> WKWebViewConfiguration {
        let made = WKWebViewConfiguration()
        if isPrivate {
            let data = privateData ?? .nonPersistent()
            privateData = data
            made.websiteDataStore = data
        }
        made.allowsInlineMediaPlayback = true
        // Says "a browser", as every browser on iOS does; without it many sites send a page for old phones.
        made.applicationNameForUserAgent = "Version/\(UIDevice.current.systemVersion) Mobile/15E148 Safari/604.1"
        if store.prefs.gpc {
            made.userContentController.addUserScript(WKUserScript(source: Self.gpc, injectionTime: .atDocumentStart, forMainFrameOnly: false))
        }
        return made
    }

    /// "Do not sell or share my data", in the form websites check for.
    private static let gpc = "try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true})}catch(e){}"

    // MARK: Tabs

    func add(_ tab: Tab) {
        let at = tabs.firstIndex { $0.id == activeID }.map { $0 + 1 } ?? tabs.count
        tabs.insert(tab, at: at)
        activate(tab)
    }

    @discardableResult
    func newTab(isPrivate: Bool = false) -> Tab {
        let tab = Tab(self, isPrivate: isPrivate)
        add(tab)
        return tab
    }

    func activate(_ tab: Tab) {
        activeID = tab.id
        if tab.url != nil, tab.notice == nil { tab.wake() }
        saveSession()
    }

    func close(_ tab: Tab) {
        guard let at = tabs.firstIndex(where: { $0.id == tab.id }) else { return }
        let wasActive = tab.id == activeID
        // There is always a tab: closing the last one leaves a new one.
        if tabs.count == 1 { tabs.append(Tab(self, isPrivate: false)) }
        tabs.remove(at: at)
        tab.close()
        if tab.isPrivate, !tabs.contains(where: \.isPrivate) { privateData = nil }
        if wasActive { activate(tabs[min(at, tabs.count - 1)]) } else { saveSession() }
    }

    func closeAll(isPrivate: Bool) { tabs.filter { $0.isPrivate == isPrivate }.forEach(close) }

    func saveSession() {
        let kept = tabs.filter { !$0.isPrivate && $0.url != nil }
        store.save(Session(tabs: kept.compactMap { tab in tab.url.map { Page(url: $0, title: tab.title) } }, active: kept.firstIndex { $0.id == activeID } ?? 0))
    }

    // MARK: Opening

    func open(typed: String) {
        guard let url = URL(string: Address.typed(typed, engine: store.prefs.search)) else { return }
        active.load(url)
    }

    func open(link: URL, isPrivate: Bool = false) {
        guard ["http", "https"].contains(link.scheme?.lowercased()) else { return }
        let tab = active.url == nil && active.isPrivate == isPrivate ? active : newTab(isPrivate: isPrivate)
        tab.load(link)
    }

    func shieldsOn(_ url: URL?) -> Bool { store.prefs.shields && !store.prefs.off.contains(Address.site(url?.host() ?? "")) }

    func setShields(_ on: Bool, for tab: Tab) {
        guard let site = tab.site else { return }
        if on { store.prefs.off.remove(site) } else { store.prefs.off.insert(site) }
        tab.web?.reload()
    }

    func askToOpenElsewhere(_ url: URL) {
        Task {
            let question = Question(title: "Open another app?", text: "This page wants to open a “\(url.scheme ?? "")” link in another app.", yes: "Open")
            if await ask(question) != nil { await UIApplication.shared.open(url) }
        }
    }

    // MARK: Questions, one at a time

    /// The answer: the text for a question with a field, "" for a plain yes, nil for no.
    func ask(_ question: Question) async -> String? {
        await withCheckedContinuation { waiting.append((question, $0)); if self.question == nil { self.question = question } }
    }

    func answer(_ text: String?) {
        guard !waiting.isEmpty else { return }
        waiting.removeFirst().1.resume(returning: text)
        question = nil
        // The next one after this one's alert is gone.
        if let next = waiting.first?.0 { Task { self.question = next } }
    }

    // MARK: Forgetting

    func clearData() async {
        store.clearHistory()
        await WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
        // Open pages still know where they've been: start them again.
        for tab in tabs where !tab.isPrivate { tab.close() }
        if active.url != nil { active.wake() }
    }
}

/// Files saved from websites, in Onyx's folder in the Files app.
@MainActor @Observable
final class Downloads: NSObject, WKDownloadDelegate {
    @ObservationIgnored weak var browser: Browser?
    private(set) var files: [URL] = []
    private(set) var running = 0
    static let folder = URL.documentsDirectory

    override init() { super.init(); refresh() }

    func refresh() {
        files = ((try? FileManager.default.contentsOfDirectory(at: Self.folder, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? [])
            .sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
    }

    func delete(_ file: URL) { try? FileManager.default.removeItem(at: file); refresh() }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String) async -> URL? {
        let name = (suggestedFilename as NSString).lastPathComponent
        let from = response.url?.host() ?? "this page"
        guard await browser?.ask(Question(title: "Download this file?", text: "\(name)\nfrom \(from)", yes: "Download")) != nil else { return nil }
        running += 1
        var file = Self.folder.appending(path: name), n = 2
        while FileManager.default.fileExists(atPath: file.path(percentEncoded: false)) || files.contains(file) { // WebKit won't write over a file
            let plain = (name as NSString).deletingPathExtension, kind = (name as NSString).pathExtension
            file = Self.folder.appending(path: kind.isEmpty ? "\(plain) \(n)" : "\(plain) \(n).\(kind)")
            n += 1
        }
        return file
    }

    func downloadDidFinish(_ download: WKDownload) { running = max(0, running - 1); refresh() }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        guard (error as NSError).code != NSURLErrorCancelled, running > 0 else { return }
        running -= 1
        refresh()
        Task { _ = await browser?.ask(Question(title: "The download stopped", text: error.localizedDescription, yes: "OK", no: nil)) }
    }
}
