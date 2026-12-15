// 订阅计数改编自 Laravel Rust 7837d40d8 console/signals.rs，许可见 console/markup/LICENSE-UPSTREAM.md。
// Tokio 不会在监听器释放后复原默认行为。命令与常驻服务共享计数。
use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

struct Entry {
    subscribers: usize,
    default: Arc<AtomicBool>,
}

fn entries() -> &'static Mutex<HashMap<i32, Entry>> {
    static ENTRIES: OnceLock<Mutex<HashMap<i32, Entry>>> = OnceLock::new();
    ENTRIES.get_or_init(Mutex::default)
}

struct Lease(i32);

impl Lease {
    fn acquire(number: i32) -> io::Result<Self> {
        let mut entries = entries().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = entries.get_mut(&number) {
            entry.subscribers += 1;
            entry.default.store(false, Ordering::SeqCst);
        } else {
            let default = Arc::new(AtomicBool::new(false));
            signal_hook::flag::register_conditional_default(number, Arc::clone(&default))?;
            entries.insert(
                number,
                Entry {
                    subscribers: 1,
                    default,
                },
            );
        }
        Ok(Self(number))
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut entries = entries().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = entries.get_mut(&self.0) {
            entry.subscribers -= 1;
            entry
                .default
                .store(entry.subscribers == 0, Ordering::SeqCst);
        }
    }
}

pub struct Signal {
    receiver: tokio::signal::unix::Signal,
    _lease: Lease,
}

pub fn signal(kind: tokio::signal::unix::SignalKind) -> io::Result<Signal> {
    let number = kind.as_raw_value();
    if signal_hook::consts::FORBIDDEN.contains(&number) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "无法捕获该信号。",
        ));
    }
    let lease = Lease::acquire(number)?;
    Ok(Signal {
        receiver: tokio::signal::unix::signal(kind)?,
        _lease: lease,
    })
}

impl Signal {
    pub async fn recv(&mut self) -> Option<()> {
        self.receiver.recv().await
    }

    pub(super) fn poll_recv(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<()>> {
        self.receiver.poll_recv(cx)
    }
}
