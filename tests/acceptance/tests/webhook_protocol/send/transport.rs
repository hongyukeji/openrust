//! 仅在本地回环转发到本次创建的接收端，逐字核对代理认证、协议和固定 IP。
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{self, ErrorKind};
use std::net::TcpStream;
use std::sync::atomic::{AtomicUsize, Ordering};
#[derive(Default)]
pub(super) struct Proxy {
    pub targets: Mutex<Vec<SocketAddr>>,
    pub rejected: AtomicUsize,
}
fn bytes(stream: &mut impl Read, n: usize) -> Vec<u8> {
    let mut buf = vec![0; n];
    stream.read_exact(&mut buf).unwrap();
    buf
}
fn field(stream: &mut impl Read) -> Vec<u8> {
    let n = bytes(stream, 1)[0];
    bytes(stream, n as usize)
}
fn line(stream: &mut impl Read) -> String {
    let mut text = Vec::new();
    while !text.ends_with(b"\r\n") {
        assert!(text.len() < 1024);
        text.push(bytes(stream, 1)[0]);
    }
    String::from_utf8(text).unwrap()
}
impl Proxy {
    pub(super) fn handle(&self, client: &mut (impl Read + Write), dest: SocketAddr, socks: bool) {
        assert!(dest.ip().is_loopback());
        if socks {
            assert_eq!(bytes(client, 1), [5]);
            assert!(field(client).contains(&2));
            client.write_all(&[5, 2]).unwrap();
            let version = bytes(client, 1);
            let user = field(client);
            let password = field(client);
            if version != [1] || user != b"fixture-user" || password != b"local p@ss/%" {
                self.rejected.fetch_add(1, Ordering::SeqCst);
                client.write_all(&[1, 1]).unwrap();
                return;
            }
            client.write_all(&[1, 0]).unwrap();
            assert_eq!(
                bytes(client, 4),
                [5, 1, 0, if dest.is_ipv6() { 4 } else { 1 }]
            );
            match dest.ip() {
                std::net::IpAddr::V4(ip) => assert_eq!(bytes(client, 4), ip.octets()),
                std::net::IpAddr::V6(ip) => assert_eq!(bytes(client, 16), ip.octets()),
            }
            assert_eq!(bytes(client, 2), dest.port().to_be_bytes());
        } else {
            assert_eq!(line(client), format!("CONNECT {dest} HTTP/1.1\r\n"));
            let mut headers = std::collections::BTreeMap::new();
            for i in 0..16 {
                let raw = line(client);
                if raw == "\r\n" {
                    break;
                }
                assert!(i < 15);
                let (key, value) = raw.split_once(':').unwrap();
                headers.insert(key.to_ascii_lowercase(), value.trim().to_owned());
            }
            let expected = format!("Basic {}", STANDARD.encode(b"fixture-user:local p@ss/%"));
            if headers.get("proxy-authorization") != Some(&expected) {
                self.rejected.fetch_add(1, Ordering::SeqCst);
                client
                    .write_all(
                        b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n",
                    )
                    .unwrap();
                return;
            }
            assert_eq!(headers["host"], dest.to_string());
        }
        self.targets.lock().unwrap().push(dest);
        let mut peer = TcpStream::connect_timeout(&dest, Duration::from_secs(6)).unwrap();
        peer.set_read_timeout(Some(Duration::from_millis(8)))
            .unwrap();
        peer.set_write_timeout(Some(Duration::from_secs(6)))
            .unwrap();
        client
            .write_all(if socks {
                &[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]
            } else {
                b"HTTP/1.1 200 Connection Established\r\n\r\n"
            })
            .unwrap();
        relay(client, &mut peer);
    }
}
fn forward(input: &mut impl Read, out: &mut impl Write) -> io::Result<bool> {
    let mut buf = [0; 8192];
    match input.read(&mut buf) {
        Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
        Ok(n) => {
            out.write_all(&buf[..n])?;
            out.flush()?;
            Ok(true)
        }
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(false),
        Err(e) => Err(e),
    }
}
fn relay(client: &mut (impl Read + Write), peer: &mut TcpStream) {
    let mut last = Instant::now();
    while last.elapsed() < Duration::from_secs(6) {
        let Ok(sent) = forward(client, peer) else {
            break;
        };
        let Ok(received) = forward(peer, client) else {
            break;
        };
        if sent || received {
            last = Instant::now()
        }
    }
}
