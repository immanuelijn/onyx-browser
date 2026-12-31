import SwiftUI

@main
struct OnyxApp: App {
    @State private var browser = Browser()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            BrowserScreen(browser: browser)
                .preferredColorScheme(.dark)
                .tint(Look.accent)
                // Links from other apps, each in its own tab.
                .onOpenURL { browser.open(link: $0) }
                // Private pages don't show in the app switcher.
                .overlay { if phase != .active, browser.active.isPrivate { Color.black.ignoresSafeArea() } }
        }
        .onChange(of: phase) { _, now in if now == .background { browser.saveSession() } }
    }
}
