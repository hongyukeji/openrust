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
