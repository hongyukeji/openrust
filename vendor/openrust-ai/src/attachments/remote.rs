use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use bytes::Bytes;
use openrust::http::client::{Error, Factory, PendingRequest};
use url::{Host, Url};

use crate::{AiError, AiResult};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ADDRESSES: usize = 64;

pub(crate) async fn download(source: &str) -> AiResult<Bytes> {
    let url = parse(source)?;
    let port = url
        .port_or_known_default()
        .ok_or(AiError::InvalidAttachmentUrl)?;
    let addresses: Vec<_> = match url.host().ok_or(AiError::InvalidAttachmentUrl)? {
        Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
        Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
        Host::Domain(host) => tokio::time::timeout(TIMEOUT, tokio::net::lookup_host((host, port)))
            .await
            .map_err(|_| AiError::Timeout)?
            .map_err(|_| AiError::Transport)?
            .take(MAX_ADDRESSES + 1)
            .collect(),
    };
    if addresses.is_empty()
        || addresses.len() > MAX_ADDRESSES
        || addresses.iter().any(|address| !public(address.ip()))
    {
        return Err(AiError::InvalidAttachmentUrl);
    }
    let request = Factory::new()
        .map_err(crate::text::transport_error)?
        .pending_request()
        .pin_destination(url.as_str(), addresses)
        .map_err(crate::text::transport_error)?;
    fetch(request, url.as_str()).await
}

async fn fetch(request: PendingRequest, url: &str) -> AiResult<Bytes> {
    let response = request
        .without_redirecting()
        .max_response_bytes(super::MAX_ATTACHMENT_BYTES - 1)
        .timeout(TIMEOUT)
        .get(url)
        .await
        .map_err(download_error)?;
    if !response.status().is_success() {
        return Err(AiError::ProviderStatus(response.status().as_u16()));
    }
    response.body().map_err(download_error)
}

fn download_error(error: Error) -> AiError {
    match error {
        Error::BodyTooLarge => AiError::MediaTooLarge,
        error => crate::text::transport_error(error),
    }
}

fn parse(source: &str) -> AiResult<Url> {
    if source.len() > 8192
        || !source.starts_with("https://")
        || source.contains('\\')
        || source
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(AiError::InvalidAttachmentUrl);
    }
    let url = Url::parse(source).map_err(|_| AiError::InvalidAttachmentUrl)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return Err(AiError::InvalidAttachmentUrl);
    }
    Ok(url)
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !matches!(
                (a, b, c),
                (0 | 10 | 127 | 224..=255, _, _)
                    | (100, 64..=127, _)
                    | (169, 254, _)
                    | (172, 16..=31, _)
                    | (192, 0, 0 | 2)
                    | (192, 88, 99)
                    | (192, 168, _)
                    | (198, 18 | 19, _)
                    | (198, 51, 100)
                    | (203, 0, 113)
            )
        }
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            a & 0xe000 == 0x2000
                && !(a == 0x2001 && (b < 0x0200 || b == 0x0db8))
                && a != 0x2002
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    #[tokio::test]
    async fn refuses_streamed_body_at_attachment_limit() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/attachment", listener.local_addr().unwrap());
        let server = async {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
            }
            let socket = socket.get_mut();
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await
                .unwrap();
            let chunk = vec![b'x'; 100_000];
            for _ in 0..super::super::MAX_ATTACHMENT_BYTES / chunk.len() {
                socket.write_all(b"186a0\r\n").await.unwrap();
                socket.write_all(&chunk).await.unwrap();
                socket.write_all(b"\r\n").await.unwrap();
            }
        };
        let request = Factory::new().unwrap().pending_request();
        let (_, result) = tokio::join!(server, fetch(request, &url));
        assert_eq!(result, Err(AiError::MediaTooLarge));
    }

    #[tokio::test]
    async fn refuses_invalid_and_nonpublic_destinations_before_connecting() {
        for url in [
            "http://example.com/file",
            "https://user:password@example.com/file",
            "https://example.com/file#fragment",
            "https://127.0.0.1/file",
            "https://169.254.169.254/file",
            "https://[::1]/file",
            "https://[::ffff:127.0.0.1]/file",
        ] {
            assert_eq!(download(url).await, Err(AiError::InvalidAttachmentUrl));
        }
    }
}
