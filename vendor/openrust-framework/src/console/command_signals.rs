use std::{
    cell::RefCell,
    collections::VecDeque,
    future::{Future, poll_fn},
    io,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};

#[derive(Debug)]
pub struct Signals(pub(super) Vec<CommandSignal>);

impl From<CommandSignal> for Signals {
    fn from(signal: CommandSignal) -> Self {
        Self(vec![signal])
    }
}

impl<const N: usize> From<[CommandSignal; N]> for Signals {
    fn from(signals: [CommandSignal; N]) -> Self {
        Self(signals.into())
    }
}

impl<const N: usize> From<&[CommandSignal; N]> for Signals {
    fn from(signals: &[CommandSignal; N]) -> Self {
        Self(signals.to_vec())
    }
}

impl From<&[CommandSignal]> for Signals {
    fn from(signals: &[CommandSignal]) -> Self {
        Self(signals.to_vec())
    }
}

impl From<Vec<CommandSignal>> for Signals {
    fn from(signals: Vec<CommandSignal>) -> Self {
        Self(signals)
    }
}

#[derive(Clone, Debug)]
pub struct Shutdown(pub(super) tokio::sync::watch::Receiver<bool>);

impl Shutdown {
    pub fn is_requested(&self) -> bool {
        *self.0.borrow()
    }

    pub async fn wait(&self) {
        let mut receiver = self.0.clone();
        let _ = receiver.wait_for(|requested| *requested).await;
    }
}

pub fn trap_stop(console: &super::CommandIo<'_>) -> io::Result<tokio::sync::watch::Receiver<bool>> {
    let (stop, receiver) = tokio::sync::watch::channel(false);
    let signals = [
        CommandSignal::Interrupt,
        #[cfg(unix)]
        CommandSignal::Terminate,
    ];
    console.trap(signals, move |_| {
        stop.send_replace(true);
    })?;
    Ok(receiver)
}

#[doc(hidden)]
pub async fn ctrl_c() -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut interrupt = Receiver::new(libc::SIGINT)?;
        poll_fn(|cx| interrupt.poll_recv(cx))
            .await
            .ok_or_else(|| io::Error::other("中断信号监听已关闭。"))
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}

pub async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) = Receiver::new(libc::SIGTERM) {
        tokio::select! {
            _ = ctrl_c() => {},
            _ = poll_fn(|cx| terminate.poll_recv(cx)) => {},
        }
        return;
    }
    let _ = ctrl_c().await;
}

/// 当前进程可供 Artisan 命令订阅的操作系统信号。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum CommandSignal {
    Interrupt,
    Terminate,
    Quit,
    Hangup,
    Break,
    /// Unix 原生信号编号。
    Raw(i32),
    #[cfg(unix)]
    User1,
    #[cfg(unix)]
    User2,
    #[cfg(unix)]
    Unix(i32),
}

// 根命令轮询 OS 订阅，嵌套命令共享同一组订阅并拥有自己的注册作用域。
tokio::task_local! {
    static CURRENT: Scope;
    static SCRIPTED: RefCell<VecDeque<CommandSignal>>;
}

type Callback = Arc<Mutex<dyn FnMut(CommandSignal) + Send>>;
type Event = Vec<(CommandSignal, Callback)>;

struct Scope {
    id: Arc<()>,
    registry: Registry,
}

type Registry = Arc<Mutex<Vec<Subscription>>>;

struct Subscription {
    number: i32,
    receiver: Option<Receiver>,
    handlers: Vec<Handler>,
}

struct Handler {
    owner: Arc<()>,
    signal: CommandSignal,
    callback: Callback,
}

impl Scope {
    fn clear(&self) {
        let mut subscriptions = self.registry.lock().expect("信号注册表未在回调中持锁");
        subscriptions.retain_mut(|subscription| {
            subscription
                .handlers
                .retain(|handler| !Arc::ptr_eq(&handler.owner, &self.id));
            !subscription.handlers.is_empty()
        });
    }

    fn register(
        &self,
        signals: impl IntoIterator<Item = CommandSignal>,
        callback: Callback,
    ) -> io::Result<()> {
        let mut unique = std::collections::HashSet::new();
        let mut validated = Vec::new();
        for signal in signals {
            let number = signal.checked_number()?;
            if unique.insert(number) {
                validated.push((number, signal.canonical()));
            }
        }
        if validated.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "至少需要注册一个信号。",
            ));
        }
        let mut subscriptions = self.registry.lock().expect("信号注册表未在回调中持锁");
        let mut additions = Vec::new();
        let scripted = SCRIPTED.try_with(|_| ()).is_ok();
        for &(number, _) in &validated {
            if subscriptions
                .iter()
                .chain(&additions)
                .all(|entry| entry.number != number)
            {
                additions.push(Subscription {
                    number,
                    receiver: if scripted {
                        None
                    } else {
                        Some(Receiver::new(number)?)
                    },
                    handlers: Vec::new(),
                });
            }
        }
        subscriptions.extend(additions);
        for (number, signal) in validated {
            subscriptions
                .iter_mut()
                .find(|entry| entry.number == number)
                .expect("请求订阅已完成")
                .handlers
                .push(Handler {
                    owner: self.id.clone(),
                    signal,
                    callback: callback.clone(),
                });
        }
        Ok(())
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        self.clear();
    }
}

