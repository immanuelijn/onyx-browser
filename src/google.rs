//! Moving in from a Google account: reads the files Google lets you download, since Google
//! offers no way for other browsers to sign in and fetch your Chrome data.
//! - Google Password Manager: passwords.google.com → Settings → Export passwords (a CSV file).
//! - Chrome bookmarks and history: takeout.google.com → Chrome (Bookmarks.html, BrowserHistory.json).
//! Either the files themselves, or the Takeout .zip with them still inside.
//! Files are only read. Runs on a background thread; nothing here touches CEF.

use crate::passwords;
use crate::store::Visit;
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;

/// The most history entries taken from one file (Onyx keeps 3,000 in all).
const HISTORY_LIMIT: usize = 3000;
/// Bigger files are not one of Google's exports. Also caps a single entry unpacked from a zip,
/// so a "zip bomb" can't blow up memory.
const MAX_FILE: u64 = 200 * 1024 * 1024;

#[derive(Default)]
pub struct FromGoogle {
    pub bookmarks: Vec<Visit>,
    pub history: Vec<Visit>,
    /// (origin, username, password)
    pub logins: Vec<(String, String, String)>,
    /// Names of files (or zip entries) that weren't one of Google's exports.
    pub unknown: Vec<String>,
}

pub fn read(paths: &[PathBuf]) -> Result<FromGoogle, String> {
    let mut out = FromGoogle::default();
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if std::fs::metadata(path).map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            out.unknown.push(name);
            continue;
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Couldn't open {name}: {e}"))?;
        if bytes.starts_with(b"PK\x03\x04") {
            read_zip(&mut out, &name, &bytes);
        } else if !ingest(&mut out, &bytes) {
            out.unknown.push(name);
        }
    }
    Ok(out)
}

/// Reads the known Google exports out of a Takeout zip, without unpacking it to disk.
fn read_zip(out: &mut FromGoogle, zip_name: &str, bytes: &[u8]) {
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        out.unknown.push(zip_name.into());
        return;
    };
    let mut found = false;
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else { continue };
        // Only files we might want, and never one big enough to be a bomb.
        let entry_name = entry.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        let wanted = entry_name.eq_ignore_ascii_case("Bookmarks.html")
            || entry_name.eq_ignore_ascii_case("BrowserHistory.json")
            || entry_name.to_ascii_lowercase().ends_with(".csv");
        if !entry.is_file() || !wanted || entry.size() > MAX_FILE {
            continue;
        }
        let mut buf = Vec::new();
        if entry.take(MAX_FILE).read_to_end(&mut buf).is_ok() && ingest(out, &buf) {
            found = true;
        }
    }
    if !found {
        out.unknown.push(zip_name.into());
    }
}

/// Classifies one file's bytes (passwords CSV, Takeout bookmarks or history) and adds what it
/// finds. Returns whether it was one of the three.
fn ingest(out: &mut FromGoogle, bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    if let Some(logins) = passwords_csv(text) {
        out.logins.extend(logins);
    } else if text.contains("NETSCAPE-Bookmark-file") {
        out.bookmarks.extend(bookmarks_html(text));
    } else if let Some(history) = serde_json::from_str::<Value>(text).ok().as_ref().and_then(takeout_history) {
        out.history.extend(history);
    } else {
        return false;
    }
    true
}

/// Google Password Manager's export: "name,url,username,password,note". None if it isn't one.
fn passwords_csv(text: &str) -> Option<Vec<(String, String, String)>> {
    let mut rows = csv(text).into_iter();
    let header: Vec<String> = rows.next()?.iter().map(|h| h.trim().to_ascii_lowercase()).collect();
    let col = |name: &str| header.iter().position(|h| h == name);
    let (url, user, pass) = (col("url")?, col("username")?, col("password")?);
    Some(
        rows.filter_map(|row| {
            let origin = passwords::origin_of(row.get(url)?.trim())?; // skips android:// apps
            let password = row.get(pass)?.clone();
            (!password.is_empty()).then(|| (origin, row.get(user).cloned().unwrap_or_default(), password))
        })
        .collect(),
    )
}

/// RFC 4180 CSV: quoted fields may hold commas, quotes ("") and line breaks.
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field) = (vec![], vec![], String::new());
    let (mut quoted, mut chars) = (false, text.chars().peekable());
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => { chars.next(); field.push('"'); }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => { row.push(std::mem::take(&mut field)); rows.push(std::mem::take(&mut row)); }
            (false, c) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Chrome's bookmarks as Takeout saves them: Netscape's HTML format, <A HREF=".." ADD_DATE="..">title</A>.
