import Observation
import UIKit
import WebKit

/// Shown in place of the page.
enum Notice: Equatable {
    case fake(URL, real: String)
    case noHTTPS(URL)
    case failed(URL, why: String)
}

/// One tab. `web` is nil for the new tab page, and for a restored tab nobody opened yet.
@MainActor @Observable
final class Tab: NSObject, Identifiable {
    let isPrivate: Bool
    var url: URL?
    var title: String
    var progress = 1.0
    var loading = false
    var canGoBack = false
    var canGoForward = false
    var notice: Notice?
    var desktop = false { didSet { web?.reload() } }
    private(set) var web: WKWebView?

    @ObservationIgnored private unowned let browser: Browser
    @ObservationIgnored private var watching: [NSKeyValueObservation] = []
    /// The https address Onyx is trying instead of an http one.
    @ObservationIgnored private var upgraded: URL?
    /// When that address opened, or nil while it hasn't.
    @ObservationIgnored private var opened: Date?

    init(_ browser: Browser, isPrivate: Bool, page: Page? = nil) {
        self.browser = browser
        self.isPrivate = isPrivate
        url = page?.url
        title = page?.title ?? ""
    }

    var site: String? { url?.host().map(Address.site) }

    func load(_ url: URL) {
        notice = nil
        self.url = url
        wake(loadPage: false).load(URLRequest(url: url))
    }

    /// Makes the web view when it's first needed.
    @discardableResult
    func wake(loadPage: Bool = true) -> WKWebView {
        if let web { return web }
        let made = WKWebView(frame: .zero, configuration: browser.configuration(isPrivate: isPrivate))
        adopt(made)
        if loadPage, let url { made.load(URLRequest(url: url)) }
        return made
    }

    func adopt(_ view: WKWebView) {
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = true
        view.isFindInteractionEnabled = true
        view.underPageBackgroundColor = .black
        view.isOpaque = false // no white flash before the first page
        view.backgroundColor = .black
        web = view
        func watch<V>(_ path: KeyPath<WKWebView, V>, _ change: @escaping @MainActor (Tab, WKWebView) -> Void) {
            watching.append(view.observe(path) { [weak self] view, _ in MainActor.assumeIsolated { if let self { change(self, view) } } })
        }
        watch(\.url) { tab, view in
            guard tab.notice == nil, let url = view.url else { return }
            tab.url = url
            tab.record()
        }
        watch(\.title) { tab, view in tab.title = view.title ?? ""; tab.record() }
        watch(\.estimatedProgress) { tab, view in tab.progress = view.estimatedProgress }
        watch(\.isLoading) { tab, view in tab.loading = view.isLoading }
        watch(\.canGoBack) { tab, view in tab.canGoBack = view.canGoBack }
        watch(\.canGoForward) { tab, view in tab.canGoForward = view.canGoForward }
    }

    private func record() {
        guard let url, url.scheme?.hasPrefix("http") == true, web?.isLoading == false || !title.isEmpty else { return }
        if !isPrivate { browser.store.visit(url, title) }
        browser.saveSession()
    }

    func close() {
        watching = []
        web?.stopLoading()
        web?.removeFromSuperview()
        web = nil
    }

    /// Leaves a warning: back to the page before it, or to the new tab page.
    func leaveNotice() {
        notice = nil
        url = web?.url
    }

    func openAnyway() {
        guard let notice else { return }
        switch notice {
        case .fake(let url, _): browser.allowedFakes.insert(Address.site(url.host() ?? "")); load(url)
        case .noHTTPS(let url): browser.allowedHTTP.insert(Address.site(url.host() ?? "")); load(url)
        case .failed(let url, _): load(url)
        }
    }

    private func failed(_ error: Error) {
        let error = error as NSError
        // Stopped by the user or by Onyx, or turned into a download: not a failure.
        if error.code == NSURLErrorCancelled || (error.domain == "WebKitErrorDomain" && error.code == 102) { return }
        guard let url = error.userInfo[NSURLErrorFailingURLErrorKey] as? URL ?? url else { return }
        if let tried = upgraded, opened == nil, tried.host() == url.host() {
            upgraded = nil
            notice = .noHTTPS(Self.with("http", tried))
        } else {
            self.url = url
            notice = .failed(url, why: error.localizedDescription)
        }
    }

    private static func with(_ scheme: String, _ url: URL) -> URL {
        var parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
        parts?.scheme = scheme
        return parts?.url ?? url
    }
}

// MARK: - Where pages may go

