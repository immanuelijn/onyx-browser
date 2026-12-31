# Licences in the Onyx phone apps

Onyx itself is under the licence in [LICENSE](../LICENSE). The phone apps also contain:

| Part | By | Licence | Where |
|---|---|---|---|
| EasyList, EasyPrivacy | [The EasyList authors](https://easylist.to/) | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) | Android, iPhone and iPad |
| EasyList Cookie List | [The EasyList authors](https://easylist.to/) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | Android, iPhone and iPad |
| [adblock-rust](https://github.com/brave/adblock-rust) | Brave Software | [MPL 2.0](https://www.mozilla.org/MPL/2.0/) | Android |
| [AndroidX, Jetpack Compose](https://developer.android.com/jetpack), [Kotlin](https://kotlinlang.org/) | Google, JetBrains | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) | Android |
| Other Rust crates | their authors, see [Cargo.lock](core/Cargo.lock) | MIT, Apache 2.0, BSD or MPL 2.0 | Android |

EasyList and EasyPrivacy are offered under GPLv3 *or* CC BY-SA 3.0; Onyx's phone apps use them under CC BY-SA 3.0. For iPhone and iPad the lists are converted to Apple's content rule format ([ios-rules.rs](core/src/bin/ios-rules.rs)); the converted files in [ios/Onyx/Rules](ios/Onyx/Rules) are under the same licences as the lists they come from.

uBlock Origin's lists, which desktop Onyx also uses, are GPL-only and are **not** in the phone apps.
