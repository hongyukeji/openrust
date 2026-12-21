//! 本机 HTTP 验收夹具一次读取一个请求。无正文 GET 可省略 Content-Length。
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
        Self::read_from(stream)
    }
    pub fn read_from(stream: &mut impl Read) -> Self {
        Self::read_with_empty_body(stream, |_, _| false)
    }
    /// 少数协议将所有参数放在 URI 中，允许调用方逐个指定没有正文的请求。
    pub fn read_with_empty_body(
        stream: &mut impl Read,
        bodyless: impl Fn(&str, &str) -> bool,
    ) -> Self {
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
                assert!(
                    !headers.contains_key("transfer-encoding"),
                    "夹具不支持传输编码"
                );
                let size = match headers.get("content-length") {
                    Some(value) => value.parse::<usize>().unwrap(),
                    None if request.method == Some("GET") => 0,
                    None if bodyless(request.method.unwrap(), request.path.unwrap()) => 0,
                    None => panic!("夹具请求缺少 Content-Length"),
                };
                assert!(size <= 1024 * 1024);
                let mut body = raw[offset..].to_vec();
                let n = body.len();
                assert!(n <= size, "正文超过声明长度");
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
