//! 真实 HTTP 轮询代理。客户端只访问一个地址，响应标注最终处理请求的节点。
use super::{http, request::Request};
use std::{
    io::Write,
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

pub(crate) struct Listener {
    pub addr: SocketAddr,
    stop: mpsc::Sender<()>,
    task: Option<thread::JoinHandle<()>>,
}
impl Listener {
    pub fn start(serve: impl Fn(TcpStream) + Sync + Send + 'static) -> Self {
        Self::bind("127.0.0.1", serve)
    }
    pub fn bind(ip: &str, serve: impl Fn(TcpStream) + Sync + Send + 'static) -> Self {
        let ip: std::net::IpAddr = ip.parse().unwrap();
        assert!(ip.is_loopback());
        let socket = TcpListener::bind((ip, 0)).unwrap();
        let addr = socket.local_addr().unwrap();
        socket.set_nonblocking(true).unwrap();
        let (stop, done) = mpsc::channel();
        let task = thread::spawn(move || {
            thread::scope(|scope| {
                let serve = &serve;
                loop {
                    match socket.accept() {
                        Ok((stream, who)) => {
                            assert!(who.ip().is_loopback());
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_write_timeout(Some(Duration::from_secs(10)))
                                .unwrap();
                            scope.spawn(move || serve(stream));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            if done.recv_timeout(Duration::from_millis(4)).is_ok() {
                                return;
                            }
                        }
                        Err(err) => panic!("{err}"),
                    }
                }
            })
        });
        Self {
            addr,
            stop,
            task: Some(task),
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let status = self.task.take().unwrap().join();
        if !thread::panicking() {
            status.unwrap()
        }
    }
}
struct Pool {
    indices: Vec<usize>,
    cursor: usize,
}
pub(super) struct Router {
    pub endpoint: Listener,
    pool: Arc<Mutex<Pool>>,
    nodes: usize,
}
impl Router {
    pub fn new(addresses: Vec<SocketAddr>, count: usize) -> Self {
        let nodes = addresses.len();
        assert!(count > 0 && count <= nodes);
        let pool = Arc::new(Mutex::new(Pool {
            indices: (0..count).collect(),
            cursor: 0,
        }));
        let active = pool.clone();
        let endpoint = Listener::start(move |mut stream| {
            let request = Request::read(&mut stream);
            assert_eq!(request.method, "POST");
            let index = {
                let mut state = active.lock().unwrap();
                let i = state.indices[state.cursor % state.indices.len()];
                state.cursor += 1;
                i
            };
            let headers = request
                .headers
                .iter()
                .filter(|(name, _)| {
                    !matches!(name.as_str(), "accept" | "connection" | "content-length")
                })
                .map(|(name, value)| (name.as_str(), value.as_str()));
            let reply = http::request_bytes(
                addresses[index],
                "POST",
                &request.uri,
                "application/json",
                headers,
                &request.body,
                Duration::from_secs(10),
            );
            let (status, body) = match reply {
                Ok(r) => (r.status(), r.body),
                Err(_) => (502, String::new()),
            };
            write!(stream,"HTTP/1.1 {status} Fixture\r\nX-Fixture-Node: {index}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        });
        Self {
            endpoint,
            pool,
            nodes,
        }
    }
    pub fn reset(&self) {
        self.pool.lock().unwrap().cursor = 0;
    }
    pub fn set(&self, indices: &[usize]) {
        assert!(!indices.is_empty() && indices.iter().all(|i| *i < self.nodes));
        *self.pool.lock().unwrap() = Pool {
            indices: indices.to_vec(),
            cursor: 0,
        };
    }
}