fn bookmarks_html(text: &str) -> Vec<Visit> {
    let lower = text.to_ascii_lowercase(); // same byte offsets: only ASCII letters change
    let mut out = vec![];
    let mut at = 0;
    while let Some(start) = lower[at..].find("<a ").map(|i| at + i) {
        let Some(tag_end) = lower[start..].find('>').map(|i| start + i) else { break };
        let Some(close) = lower[tag_end..].find("</a>").map(|i| tag_end + i) else { break };
        let tag = &text[start..tag_end];
        let url = unescape(attr(tag, "href").unwrap_or_default());
        if url.starts_with("https://") || url.starts_with("http://") {
            let time = attr(tag, "add_date").and_then(|d| d.parse::<u64>().ok()).unwrap_or(0) * 1000;
            out.push(Visit { url, title: unescape(text[tag_end + 1..close].trim()), time });
        }
        at = close + 4;
    }
    out
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let start = lower.find(&format!(" {name}=\""))? + name.len() + 3;
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// Takeout's Chrome history: {"Browser History": [{"title", "url", "time_usec"}, ...]}, newest kept.
fn takeout_history(json: &Value) -> Option<Vec<Visit>> {
    let mut visits: Vec<Visit> = json.get("Browser History")?.as_array()?.iter()
        .filter_map(|v| {
            let url = v.get("url")?.as_str()?;
            (url.starts_with("https://") || url.starts_with("http://")).then(|| Visit {
                url: url.into(),
                title: v.get("title").and_then(Value::as_str).unwrap_or_default().into(),
                time: v.get("time_usec").and_then(Value::as_u64).unwrap_or(0) / 1000,
            })
        })
        .collect();
    visits.sort_by_key(|v| std::cmp::Reverse(v.time));
    visits.truncate(HISTORY_LIMIT);
    Some(visits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_google_password_export() {
        let text = "name,url,username,password,note\n\
            github.com,https://github.com/login,me,\"p,a\"\"ss\",\n\
            app,android://xyz@com.app/,me,secret,\n\
            empty,https://example.com/,me,,\n\
            multi,https://Site.org/x,\"you\",\"line\nbreak\",\"a note\"\n";
        let logins = passwords_csv(text).unwrap();
        assert_eq!(logins, vec![
            ("https://github.com".into(), "me".into(), "p,a\"ss".into()),
            ("https://site.org".into(), "you".into(), "line\nbreak".into()),
        ]);
        assert!(passwords_csv("title,link\nx,y\n").is_none());
    }

    #[test]
    fn reads_takeout_bookmarks_and_history() {
        let html = "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<DL><p><DT><H3>Bar</H3>\n<DL><p>\
            <DT><A HREF=\"https://a.com/?x=1&amp;y=2\" ADD_DATE=\"1700000000\">A &amp; B</A>\n\
            <DT><A HREF=\"javascript:alert(1)\">bad</A>\n<DT><a href=\"http://b.org/\">b</a></DL>";
        let marks = bookmarks_html(html);
        assert_eq!(marks.len(), 2);
        assert_eq!((marks[0].url.as_str(), marks[0].title.as_str(), marks[0].time), ("https://a.com/?x=1&y=2", "A & B", 1_700_000_000_000));
        assert_eq!(marks[1].url, "http://b.org/");

        let json: Value = serde_json::from_str(r#"{"Browser History":[
            {"title":"Old","url":"https://old.com/","time_usec":1000000},
            {"title":"New","url":"https://new.com/","time_usec":2000000},
            {"title":"Ext","url":"chrome://settings","time_usec":3000000}]}"#).unwrap();
        let history = takeout_history(&json).unwrap();
        assert_eq!(history.iter().map(|v| (v.url.as_str(), v.time)).collect::<Vec<_>>(), vec![("https://new.com/", 2000), ("https://old.com/", 1000)]);
        assert!(takeout_history(&serde_json::json!({"x": 1})).is_none());
    }

    #[test]
    fn reads_the_files_out_of_a_takeout_zip() {
        // A minimal zip holding a passwords CSV, a bookmarks file and a history file in a Chrome folder.
        let mut buf = Vec::new();
        {
            use zip::write::SimpleFileOptions;
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opt = SimpleFileOptions::default();
            let mut put = |name: &str, body: &str| { zip.start_file(name, opt).unwrap(); std::io::Write::write_all(&mut zip, body.as_bytes()).unwrap(); };
            put("Takeout/Chrome/Passwords.csv", "url,username,password
https://a.com/,me,pw
");
            put("Takeout/Chrome/Bookmarks.html", "<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DT><A HREF=\"https://b.com/\">B</A>");
            put("Takeout/Chrome/BrowserHistory.json", r#"{"Browser History":[{"url":"https://c.com/","title":"C","time_usec":1000000}]}"#);
            put("Takeout/archive_browser.html", "<html>index, not one of ours</html>");
            zip.finish().unwrap();
        }
        let mut out = FromGoogle::default();
        read_zip(&mut out, "takeout.zip", &buf);
        assert_eq!(out.logins, vec![("https://a.com".into(), "me".into(), "pw".into())]);
        assert_eq!(out.bookmarks.iter().map(|b| b.url.as_str()).collect::<Vec<_>>(), vec!["https://b.com/"]);
        assert_eq!(out.history.iter().map(|b| b.url.as_str()).collect::<Vec<_>>(), vec!["https://c.com/"]);
        assert!(out.unknown.is_empty(), "the index html isn't .csv/.html/.json we look for, so it's skipped silently");

        let mut empty = FromGoogle::default();
        read_zip(&mut empty, "other.zip", &buf[..10]);
        assert_eq!(empty.unknown, vec!["other.zip"]);
    }
}
