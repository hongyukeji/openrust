//! 回环 HTTP 夹具。先记录完整请求再响应，客户端进程结束后核对多发和漏发。
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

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
    fn read(stream: &mut TcpStream) -> Self {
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

#[derive(Clone)]
pub struct Reply {
    pub code: u16,
    pub body: Value,
    pub delay: Duration,
}
impl Reply {
    pub fn json(body: Value) -> Self {
        Self {
            code: 200,
            body,
            delay: Duration::ZERO,
        }
    }
    fn write(&self, mut stream: TcpStream) {
        thread::sleep(self.delay);
        let redirect = if self.code == 307 {
            format!(
                "Location: http://{}/never\r\n",
                stream.local_addr().unwrap()
            )
        } else {
            String::new()
        };
        let body = self.body.to_string();
        let result = write!(
            stream,
            "HTTP/1.1 {} Fixture\r\nContent-Type: application/json\r\nX-Unsafe-Echo: SYNTHETIC_SECRET_HEADER\r\n{redirect}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.code,
            body.len()
        );
        if self.delay.is_zero() {
            result.unwrap();
        }
    }
}
pub struct Fixture(TcpListener);
impl Fixture {
    pub fn new() -> Self {
        let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        socket.set_nonblocking(true).unwrap();
        Self(socket)
    }
    pub fn url(&self) -> String {
        format!("http://{}", self.0.local_addr().unwrap())
    }
    pub fn exchange<T>(&self, replies: &[Reply], invoke: impl FnOnce() -> T) -> (T, Vec<Request>) {
        let done = AtomicBool::new(false);
        thread::scope(|scope| {
            let worker=scope.spawn(||{
                let mut requests=Vec::new();
                loop{
                    let finished=done.load(Ordering::Acquire);
                    match self.0.accept(){
                        Ok((mut socket,_))=>{
                            socket.set_nonblocking(false).unwrap();
                            let i=requests.len();
                            requests.push(Request::read(&mut socket));
                            if let Some(reply)=replies.get(i){
                                scope.spawn(move||reply.write(socket));
                            }else{
                                let _=socket.write_all(b"HTTP/1.1 500 Extra\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            }
                        }
                        Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>{
                            if finished {break}
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(e)=>panic!("{e}"),
                    }
                }
                requests
            });
            let output = std::panic::catch_unwind(std::panic::AssertUnwindSafe(invoke));
            done.store(true, Ordering::Release);
            let requests = worker.join().unwrap();
            let value = output.unwrap_or_else(|e| std::panic::resume_unwind(e));
            assert_eq!(requests.len(), replies.len(), "上游请求次数");
            (value, requests)
        })
    }
}
