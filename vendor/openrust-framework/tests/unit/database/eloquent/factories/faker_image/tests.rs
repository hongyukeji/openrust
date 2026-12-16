use std::time::Duration;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::*;

#[test]
fn faker_image_urls_match_php_format_and_encoding() {
    let faker = Faker::new("en").unwrap();
    assert_eq!(
        Faker::get_format_constants(),
        [("jpg", 2), ("jpeg", 2), ("png", 3)]
    );
    let mut options = ImageOptions {
        category: Some("a b"),
        word: Some("你好~*"),
        randomize: false,
        gray: true,
        format: "JPEG",
        ..ImageOptions::default()
    };
    let expected =
        "https://via.placeholder.com/640x480.JPEG/CCCCCC?text=a+b+%E4%BD%A0%E5%A5%BD%7E%2A";
    assert_eq!(faker.image_url(&options).unwrap(), expected);
    assert_eq!(
        faker.unique_with_reset(false).image_url(&options).unwrap(),
        expected
    );
    assert!(faker.unique_with_reset(false).image_url(&options).is_err());
    options.format = "gif";
    assert!(faker.image_url(&options).is_err());
    options.format = "png";
    options.category = None;
    options.word = None;
    options.gray = false;
    let url = faker.image_url(&options).unwrap();
    let color = url.rsplit('/').next().unwrap().as_bytes();
    assert_eq!(&color[..2], b"00");
    assert_eq!(color[2], color[3]);
    assert_eq!(color[4], color[5]);
}

#[tokio::test]
async fn faker_image_download_publishes_only_complete_successes() {
    let directory = tempfile::tempdir().unwrap();
    for (response, expected) in [
        (
            &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nimage"[..],
            true,
        ),
        (
            &b"HTTP/1.1 404 Not Found\r\nContent-Length: 5\r\nConnection: close\r\n\r\nerror"[..],
            false,
        ),
        (
            &b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nshort"[..],
            false,
        ),
    ] {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let worker = tokio::spawn(async move {
            let (mut client, _) = server.accept().await.unwrap();
            let mut buffer = [0; 1024];
            let count = client.read(&mut buffer).await.unwrap();
            assert!(buffer[..count].starts_with(b"GET / "));
            client.write_all(response).await.unwrap();
        });
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            download_image(&url, directory.path(), "png", false),
        )
        .await
        .unwrap()
        .unwrap();
        worker.await.unwrap();
        assert_eq!(result.is_some(), expected);
        if let Some(name) = result {
            assert_eq!(name.extension().unwrap(), "png");
            assert_eq!(name.file_stem().unwrap().len(), 32);
            let path = directory.path().join(name);
            assert_eq!(std::fs::read(&path).unwrap(), b"image");
            std::fs::remove_file(path).unwrap();
        }
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
