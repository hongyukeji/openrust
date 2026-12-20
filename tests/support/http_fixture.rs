//! 回环 HTTP 夹具。先记录完整请求再响应，客户端进程结束后核对多发和漏发。
use serde_json::Value;
use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

#[path = "http_request.rs"]
mod request;
pub use request::Request;

#[derive(Clone)]
pub struct Reply {
    pub code: u16,
    pub body: Value,
    pub delay: Duration,
    pub raw: Option<Vec<u8>>,
    pub retry_after: Vec<String>,
    // 明确强杀了客户端的场景允许写入套接字失败。
    pub disconnected: bool,
}
impl Reply {
    pub fn json(body: Value) -> Self {
        Self {
            code: 200,
            body,
            delay: Duration::ZERO,
            raw: None,
            retry_after: vec![],
            disconnected: false,
        }
    }
    fn write(&self, mut stream: TcpStream) {
        thread::sleep(self.delay);
        let redirect = if self.code == 302 {
            "Location: /unexpected\r\n".to_owned()
        } else if self.code == 307 {
            format!(
                "Location: http://{}/never\r\n",
                stream.local_addr().unwrap()
            )
        } else {
            String::new()
        };
        let mut retry_after = String::new();
        for value in &self.retry_after {
            assert!(!value.contains(['\r', '\n']));
            retry_after.push_str(&format!("Retry-After: {value}\r\n"));
        }
        let json = self.body.to_string();
        let body = self.raw.as_deref().unwrap_or(json.as_bytes());
        let result = write!(
            stream,
            "HTTP/1.1 {} Fixture\r\nContent-Type: application/json\r\nX-Unsafe-Echo: SYNTHETIC_SECRET_HEADER\r\n{redirect}{retry_after}Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.code,
            body.len()
        ).and_then(|_|stream.write_all(body));
        if let Err(error) = result {
            // 仅强杀、超时或超限夹具允许客户端读完头部后主动断开。
            assert!(
                (self.disconnected
                    || !self.delay.is_zero()
                    || self.raw.is_some() && body.len() > 1024 * 1024)
                    && matches!(
                        error.kind(),
                        std::io::ErrorKind::BrokenPipe
                            | std::io::ErrorKind::ConnectionReset
                            | std::io::ErrorKind::ConnectionAborted
                    ),
                "{error}"
            );
        }
    }
}
pub struct Fixture(TcpListener);

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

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
        self.respond(replies.len(), |i, _| replies[i].clone(), invoke)
    }
    /// 视频提交需要原样返回本次请求生成的关联 ID。
    pub fn respond<T>(
        &self,
        count: usize,
        reply: impl Fn(usize, &Request) -> Reply + Sync,
        invoke: impl FnOnce() -> T,
    ) -> (T, Vec<Request>) {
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
                            let request=Request::read(&mut socket);
                            // 单个响应可能被闸门挂起。此时仍需接收其他独立请求。
                            let respond=&reply;
                            requests.push(scope.spawn(move||{
                                if i<count {
                                    respond(i,&request).write(socket);
                                } else {
                                    let _=socket.write_all(
                                        b"HTTP/1.1 500 Extra\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                    );
                                }
                                request
                            }));
                        }
                        Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>{
                            if finished {break}
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(e)=>panic!("{e}"),
                    }
                }
                requests.into_iter().map(|handle|handle.join().unwrap()).collect::<Vec<_>>()
            });
            let output = std::panic::catch_unwind(std::panic::AssertUnwindSafe(invoke));
            done.store(true, Ordering::Release);
            let requests = worker.join().unwrap();
            let value = output.unwrap_or_else(|e| std::panic::resume_unwind(e));
            assert_eq!(requests.len(), count, "上游请求次数");
            (value, requests)
        })
    }
}
