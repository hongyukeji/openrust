//! 带请求记录、流式响应闸门及错误注入能力的本机 OTLP 收集器。
use super::{
    records::{Record, Signals, decode, decode_native, partial},
    wire::Request,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Default)]
pub(super) struct State {
    pub records: Vec<Record>,
    pub parents: Vec<Option<String>>,
    pub redirect: Option<String>,
    next: BTreeMap<String, VecDeque<u16>>,
    released: BTreeSet<String>,
    retried: bool,
    closing: bool,
}
type Shared = Arc<(Mutex<State>, Condvar)>;
pub(super) struct Collector {
    pub origin: String,
    shared: Shared,
    listener: Option<JoinHandle<()>>,
}
impl Collector {
    pub fn new() -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", socket.local_addr().unwrap());
        let shared = Shared::default();
        let state = shared.clone();
        let listener = thread::spawn(move || {
            let mut handlers = vec![];
            for conn in socket.incoming() {
                let stream = conn.unwrap();
                if state.0.lock().unwrap().closing {
                    break;
                }
                let state = state.clone();
                handlers.push(thread::spawn(move || serve(stream, state)));
            }
            for task in handlers {
                task.join().unwrap();
            }
        });
        Self {
            origin,
            shared,
            listener: Some(listener),
        }
    }
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.shared.0.lock().unwrap()
    }
    pub fn len(&self) -> usize {
        self.state().records.len()
    }
    pub fn signals(&self, start: usize) -> Signals {
        decode(&self.state().records[start..])
    }
    pub fn native_signals(&self) -> Signals {
        decode_native(&self.state().records)
    }

    pub fn respond(&self, path: &str, statuses: &[u16]) {
        self.state()
            .next
            .insert(path.into(), statuses.iter().copied().collect());
    }
    pub fn release(&self, mode: &str) {
        self.state().released.insert(mode.to_owned());
        self.shared.1.notify_all();
    }
}
impl Drop for Collector {
    fn drop(&mut self) {
        self.shared
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .closing = true;
        self.shared.1.notify_all();
        let _ = TcpStream::connect(self.origin.strip_prefix("http://").unwrap());
        let joined = self.listener.take().unwrap().join();
        if !thread::panicking() {
            joined.unwrap();
        }
    }
}
fn serve(mut stream: TcpStream, state: Shared) {
    stream.set_nonblocking(false).unwrap();
    let req = Request::read(&mut stream);
    if req.method == "POST" {
        let path = req.uri.clone();
        let status = {
            let mut guard = state.0.lock().unwrap();
            let status = guard
                .next
                .get_mut(&path)
                .and_then(VecDeque::pop_front)
                .unwrap_or(200);
            guard.records.push(Record {
                path: path.clone(),
                headers: req.headers,
                bytes: req.body,
                status: match status {
                    298 | 299 => 200,
                    _ => status,
                },
            });
            status
        };
        if status == 0 {
            thread::sleep(Duration::from_secs(4));
            return;
        }
        if status == 298 {
            thread::sleep(Duration::from_millis(500));
        }
        let bytes = if status == 299 {
            partial(&path)
        } else {
            vec![]
        };
        let code = if matches!(status, 298 | 299) {
            200
        } else {
            status
        };
        let retry = if matches!(status, 429 | 503) {
            "Retry-After: 1\r\n"
        } else {
            ""
        };
        if write!(stream,"HTTP/1.0 {code} Fixture\r\nContent-Type: application/x-protobuf\r\n{retry}Content-Length: {}\r\n\r\n",bytes.len()).is_ok(){
 let _=stream.write_all(&bytes);
 }
        return;
    }
    assert_eq!(req.method, "GET");
    if let Some(mode) = req.uri.strip_prefix("/outbound-stream/") {
        if stream
            .write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 9\r\n\r\nready")
            .is_err()
        {
            return;
        }
        let (guard, _) = state
            .1
            .wait_timeout_while(state.0.lock().unwrap(), Duration::from_secs(8), |s| {
                !s.released.contains(mode) && !s.closing
            })
            .unwrap();
        if mode == "complete" && guard.released.contains(mode) {
            let _ = stream.write_all(b"done");
        }
        return;
    }
    let (retry, redirect) = {
        let mut guard = state.0.lock().unwrap();
        guard
            .parents
            .push(req.header("traceparent").map(str::to_owned));
        let retry = req.uri == "/retry" && !guard.retried;
        guard.retried |= req.uri == "/retry";
        (
            retry,
            guard.redirect.clone().filter(|_| req.uri == "/redirect"),
        )
    };
    if matches!(req.uri.as_str(), "/slow-body" | "/interrupted-body") {
        stream
            .write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 7\r\n\r\n")
            .unwrap();
        if req.uri == "/slow-body" {
            thread::sleep(Duration::from_millis(250));
            let _ = stream.write_all(b"fixture");
        }
    } else {
        let code = if retry {
            503
        } else if redirect.is_some() {
            302
        } else {
            204
        };
        let extra = redirect
            .map(|url| format!("Location: {url}\r\n"))
            .unwrap_or_default();
        write!(
            stream,
            "HTTP/1.0 {code} Fixture\r\n{extra}Content-Length: 0\r\n\r\n"
        )
        .unwrap();
    }
}