pub(super) fn trap(
    signals: impl IntoIterator<Item = CommandSignal>,
    callback: impl FnMut(CommandSignal) + Send + 'static,
) -> io::Result<()> {
    CURRENT
        .try_with(|scope| scope.register(signals, Arc::new(Mutex::new(callback))))
        .map_err(|_| io::Error::other("只能在运行中的命令内注册信号处理器。"))?
}

pub(super) fn untrap() {
    let _ = CURRENT.try_with(Scope::clear);
}

pub(super) async fn scope<T>(future: impl Future<Output = T>) -> T {
    let id = Arc::new(());
    if let Ok(registry) = CURRENT.try_with(|scope| scope.registry.clone()) {
        return CURRENT.scope(Scope { id, registry }, future).await;
    }

    let registry = Registry::default();
    let command = CURRENT.scope(
        Scope {
            id,
            registry: registry.clone(),
        },
        future,
    );
    let mut command = std::pin::pin!(command);
    loop {
        tokio::select! {
            biased;
            result = &mut command => return result,
            event = poll_fn(|cx| poll_event(&registry, cx)) => {
                for (signal, callback) in event {
                    callback.lock().unwrap_or_else(std::sync::PoisonError::into_inner)(signal);
                }
            }
        }
    }
}

pub(crate) async fn script_signals<T>(
    signals: Vec<CommandSignal>,
    command: impl Future<Output = T>,
) -> (T, Vec<CommandSignal>) {
    SCRIPTED
        .scope(RefCell::new(signals.into()), async {
            let result = command.await;
            let unmatched = SCRIPTED.with(|signals| signals.borrow_mut().drain(..).collect());
            (result, unmatched)
        })
        .await
}

fn poll_event(registry: &Registry, cx: &mut Context<'_>) -> Poll<Event> {
    let mut subscriptions = registry.lock().expect("信号注册表未在回调中持锁");
    if let Ok(event) = SCRIPTED.try_with(|signals| {
        let mut signals = signals.borrow_mut();
        let number = signals.front()?.checked_number().ok()?;
        let subscription = subscriptions.iter().find(|entry| entry.number == number)?;
        signals.pop_front();
        Some(callbacks(subscription))
    }) {
        return event.map_or(Poll::Pending, Poll::Ready);
    }
    for subscription in subscriptions.iter_mut() {
        if let Some(receiver) = &mut subscription.receiver
            && let Poll::Ready(Some(())) = receiver.poll_recv(cx)
        {
            return Poll::Ready(callbacks(subscription));
        }
    }
    Poll::Pending
}

fn callbacks(subscription: &Subscription) -> Event {
    subscription
        .handlers
        .iter()
        .rev()
        .map(|handler| (handler.signal, handler.callback.clone()))
        .collect()
}

impl CommandSignal {
    fn canonical(self) -> Self {
        #[cfg(unix)]
        if let Self::Unix(number) = self {
            return match number {
                libc::SIGINT => Self::Interrupt,
                libc::SIGTERM => Self::Terminate,
                libc::SIGQUIT => Self::Quit,
                libc::SIGHUP => Self::Hangup,
                libc::SIGUSR1 => Self::User1,
                libc::SIGUSR2 => Self::User2,
                _ => self,
            };
        }
        self
    }

    #[cfg(unix)]
    pub const fn number(self) -> i32 {
        match self {
            Self::Interrupt => libc::SIGINT,
            Self::Terminate => libc::SIGTERM,
            Self::Quit => libc::SIGQUIT,
            Self::Hangup => libc::SIGHUP,
            Self::Raw(number) | Self::Unix(number) => number,
            Self::User1 => libc::SIGUSR1,
            Self::User2 => libc::SIGUSR2,
            Self::Break => -1,
        }
    }

    fn checked_number(self) -> io::Result<i32> {
        #[cfg(unix)]
        if self != Self::Break {
            let number = self.number();
            if signal_hook::consts::FORBIDDEN.contains(&number)
                || signal_hook::low_level::signal_name(number).is_none()
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("无法捕获信号 {number}。"),
                ));
            }
            return Ok(number);
        }
        #[cfg(windows)]
        match self {
            Self::Interrupt => return Ok(0),
            Self::Break => return Ok(1),
            _ => {}
        }
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("当前系统不支持命令信号 {self:?}。"),
        ))
    }
}

#[cfg(unix)]
struct Receiver(super::unix::Signal);

#[cfg(unix)]
impl Receiver {
    fn new(number: i32) -> io::Result<Self> {
        super::unix::signal(tokio::signal::unix::SignalKind::from_raw(number)).map(Self)
    }

    fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<()>> {
        self.0.poll_recv(cx)
    }
}

#[cfg(windows)]
enum Receiver {
    Interrupt(tokio::signal::windows::CtrlC),
    Break(tokio::signal::windows::CtrlBreak),
}

#[cfg(windows)]
impl Receiver {
    fn new(number: i32) -> io::Result<Self> {
        use tokio::signal::windows::{ctrl_break, ctrl_c};
        match number {
            0 => ctrl_c().map(Self::Interrupt),
            1 => ctrl_break().map(Self::Break),
            _ => unreachable!("已校验的 Windows 信号"),
        }
    }

    fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<()>> {
        match self {
            Self::Interrupt(signal) => signal.poll_recv(cx),
            Self::Break(signal) => signal.poll_recv(cx),
        }
    }
}

#[cfg(not(any(unix, windows)))]
enum Receiver {}

#[cfg(not(any(unix, windows)))]
impl Receiver {
    fn new(_: i32) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn poll_recv(&mut self, _: &mut Context<'_>) -> Poll<Option<()>> {
        match *self {}
    }
}
