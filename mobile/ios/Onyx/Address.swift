import Foundation

/// Typed text, link cleaning and fake-site detection.
/// The Swift twin of src/links.rs in desktop Onyx: change both together. OnyxTests holds the same cases.
enum Address {
    struct Engine: Identifiable { let id: String, name: String }
    static let engines: [Engine] = [
        Engine(id: "ddg", name: "DuckDuckGo"), Engine(id: "brave", name: "Brave Search"), Engine(id: "startpage", name: "Startpage"), Engine(id: "mojeek", name: "Mojeek"), Engine(id: "ecosia", name: "Ecosia"),
    ]

    static func search(_ text: String, engine: String) -> String {
        var plain = CharacterSet.alphanumerics.intersection(CharacterSet(charactersIn: Unicode.Scalar(0)..<Unicode.Scalar(128)))
        plain.insert(charactersIn: "-._~")
        let q = text.addingPercentEncoding(withAllowedCharacters: plain) ?? ""
        switch engine {
        case "brave": return "https://search.brave.com/search?q=\(q)"
        case "startpage": return "https://www.startpage.com/do/search?q=\(q)"
        case "mojeek": return "https://www.mojeek.com/search?q=\(q)"
        case "ecosia": return "https://www.ecosia.org/search?q=\(q)"
        default: return "https://duckduckgo.com/?q=\(q)&kae=d"
        }
    }

    /// Typed text as a web address, or a search when it isn't one.
    static func typed(_ input: String, engine: String) -> String {
        let text = input.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = text.lowercased()
        if lower.hasPrefix("http://") || lower.hasPrefix("https://") { return text }
        let host = String(text.prefix { !"/?#".contains($0) })
        let parts = host.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false)
        let name = parts.first.map(String.init) ?? ""
        let portOK = parts.count == 1 || UInt16(parts[1]) != nil
        let local = isLocal(name)
        if !text.contains(where: \.isWhitespace), portOK, local || isDomain(name) {
            return "\(local ? "http" : "https")://\(text)"
        }
        return search(text, engine: engine)
    }

    static func isLocal(_ host: String) -> Bool {
        if host == "localhost" || host.hasSuffix(".local") || host.hasPrefix("[") || host.contains(":") { return true }
        let parts = host.split(separator: ".", omittingEmptySubsequences: false)
        return parts.count == 4 && parts.allSatisfy { UInt8($0) != nil }
    }

    /// Labels of letters, digits and hyphens, ending in a top-level domain of letters:
    /// so "3.5", "e.g." and "a@b.com" are searches.
    private static func isDomain(_ host: String) -> Bool {
        let labels = host.split(separator: ".", omittingEmptySubsequences: false)
        guard labels.count >= 2, let last = labels.last, last.count >= 2, last.allSatisfy(\.isLetter) else { return false }
        return labels.allSatisfy { label in !label.isEmpty && label.allSatisfy { $0.isLetter || $0.isNumber || $0 == "-" } }
    }

    private static let trackers: Set<String> = [
        "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "mc_eid", "igshid", "yclid", "twclid", "ttclid",
        "_hsenc", "_hsmi", "mkt_tok", "oly_enc_id", "oly_anon_id", "vero_id", "rb_clickid", "s_cid", "_openstat", "__s", "wickedid", "srsltid",
    ]

    /// The address without tracking parameters, or nil when it has none.
    static func clean(_ url: URL) -> URL? {
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: false), let query = parts.percentEncodedQuery else { return nil }
        let all = query.split(separator: "&", omittingEmptySubsequences: false)
        let kept = all.filter { item in
            let name = item.prefix { $0 != "=" }.lowercased()
            return !name.hasPrefix("utm_") && !trackers.contains(name)
        }
        guard kept.count < all.count else { return nil }
        parts.percentEncodedQuery = kept.isEmpty ? nil : kept.joined(separator: "&")
        return parts.url
    }

    // shortcut: tiny public-suffix list, as on the desktop; use the full one if users see wrong warnings.
    private static let twoPart: Set<String> = ["co.uk", "org.uk", "com.au", "co.jp", "com.br", "co.nz", "co.in", "com.mx", "com.tr"]

    /// "news.example.co.uk" -> "example.co.uk"
    static func site(_ host: String) -> String {
        let parts = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ".")).split(separator: ".")
        let two = parts.suffix(2).joined(separator: ".")
        return parts.suffix(twoPart.contains(two) ? 3 : 2).joined(separator: ".")
    }

    /// Sites people often get phished on.
    private static let wellKnown = [
        "chatgpt.com", "openai.com", "claude.ai", "anthropic.com", "google.com", "youtube.com", "gmail.com", "microsoft.com",
        "outlook.com", "office.com", "live.com", "apple.com", "icloud.com", "amazon.com", "paypal.com", "discord.com",
        "steampowered.com", "steamcommunity.com", "epicgames.com", "roblox.com", "minecraft.net", "github.com", "netflix.com",
        "spotify.com", "facebook.com", "instagram.com", "whatsapp.com", "twitter.com", "x.com", "reddit.com", "twitch.tv",
        "tiktok.com", "linkedin.com", "ebay.com", "coinbase.com", "binance.com", "proton.me", "duckduckgo.com", "wikipedia.org",
        "dropbox.com", "telegram.org", "snapchat.com", "yahoo.com",
    ]

    /// The well-known site this host imitates, or nil.
    static func imitates(_ host: String) -> String? {
        let host = host.lowercased()
        guard host.contains("."), !isLocal(host) else { return nil }
        let domain = site(host)
        guard !wellKnown.contains(domain) else { return nil }
        let label = Array((domain.split(separator: ".").first ?? "").utf8)
        let before = "." + host.dropLast(domain.count)
        return wellKnown.first { real in
            if before.contains(".\(real).") { return true } // "chatgpt.com.login-help.xyz"
            let name = Array((real.split(separator: ".").first ?? "").utf8)
            // Short names give too many false alarms with one-letter differences.
            return name.count >= 5 && abs(name.count - label.count) <= 1 && label != name && distance(label, name) == 1
        }
    }

    /// Edit distance where swapping two neighbouring letters also counts as one edit.
    private static func distance(_ a: [UInt8], _ b: [UInt8]) -> Int {
        guard !a.isEmpty, !b.isEmpty else { return max(a.count, b.count) }
        var d = Array(repeating: Array(repeating: 0, count: b.count + 1), count: a.count + 1)
        for i in 0...a.count { d[i][0] = i }
        for j in 0...b.count { d[0][j] = j }
        for i in 1...a.count {
            for j in 1...b.count {
                d[i][j] = min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] == b[j - 1] ? 0 : 1))
                if i > 1, j > 1, a[i - 1] == b[j - 2], a[i - 2] == b[j - 1] { d[i][j] = min(d[i][j], d[i - 2][j - 2] + 1) }
            }
        }
        return d[a.count][b.count]
    }
}
