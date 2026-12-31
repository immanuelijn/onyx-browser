package io.github.immanuelijn.onyx

/** The Rust core (mobile/core): ad blocking and address handling, shared with desktop Onyx. */
object Core {
    init { System.loadLibrary("onyxcore") }

    @JvmStatic external fun load(ads: String, trackers: String, cookies: String)
    @JvmStatic external fun blocks(url: String, page: String, kind: String): Boolean
    /** Styles that hide ads on this page; [names] are the class and id names it uses, or null. */
    @JvmStatic external fun css(page: String, names: String?): String
    /** Typed text as a web address or a search. */
    @JvmStatic external fun address(typed: String, engine: String): String
    /** The address without tracking parameters, or null when it has none. */
    @JvmStatic external fun clean(url: String): String?
    /** "news.example.co.uk/a" -> "example.co.uk". */
    @JvmStatic external fun site(url: String): String?
    /** The well-known site this address imitates, or null. */
    @JvmStatic external fun imitates(url: String): String?
}
