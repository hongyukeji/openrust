use std::{
    any::Any,
    backtrace::Backtrace,
    cell::RefCell,
    fmt,
    future::{Future, poll_fn},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Once,
    task::Poll,
};

thread_local! {
    static BOUNDARY: RefCell<Option<Boundary>> = const { RefCell::new(None) };
}

struct Boundary {
    debug: bool,
    panic: Option<Panic>,
}

/// 请求处理期间捕获的 panic。
#[derive(Debug)]
pub struct Panic {
    message: String,
    location: Option<PanicLocation>,
    backtrace: Option<Backtrace>,
}

impl Panic {
    pub const fn location(&self) -> Option<&PanicLocation> {
        self.location.as_ref()
    }

    pub(crate) fn backtrace(&self) -> Option<&Backtrace> {
        self.backtrace.as_ref()
    }

    pub(crate) fn into_error(self) -> crate::Error {
        crate::Error::from_panic(self)
    }
}

impl fmt::Display for Panic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.location {
            Some(location) => write!(formatter, "panic at {location}: {}", self.message),
            None => write!(formatter, "panic: {}", self.message),
        }
    }
}

impl std::error::Error for Panic {}

/// panic 发生的源码位置。
#[derive(Debug)]
pub struct PanicLocation {
    pub file: String,
    pub line: u32,
    column: u32,
}

impl fmt::Display for PanicLocation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.split_once("/registry/src/").map_or_else(
            || {
                self.file
                    .split_once("/git/checkouts/")
                    .map_or(self.file.as_str(), |(_, path)| path)
            },
            |(_, path)| path.split_once('/').map_or(path, |(_, file)| file),
        );
        write!(formatter, "{file}:{}:{}", self.line, self.column)
    }
}

/// 仅在当前线程轮询已启用调试的请求时抓取应用错误栈。
pub(crate) fn captures_trace() -> bool {
    BOUNDARY
        .try_with(|boundary| boundary.borrow().as_ref().is_some_and(|state| state.debug))
        .unwrap_or(false)
}

pub(crate) async fn catch<F: Future>(debug: bool, future: F) -> Result<F::Output, Panic> {
    let mut future = std::pin::pin!(future);
    poll_fn(
        |context| match catch_sync(debug, || future.as_mut().poll(context)) {
            Ok(Poll::Ready(result)) => Poll::Ready(Ok(result)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(panic) => Poll::Ready(Err(panic)),
        },
    )
    .await
}

fn catch_sync<T>(debug: bool, action: impl FnOnce() -> T) -> Result<T, Panic> {
    install_hook();
    let previous = BOUNDARY.replace(Some(Boundary { debug, panic: None }));
    let result = catch_unwind(AssertUnwindSafe(action));
    let latest = BOUNDARY
        .replace(previous)
        .and_then(|boundary| boundary.panic);

    result.map_err(|payload| {
        let message = message(payload.as_ref()).unwrap_or("应用发生 panic");
        // resume_unwind 可跳过 hook，不能取到此前一次已处理 panic 的位置。
        latest
            .filter(|panic| panic.message == message)
            .unwrap_or_else(|| Panic {
                message: message.to_owned(),
                location: None,
                backtrace: None,
            })
    })
}

fn install_hook() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let handled = BOUNDARY
                .try_with(|location| {
                    let mut state = location.borrow_mut();
                    let Some(captured) = state.as_mut() else {
                        return false;
                    };
                    captured.panic = Some(Panic {
                        message: info.payload_as_str().unwrap_or("应用发生 panic").to_owned(),
                        location: info.location().map(|location| PanicLocation {
                            file: location.file().to_owned(),
                            line: location.line(),
                            column: location.column(),
                        }),
                        backtrace: captured.debug.then(Backtrace::force_capture),
                    });
                    true
                })
                .unwrap_or(false);
            if !handled {
                previous(info);
            }
        }));
    });
}

pub(crate) fn message(payload: &(dyn Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
}
