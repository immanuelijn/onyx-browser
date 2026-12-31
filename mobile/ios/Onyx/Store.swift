import Foundation
import Observation
import os

struct Page: Codable, Hashable, Identifiable {
    var url: URL
    var title: String
    var date = Date.now
    var id: URL { url }
}

struct Prefs: Codable, Equatable {
    var search = "ddg"
    var shields = true
    var httpsFirst = true
    var clean = true
    var gpc = true
    var restore = true
    /// Sites where the user turned Shields off.
    var off: Set<String> = []
}

struct Session: Codable {
    var tabs: [Page] = []
    var active = 0
}

/// What Onyx keeps: files in the app's own folder on this device, encrypted while it is locked
/// and left out of iCloud backups.
@MainActor @Observable
final class Store {
    var prefs: Prefs { didSet { if prefs != oldValue { write(prefs, "prefs") } } }
    private(set) var bookmarks: [Page]
    private(set) var history: [Page]

    init() {
        prefs = Self.read("prefs") ?? Prefs()
        bookmarks = Self.read("bookmarks") ?? []
        history = Self.read("history") ?? []
    }

    func isBookmarked(_ url: URL?) -> Bool { bookmarks.contains { $0.url == url } }

    func toggleBookmark(_ url: URL, _ title: String) {
        if isBookmarked(url) { bookmarks.removeAll { $0.url == url } } else { bookmarks.insert(Page(url: url, title: title), at: 0) }
        write(bookmarks, "bookmarks")
    }

    func visit(_ url: URL, _ title: String) {
        // The newest visit of a page is kept; 5,000 pages is months of browsing.
        history.removeAll { $0.url == url }
        history.insert(Page(url: url, title: title.isEmpty ? url.absoluteString : title), at: 0)
        history = Array(history.prefix(5000))
        write(history, "history")
    }

    func forget(_ page: Page) { history.removeAll { $0.url == page.url }; write(history, "history") }
    func clearHistory() { history = []; write(history, "history") }

    func save(_ session: Session) { write(session, "session") }
    func session() -> Session { Self.read("session") ?? Session() }

    private static let folder: URL = {
        var folder = URL.applicationSupportDirectory.appending(path: "Onyx", directoryHint: .isDirectory)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
        return folder
    }()
    private static let disk = DispatchQueue(label: "onyx.store")
    private static let log = Logger(subsystem: "io.github.immanuelijn.onyx", category: "store")

    private static func read<T: Decodable>(_ name: String) -> T? {
        guard let data = try? Data(contentsOf: folder.appending(path: name + ".json")) else { return nil }
        do { return try JSONDecoder().decode(T.self, from: data) } catch {
            log.error("cannot read \(name), starting empty: \(error)")
            return nil
        }
    }

    private func write<T: Encodable>(_ value: T, _ name: String) {
        guard let data = try? JSONEncoder().encode(value) else { return }
        let file = Self.folder.appending(path: name + ".json"), log = Self.log
        Self.disk.async {
            do { try data.write(to: file, options: [.atomic, .completeFileProtectionUnlessOpen]) } catch { log.error("cannot save \(name): \(error)") }
        }
    }
}
