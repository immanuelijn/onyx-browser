# Putting Onyx in the app stores

Rules read on December 31, 2026: [App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), [default browser rules](https://developer.apple.com/documentation/xcode/preparing-your-app-to-be-the-default-browser), [Google Play policies](https://support.google.com/googleplay/android-developer/answer/14151465). They change, so read them again before you submit.

## How Onyx follows the rules

| Rule | What Onyx does |
|---|---|
| Apple 2.5.6: browsers use WebKit | The iPhone and iPad app is written in Swift on WebKit. The Chromium desktop app stays out of the App Store. |
| Apple 2.4.5: Mac App Store apps are sandboxed, with no updater or installer of their own | Macs with Apple silicon can run the iPad app from the App Store. Desktop Onyx breaks this rule and is offered only on GitHub. |
| Apple 2.5.1, 2.5.2: public APIs, no downloaded code | Nothing private is used. Block lists are part of the app and change only with app updates. |
| Apple 5.2.3: no getting around a video service's terms | The desktop YouTube ad script is not in the phone apps. |
| Apple 5.1.1: privacy policy in the listing *and* in the app; ask for little | Settings → Privacy Policy. Camera, microphone and location only when a website asks. |
| Apple default browser: http/https, search on launch, no broad photo, location or health access | `ios/Info.plist` asks for none of the forbidden permissions. |
| Apple 2.3.10: don't mention other phone systems | The iPhone app and its listing below don't. |
| Google: no `JavascriptInterface` in a WebView showing the open web | There is none. |
| Google: no updates outside Play, no downloaded code | The Android app has no updater. |
| Google: current target version, 16 KB pages | Targets Android 16 (API 36); libraries are 16 KB aligned. |
| GPL-only uBlock Origin lists can't go in the App Store | They aren't in the phone apps. See [LICENCES.md](LICENCES.md). |

## App Store (iPhone, iPad, Mac with Apple silicon)

1. Join the [Apple Developer Program](https://developer.apple.com/programs/) ($99 a year).
2. On a Mac with Xcode 26 or newer, open `ios/Onyx.xcodeproj`. Target **Onyx → Signing & Capabilities**: pick your team.
3. Run it on an iPhone and an iPad and try the main things yourself. App Review rejects apps that crash.
4. In [App Store Connect](https://appstoreconnect.apple.com/), create the app with bundle ID `io.github.immanuelijn.onyx` and fill in the texts and answers below.
5. Xcode: **Product → Archive → Distribute App → App Store Connect**. Try it in TestFlight, then submit it for review.
6. To let people make Onyx their default browser, [ask Apple for the entitlement](https://developer.apple.com/contact/request/default-browser-app/). After they approve it, set **Code Signing Entitlements** to `Onyx-default-browser.entitlements` and send an update. Before that, signing fails with it.

**Name.** Other apps called "Onyx" exist, so the listing name is *Onyx Privacy Browser*. App Store Connect tells you if that is taken. Someone who owns a trademark on "Onyx" for software could still object; look it up before you spend money on the name.

### Texts

- **Name:** Onyx Privacy Browser
- **Subtitle:** Fewer ads, fewer trackers
- **Keywords:** `private,browser,adblock,tracker,web,search,secure,incognito,cookies`
- **Category:** Utilities
- **Privacy policy:** https://github.com/immanuelijn/onyx-browser/blob/main/PRIVACY.md
- **Support:** https://github.com/immanuelijn/onyx-browser/issues
- **Copyright:** 2026 and your name

> Onyx is a web browser that keeps your browsing to yourself.
>
> • Blocks ads, trackers and cookie notices with well-known public block lists
> • Warns you when an address imitates a well-known site
> • Prefers secure connections and asks before opening a site without one
> • Removes tracking parts from links
> • Private tabs that leave nothing behind on your device
> • Tells websites not to sell your data (Global Privacy Control)
> • Turn protection off for one site with a tap when a page needs it
>
> No account. No analytics. The app collects no data. Searches go to DuckDuckGo unless you choose another search engine.
>
> No browser can block every ad and tracker, and websites and your internet provider can still see your visits.

### Answers

| Question | Answer | Why |
|---|---|---|
| App Privacy | **Data Not Collected** | The app sends nothing to its developer. Apple leaves out what people do on the open web. |
| Age rating: Unrestricted Web Access | **Yes** (gives 16+) | It is a browser. Everything else: none. |
| Export compliance | Already answered in the app (`ITSAppUsesNonExemptEncryption` = no) | Only the encryption built into iOS |
| Sign-in needed for review | No | There are no accounts |
| EU trader status | Yours to answer | Depends on whether you earn money with it |

**Review notes:**

> Onyx is a web browser built on WKWebView. No account is needed. Ad and tracker blocking uses WKContentRuleList with lists included in the app; no code or rules are downloaded. To see blocking: open any news site, then tap the shield in the address bar and turn Shields off to compare. To see the look-alike warning: type paypa1.com. Camera, microphone and location are requested only when a website asks for them. EasyList and EasyPrivacy are used under CC BY-SA 3.0, the EasyList Cookie List under CC BY 3.0.

**Screenshots:** the real app in use, 1320 × 2868 (6.9" iPhone) and 2064 × 2752 (13" iPad). Show pages you have the rights to.

## Google Play

1. Open a [Play Console account](https://play.google.com/console/) ($25 once). A new personal account has to test the app with **12 people for 14 days** before it may go public.
2. Create the app and turn on Play App Signing. Upload `app-release.aab`, signed with your key.
3. Use the texts above. Google wants a short description of at most 80 characters: *A private web browser that blocks ads and trackers. No account. No data taken.*
4. Privacy policy: the same address as above.

| Question | Answer |
|---|---|
| Data safety: collects or shares data | **No**. Data people send to websites themselves isn't the app's. |
| Ads in the app | No |
| Content rating | Browser, unrestricted internet |
| Target age | 18 and over, so the rules for children's apps don't apply |
| App access | Everything works without signing in |

## The APK outside Play

It works on Android 10 and newer. Google is starting to require that developers of *all* Android apps [verify who they are](https://developer.android.com/developer-verification), in more countries through 2027. Register `io.github.immanuelijn.onyx` with your signing key before it reaches your users.

**Keep the signing key safe.** Without it nobody can update an installed APK. It is not in this repository and must never be.

## Building

```bash
cd mobile/android && ./gradlew assembleRelease bundleRelease   # APK and Play Store bundle
```

This needs the Android SDK and NDK, Rust with `aarch64-linux-android`, `armv7-linux-androideabi` and `x86_64-linux-android`, and for signing a `key.properties` with `storeFile`, `storePassword`, `keyAlias` and `keyPassword`.

After the block lists change, make the iPhone rules again:

```bash
cd mobile/core && cargo run --release --bin ios-rules
```
