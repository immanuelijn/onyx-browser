//! Proxies with a login. Chromium's --proxy-server can't carry a username and password, and CEF
//! doesn't ask Onyx for a proxy's login, so an instance whose HTTP proxy has one browses through
//! this relay on 127.0.0.1: it adds the login to each request on its way to the real proxy.

use base64::{Engine as _, prelude::BASE64_STANDARD};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};

/// Starts the relay for `upstream` ("host:port") and returns its local port.
/// shortcut: any program on this computer could use the relay (and so the login) while the instance runs; bind a per-instance secret if that matters.
pub fn start(upstream: String, user: &str, password: &str) -> io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let auth = format!("Proxy-Authorization: Basic {}\r\n", BASE64_STANDARD.encode(format!("{user}:{password}")));
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let (upstream, auth) = (upstream.clone(), auth.clone());
            std::thread::spawn(move || {
                let _ = relay(client, &upstream, &auth);
            });
        }
    });
    Ok(port)
}

fn relay(mut client: TcpStream, upstream: &str, auth: &str) -> io::Result<()> {
    let (head, rest) = read_head(&mut client)?;
    let mut server = TcpStream::connect(upstream)?;
    server.write_all(&add_login(&head, auth).chars().map(|c| c as u8).collect::<Vec<u8>>())?;
    server.write_all(&rest)?;
    let (mut client_in, mut server_out) = (client.try_clone()?, server.try_clone()?);
    let up = std::thread::spawn(move || {
        let _ = io::copy(&mut client_in, &mut server_out);
        let _ = server_out.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut server, &mut client);
    let _ = client.shutdown(Shutdown::Both);
    let _ = up.join();
    Ok(())
}

/// The request line and headers (up to the blank line), and whatever came after them.
fn read_head(client: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = data.split_off(end + 4);
            // Bytes as chars one to one (and back in relay), so header bytes that aren't UTF-8 survive.
            return Ok((data.iter().map(|&b| b as char).collect(), rest));
        }
        if data.len() > 64 * 1024 {
            return Err(io::Error::other("request head too long"));
        }
        let n = client.read(&mut buf)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        data.extend_from_slice(&buf[..n]);
    }
}

/// Adds the login after the request line. A plain-HTTP request also gets `Connection: close`, so the
/// browser can't send a second request down this connection without the login.
fn add_login(head: &str, auth: &str) -> String {
    let (first, headers) = head.split_once("\r\n").unwrap_or((head, ""));
    let tunnel = first.starts_with("CONNECT ");
    let kept: String = headers
        .split_inclusive("\r\n")
        .filter(|h| {
            let name = h.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
            name != "proxy-authorization" && (tunnel || (name != "connection" && name != "proxy-connection"))
        })
        .collect();
    let close = if tunnel { "" } else { "Connection: close\r\n" };
    format!("{first}\r\n{auth}{close}{kept}")
}

#[cfg(test)]
#[test]
fn the_login_goes_into_every_request() {
    let auth = "Proxy-Authorization: Basic eDp5\r\n";
    assert_eq!(
        add_login("CONNECT a.com:443 HTTP/1.1\r\nHost: a.com:443\r\nProxy-Connection: keep-alive\r\n\r\n", auth),
        "CONNECT a.com:443 HTTP/1.1\r\nProxy-Authorization: Basic eDp5\r\nHost: a.com:443\r\nProxy-Connection: keep-alive\r\n\r\n"
    );
    assert_eq!(
        add_login("GET http://a.com/ HTTP/1.1\r\nHost: a.com\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: x\r\n\r\n", auth),
        "GET http://a.com/ HTTP/1.1\r\nProxy-Authorization: Basic eDp5\r\nConnection: close\r\nHost: a.com\r\n\r\n"
    );
}

#[cfg(test)]
#[test]
fn a_tunnel_carries_bytes_both_ways() {
    // A stand-in proxy: checks the login, answers the CONNECT, then echoes.
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = upstream.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut conn, _) = upstream.accept().unwrap();
        let (head, rest) = read_head(&mut conn).unwrap();
        assert!(head.contains("Proxy-Authorization: Basic bWU6cEBzcw==\r\n"), "{head}");
        conn.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").unwrap();
        conn.write_all(&rest).unwrap();
        let _ = io::copy(&mut conn.try_clone().unwrap(), &mut conn);
    });
    let port = start(address, "me", "p@ss").unwrap();
    let mut browser = TcpStream::connect(("127.0.0.1", port)).unwrap();
    browser.write_all(b"CONNECT a.com:443 HTTP/1.1\r\nHost: a.com:443\r\n\r\nhello").unwrap();
    let mut got = vec![0u8; 44];
    browser.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"HTTP/1.1 200 Connection established\r\n\r\nhello");
}
