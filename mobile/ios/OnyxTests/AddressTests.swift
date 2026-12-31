import XCTest
@testable import Onyx

/// The same cases as the tests in src/shields.rs and src/browser.rs.
final class AddressTests: XCTestCase {
    func testTypedTextIsAnAddressOrASearch() {
        XCTAssertEqual(Address.typed("example.com/a", engine: "ddg"), "https://example.com/a")
        XCTAssertEqual(Address.typed(" HTTPS://Example.com ", engine: "ddg"), "HTTPS://Example.com")
        XCTAssertEqual(Address.typed("localhost:8080/x", engine: "ddg"), "http://localhost:8080/x")
        XCTAssertEqual(Address.typed("192.168.1.1", engine: "ddg"), "http://192.168.1.1")
        for search in ["3.5", "e.g.", "a@b.com", "what...why", "rust", "example.com/a b", "javascript:alert(1)"] {
            XCTAssertTrue(Address.typed(search, engine: "ddg").hasPrefix("https://duckduckgo.com/?q="), search)
        }
        XCTAssertEqual(Address.typed("c++ & rust?", engine: "ddg"), "https://duckduckgo.com/?q=c%2B%2B%20%26%20rust%3F&kae=d")
        XCTAssertEqual(Address.typed("rust", engine: "brave"), "https://search.brave.com/search?q=rust")
    }

    func testCleansLinks() {
        let clean = { (s: String) in Address.clean(URL(string: s)!)?.absoluteString }
        XCTAssertEqual(clean("https://a.com/p?utm_source=x&id=5&fbclid=abc#top"), "https://a.com/p?id=5#top")
        XCTAssertEqual(clean("https://a.com/?gclid=1"), "https://a.com/")
        XCTAssertEqual(clean("https://a.com/?UTM_Source=1&q=a%2Bb"), "https://a.com/?q=a%2Bb")
        XCTAssertNil(clean("https://a.com/?q=utm_source"))
        XCTAssertNil(clean("https://a.com/"))
    }

    func testFindsFakeSites() {
        for (fake, real) in [
            ("cgatgpt.com", "chatgpt.com"), ("chtagpt.com", "chatgpt.com"), ("www.paypa1.com", "paypal.com"),
            ("steamcommunlty.com", "steamcommunity.com"), ("chatgpt.com.login-help.xyz", "chatgpt.com"), ("paypal.com.secure.verify.ru", "paypal.com"),
        ] { XCTAssertEqual(Address.imitates(fake), real, fake) }
        for fine in ["chatgpt.com", "mail.google.com", "google.de", "amazon.co.uk", "github.io", "localhost", "192.168.1.1", "gitlab.com", "x.co", "example.com"] {
            XCTAssertNil(Address.imitates(fine), fine)
        }
        XCTAssertEqual(Address.site("a.b.amazon.co.uk"), "amazon.co.uk")
    }
}
