//! 本机 HTTP 验收夹具只接收带 Content-Length 的单个请求。
use std::{collections::BTreeMap, io::Read, net::TcpStream, time::Duration};

pub struct Request {
    pub method: String,
    pub uri: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}
impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
    pub fn read(stream: &mut TcpStream) -> Self {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut raw = Vec::new();
        loop {
            let mut buffer = [0; 8192];
            let n = stream.read(&mut buffer).unwrap();
            assert!(n > 0 && raw.len() < 1024 * 1024);
            raw.extend_from_slice(&buffer[..n]);
            let mut fields = [httparse::EMPTY_HEADER; 64];
            let mut request = httparse::Request::new(&mut fields);
            if let httparse::Status::Complete(offset) = request.parse(&raw).unwrap() {
                let headers: BTreeMap<_, _> = request
                    .headers
                    .iter()
                    .map(|h| {
                        (
                            h.name.to_ascii_lowercase(),
                            str::from_utf8(h.value).unwrap().to_owned(),
                        )
                    })
                    .collect();
                let size = headers["content-length"].parse::<usize>().unwrap();
                assert!(size <= 1024 * 1024);
                let mut body = raw[offset..].to_vec();
                let n = body.len();
                body.resize(size, 0);
                stream.read_exact(&mut body[n..]).unwrap();
                return Self {
                    method: request.method.unwrap().into(),
                    uri: request.path.unwrap().into(),
                    headers,
                    body,
                };
            }
        }
    }
}