extension Tab: WKNavigationDelegate {
    func webView(_ web: WKWebView, decidePolicyFor action: WKNavigationAction, preferences: WKWebpagePreferences) async -> (WKNavigationActionPolicy, WKWebpagePreferences) {
        preferences.preferredContentMode = desktop ? .desktop : .recommended
        guard let url = action.request.url, let scheme = url.scheme?.lowercased() else { return (.cancel, preferences) }
        guard ["http", "https", "about", "data", "blob"].contains(scheme) else {
            // Phone numbers, mail and app links: another app opens them, after a yes.
            if action.navigationType == .linkActivated { browser.askToOpenElsewhere(url) }
            return (.cancel, preferences)
        }
        if action.shouldPerformDownload { return (.download, preferences) }
        guard action.targetFrame?.isMainFrame == true, scheme.hasPrefix("http"), let host = url.host() else { return (.allow, preferences) }

        let site = Address.site(host), prefs = browser.store.prefs
        if let real = Address.imitates(host), !browser.allowedFakes.contains(site) {
            self.url = url
            notice = .fake(url, real: real)
            return (.cancel, preferences)
        }
        let on = browser.shieldsOn(url)
        // Only plain visits can be sent on to a changed address; a form's contents would be lost.
        if action.request.httpMethod == "GET" {
            var better = on && prefs.clean ? Address.clean(url) ?? url : url
            if better.scheme == "http", prefs.httpsFirst, !Address.isLocal(host), !browser.allowedHTTP.contains(site) {
                let secure = Self.with("https", better)
                if upgraded == secure, opened.map({ $0.timeIntervalSinceNow > -5 }) ?? true { // the site sent us straight back to http
                    upgraded = nil
                    notice = .noHTTPS(better)
                    return (.cancel, preferences)
                }
                upgraded = secure
                opened = nil
                better = secure
            }
            if better != url {
                load(better)
                return (.cancel, preferences)
            }
        }
        await browser.shields.apply(on, to: web)
        return (.allow, preferences)
    }

    func webView(_ web: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        let disposition = (response.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition") ?? ""
        return !response.canShowMIMEType || disposition.lowercased().hasPrefix("attachment") ? .download : .allow
    }

    func webView(_ web: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) { download.delegate = browser.downloads }
    func webView(_ web: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) { download.delegate = browser.downloads }

    func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) {
        notice = nil
        if opened == nil { opened = .now }
        web.isOpaque = true // pages that set no background expect white
        web.backgroundColor = .white
    }
    func webView(_ web: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { failed(error) }
    func webView(_ web: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { failed(error) }
    func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
        if let url { notice = .failed(url, why: "This page stopped working.") }
    }
}

// MARK: - What pages may ask for

extension Tab: WKUIDelegate {
    /// Links that want a new window get a tab.
    func webView(_ web: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        let tab = Tab(browser, isPrivate: isPrivate)
        let made = WKWebView(frame: .zero, configuration: configuration)
        tab.url = action.request.url
        tab.adopt(made)
        browser.add(tab)
        return made
    }

    func webViewDidClose(_ web: WKWebView) { browser.close(self) }

    func webView(_ web: WKWebView, contextMenuConfigurationForElement element: WKContextMenuElementInfo, completionHandler: @escaping (UIContextMenuConfiguration?) -> Void) {
        guard let link = element.linkURL, link.scheme?.hasPrefix("http") == true else { return completionHandler(nil) }
        completionHandler(UIContextMenuConfiguration(actionProvider: { [weak self] suggested in
            guard let self else { return nil }
            let newTab = UIAction(title: "Open in New Tab", image: UIImage(systemName: "plus.square.on.square")) { _ in self.browser.open(link: link, isPrivate: self.isPrivate) }
            let hidden = UIAction(title: "Open in Private Tab", image: UIImage(systemName: "eyeglasses")) { _ in self.browser.open(link: link, isPrivate: true) }
            return UIMenu(children: (self.isPrivate ? [newTab] : [newTab, hidden]) + suggested)
        }))
    }

    func webView(_ web: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async {
        _ = await browser.ask(Question(title: frame.securityOrigin.host, text: message, yes: "OK", no: nil))
    }

    func webView(_ web: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async -> Bool {
        await browser.ask(Question(title: frame.securityOrigin.host, text: message, yes: "OK")) != nil
    }

    func webView(_ web: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?, initiatedByFrame frame: WKFrameInfo) async -> String? {
        await browser.ask(Question(title: frame.securityOrigin.host, text: prompt, yes: "OK", field: defaultText ?? ""))
    }
}
