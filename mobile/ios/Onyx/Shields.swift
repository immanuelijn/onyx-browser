import WebKit
import os

/// The block lists, as rules WebKit applies itself. WebKit doesn't tell apps what it blocked, so
/// Onyx learns nothing about it either, and shows no made-up count.
@MainActor
final class Shields {
    private var lists: [WKContentRuleList] = []
    private lazy var loading = Task { await load() }

    /// Puts the rules on a page's web view, or takes them off. The first page after an install
    /// waits here while WebKit prepares the rules, so nothing slips through.
    func apply(_ on: Bool, to web: WKWebView) async {
        if on { await loading.value }
        let controller = web.configuration.userContentController
        controller.removeAllContentRuleLists()
        if on { lists.forEach(controller.add) }
    }

    func prepare() { _ = loading }

    private func load() async {
        guard let store = WKContentRuleListStore.default() else { return }
        // Prepared rules are kept until the app's next version brings new ones.
        let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "0"
        let names = ["ads", "trackers", "cookies"]
        for name in names {
            let id = "\(name)-\(build)"
            if let ready = try? await store.contentRuleList(forIdentifier: id) {
                lists.append(ready)
                continue
            }
            do {
                guard let file = Bundle.main.url(forResource: name, withExtension: "json") else { throw CocoaError(.fileNoSuchFile) }
                let rules = try String(contentsOf: file, encoding: .utf8)
                if let made = try await store.compileContentRuleList(forIdentifier: id, encodedContentRuleList: rules) { lists.append(made) }
            } catch {
                Logger(subsystem: "io.github.immanuelijn.onyx", category: "shields").error("cannot load \(name): \(error)")
            }
        }
        for old in await store.availableIdentifiers() ?? [] where !names.contains(where: { old == "\($0)-\(build)" }) {
            try? await store.removeContentRuleList(forIdentifier: old)
        }
    }
}
