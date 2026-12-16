mod rest_api;

use std::{
    collections::{HashMap, HashSet},
    io,
    sync::Arc,
    time::Duration,
};

use axum::{
    Router,
    extract::{
        DefaultBodyLimit, Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, header::ORIGIN},
    response::Response,
    routing::get,
};
use futures_util::{FutureExt as _, SinkExt as _};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, mpsc},
    time::{self, Instant},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use super::{
    Delivery,
    channels::{ChannelBroker, Frame, Member, user_channel_id},
    signatures,
};

#[cfg(feature = "redis")]
use super::scaling::{Message as ScalingMessage, PRESENCE_SWEEP, Publisher, Subscriber};
#[cfg(feature = "redis")]
use futures_util::{StreamExt as _, stream};

const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_BATCH: usize = 64;

/// Runtime policy and credentials for one Reverb application.
pub struct Application {
    pub id: String,
    pub key: String,
    pub secret: String,
    pub allowed_origins: Vec<String>,
    pub activity_timeout: Duration,
    pub ping_interval: Duration,
    pub max_connections: Option<usize>,
    pub max_message_size: usize,
    pub client_events: ClientEvents,
}

#[derive(Clone, Copy)]
pub enum ClientEvents {
    Disabled,
    Members,
    All,
}

#[derive(Clone, Copy, Deserialize)]
pub(crate) struct RateLimit {
    max_attempts: u32,
    decay_seconds: u64,
    terminate: bool,
}

struct Window {
    limit: RateLimit,
    started: Instant,
    attempts: u32,
}

impl Window {
    fn allows(&mut self, now: Instant) -> bool {
        if now.duration_since(self.started) >= Duration::from_secs(self.limit.decay_seconds) {
            self.started = now;
            self.attempts = 0;
        }
        if self.attempts >= self.limit.max_attempts {
            return false;
        }
        self.attempts += 1;
        true
    }
}

struct App {
    max_channels: usize,
    rate_limit: Option<RateLimit>,
    configuration: Application,
    broker: ChannelBroker,
}

#[derive(Default)]
struct ActivityLog(Option<mpsc::Sender<String>>);

impl ActivityLog {
    fn start() -> io::Result<Self> {
        use std::io::Write as _;

        let (sender, mut entries) = mpsc::channel::<String>(1024);
        std::thread::Builder::new()
            .name("reverb-debug".into())
            .spawn(move || {
                while let Some(entry) = entries.blocking_recv() {
                    if writeln!(io::stderr(), "[reverb] {entry}").is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self(Some(sender)))
    }

    fn record(&self, describe: impl FnOnce() -> String) {
        // 终端写入慢时跳过诊断，不能阻塞连接或积压消息。
        if let Some(sender) = &self.0
            && let Ok(slot) = sender.try_reserve()
        {
            slot.send(describe());
        }
    }
}

#[test]
fn debug_log_skips_formatting_when_unavailable() {
    ActivityLog::default().record(|| panic!("未开启调试"));
    let (sender, mut receiver) = mpsc::channel(1);
    let log = ActivityLog(Some(sender));
    log.record(|| "first".into());
    log.record(|| panic!("诊断队列已满"));
    assert_eq!(receiver.try_recv().unwrap(), "first");
    drop(receiver);
    log.record(|| panic!("接收端已退出"));
}

struct Writers {
    active: AtomicUsize,
    threshold: usize,
    turns: Semaphore,
}

impl Writers {
    fn new() -> Self {
        let cpus = std::thread::available_parallelism().map_or(4, usize::from);
        Self {
            active: AtomicUsize::new(0),
            threshold: (cpus * 3 / 4).max(2),
            turns: Semaphore::new((cpus / 2).max(2)),
        }
    }

    async fn write(&self, batch: impl Future<Output = bool>) -> bool {
        let crowded = self.active.fetch_add(1, Ordering::Relaxed) >= self.threshold;
        // 等待许可期间取消连接也必须归还计数。
        let active = ActiveWrite(&self.active);
        let turn = if crowded {
            self.turns.acquire().await.ok()
        } else {
            None
        };
        let mut write = std::pin::pin!(time::timeout(SEND_TIMEOUT, batch));
        let ready = write.as_mut().now_or_never();
        // 套接字暂时不可写时，让其他连接先发送，沿用同一个超时。
        drop(turn);
        drop(active);
        match ready {
            Some(result) => result.unwrap_or(false),
            None => write.await.unwrap_or(false),
        }
    }
}

struct ActiveWrite<'a>(&'a AtomicUsize);

impl Drop for ActiveWrite<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

#[tokio::test]
async fn cancelled_writer_releases_active_count() {
    let writers = Writers {
        active: AtomicUsize::new(0),
        threshold: 0,
        turns: Semaphore::new(0),
    };
    {
        let mut waiting = std::pin::pin!(writers.write(async { true }));
        assert!(waiting.as_mut().now_or_never().is_none());
        assert_eq!(writers.active.load(Ordering::Relaxed), 1);
    }
    assert_eq!(writers.active.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn slow_writer_yields_its_turn() {
    let writers = Writers {
        active: AtomicUsize::new(0),
        threshold: 0,
        turns: Semaphore::new(1),
    };
    let mut slow = std::pin::pin!(writers.write(std::future::pending()));
    assert!(slow.as_mut().now_or_never().is_none());
    assert_eq!(writers.write(async { true }).now_or_never(), Some(true));
    assert_eq!(writers.active.load(Ordering::Relaxed), 0);
}

struct ServerState {
    writers: Writers,
    debug: ActivityLog,
    prefix: String,
    ids: HashMap<String, Arc<App>>,
    keys: HashMap<String, Arc<App>>,
    shutdown: CancellationToken,
    sockets: TaskTracker,
    #[cfg(feature = "redis")]
    publisher: Option<Publisher>,
}

/// Pusher-compatible Reverb listener for configured applications.
pub struct Server {
    state: Arc<ServerState>,
    max_request_size: usize,
    #[cfg(feature = "redis")]
    subscriber: Option<Subscriber>,
}

impl Server {
    pub fn new(
        applications: impl IntoIterator<Item = Application>,
        prefix: &str,
        max_request_size: usize,
    ) -> io::Result<Self> {
        Self::with_limits(
            applications.into_iter().map(|app| (app, 1000, None)),
            prefix,
            max_request_size,
        )
    }

    pub(crate) fn with_limits(
        applications: impl IntoIterator<Item = (Application, usize, Option<RateLimit>)>,
        prefix: &str,
        max_request_size: usize,
    ) -> io::Result<Self> {
        let prefix = prefix.trim_matches('/');
        if !prefix.is_empty()
            && !prefix.split('/').all(|segment| {
                !segment.is_empty()
                    && segment
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            })
        {
            return Err(invalid("Invalid Reverb server path."));
        }
        let mut ids = HashMap::new();
        let mut keys = HashMap::new();
        for (configuration, max_channels, rate_limit) in applications {
            if configuration.id.trim().is_empty()
                || configuration.key.trim().is_empty()
                || configuration.secret.trim().is_empty()
            {
                return Err(invalid("每个 Reverb 应用都需要非空的 ID、Key 和 Secret。"));
            }
            if configuration.key.contains(':') {
                return Err(invalid("Reverb 应用 Key 不能包含冒号。"));
            }
            if ids.contains_key(&configuration.id) {
                return Err(invalid("Reverb 应用 ID 重复。"));
            }
            if keys.contains_key(&configuration.key) {
                return Err(invalid("Reverb 应用 Key 重复。"));
            }
            if configuration.ping_interval.is_zero()
                || configuration.activity_timeout.is_zero()
                || configuration.max_message_size == 0
            {
                return Err(invalid(
                    "Reverb 心跳间隔、活动超时和消息大小上限必须为正数。",
                ));
            }
            let app = Arc::new(App {
                max_channels,
                rate_limit,
                configuration,
                broker: ChannelBroker::default(),
            });
            ids.insert(app.configuration.id.clone(), app.clone());
            keys.insert(app.configuration.key.clone(), app);
        }
        if ids.is_empty() {
            return Err(invalid(
                "未配置 Reverb 应用，请设置 REVERB_APP_ID、REVERB_APP_KEY 和 REVERB_APP_SECRET。",
            ));
        }
        if max_request_size == 0 {
            return Err(invalid("Reverb 请求大小上限必须为正数。"));
        }
        Ok(Self {
            state: Arc::new(ServerState {
                writers: Writers::new(),
                debug: ActivityLog::default(),
                prefix: if prefix.is_empty() {
                    String::new()
                } else {
                    format!("/{prefix}")
                },
                ids,
                keys,
                shutdown: CancellationToken::new(),
                sockets: TaskTracker::new(),
                #[cfg(feature = "redis")]
                publisher: None,
            }),
            max_request_size,
            #[cfg(feature = "redis")]
            subscriber: None,
        })
    }

    /// Enables protocol diagnostics without dumping payloads or credentials.
    pub(crate) fn with_debug(mut self, debug: bool) -> io::Result<Self> {
        if debug {
            Arc::get_mut(&mut self.state)
                .expect("unshared listener state")
                .debug = ActivityLog::start()?;
        }
        Ok(self)
    }

    #[cfg(not(feature = "redis"))]
    pub async fn with_redis(self, _: &str, _: String, _: Duration) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Reverb 跨节点广播需要启用 redis 功能",
        ))
    }

    #[cfg(feature = "redis")]
    /// Connects this listener to a shared Redis delivery channel before accepting traffic.
    pub async fn with_redis(
        mut self,
        url: &str,
        channel: String,
        timeout: Duration,
    ) -> io::Result<Self> {
        let (subscriber, publisher) = Subscriber::connect(url, channel, timeout).await?;
        Arc::get_mut(&mut self.state)
            .expect("server state has not been shared")
            .publisher = Some(publisher);
        self.subscriber = Some(subscriber);
        Ok(self)
    }

    pub async fn serve(self, listener: TcpListener, shutdown: CancellationToken) -> io::Result<()> {
        self.serve_listener(listener, shutdown).await
    }

    pub(crate) async fn serve_listener(
        self,
        listener: impl axum::serve::Listener<Addr = std::net::SocketAddr>,
        shutdown: CancellationToken,
    ) -> io::Result<()> {
        let socket_shutdown = self.state.shutdown.clone();
        let sockets = self.state.sockets.clone();
        let stop_sockets = socket_shutdown.clone();
        #[cfg(feature = "redis")]
        let redis =
            self.subscriber
                .zip(self.state.publisher.clone())
                .map(|(subscriber, publisher)| {
                    let state = self.state.clone();
                    let presence = state.clone();
                    let metrics = state.clone();
                    let stop = stop_sockets.clone();
                    tokio::spawn(subscriber.run(
                        stop,
                        publisher,
                        move |delivery| state.deliver_cluster(delivery),
                        move |request| {
                            metrics
                                .ids
                                .get(&request.app_id)
                                .map_or_else(Default::default, |app| {
                                    app.broker
                                        .metrics(&request.selected, request.prefix.as_deref())
                                })
                        },
                        move || presence.close_presence(),
                    ))
                });
        #[cfg(feature = "redis")]
        let presence = self.state.publisher.clone().map(|publisher| {
            let state = self.state.clone();
            let stop = stop_sockets.clone();
            tokio::spawn(async move { state.refresh_presence(publisher, stop).await })
        });
        let router = Router::new()
            .route(&format!("{}/app/{{key}}", self.state.prefix), get(upgrade))
            .merge(rest_api::routes(&self.state.prefix))
            .layer(DefaultBodyLimit::max(self.max_request_size))
            .with_state(self.state);
        let result = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                shutdown.cancelled().await;
                socket_shutdown.cancel();
            })
            .await;
        stop_sockets.cancel();
        sockets.close();
        sockets.wait().await;
        #[cfg(feature = "redis")]
        if let Some(redis) = redis {
            redis.await.map_err(io::Error::other)?;
        }
        #[cfg(feature = "redis")]
        if let Some(presence) = presence {
            presence.await.map_err(io::Error::other)?;
        }
        result
    }
}

impl ServerState {
    #[cfg(feature = "redis")]
    fn close_presence(&self) {
        for app in self.ids.values() {
            app.broker.close_presence();
        }
    }

    #[cfg(feature = "redis")]
    async fn refresh_presence(&self, publisher: Publisher, stop: CancellationToken) {
        let mut tick = time::interval(PRESENCE_SWEEP);
        tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        loop {
            let refresh = async {
                tick.tick().await;
                let channels = self.ids.iter().flat_map(|(id, app)| {
                    app.broker
                        .presence_connections()
                        .into_iter()
                        .map(move |(channel, sockets)| (id, app, channel, sockets))
                });
                stream::iter(channels)
                    .for_each_concurrent(16, |(id, app, channel, sockets)| {
                        let publisher = &publisher;
                        async move {
                            let stale = publisher
                                .refresh(id, &channel, &sockets)
                                .await
                                .unwrap_or_else(|_| sockets.keys().cloned().collect());
                            for socket in stale {
                                if let Some(join) = sockets.get(&socket) {
                                    app.broker.close_stale_presence(&channel, &socket, join);
                                }
                            }
                        }
                    })
                    .await;
            };
            tokio::select! {
                biased;
                () = stop.cancelled() => break,
                () = refresh => {}
            }
        }
    }

    #[cfg(feature = "redis")]
    fn deliver_cluster(&self, message: ScalingMessage) {
        let delivery = match message {
            ScalingMessage::Event(delivery) => return self.deliver(delivery),
            ScalingMessage::Presence(delivery) => delivery,
            ScalingMessage::Metrics(_) => return,
            ScalingMessage::Terminate {
                app_id,
                terminate_user,
            } => {
                if let Some(app) = self.ids.get(&app_id) {
                    app.broker.terminate_user(&terminate_user);
                }
                return;
            }
        };
        let (Some(app), Some(channel)) = (
            self.ids.get(&delivery.app_id),
            delivery.frame.channel.as_deref(),
        ) else {
            return;
        };
        if let Some(recipient) = &delivery.recipient {
            if let Some(join) = delivery.join.as_deref() {
                app.broker
                    .presence_subscribed(recipient, channel, join, &delivery.frame);
            }
        } else {
            app.broker
                .broadcast(channel, &delivery.frame, delivery.excluded.as_deref());
        }
    }

    fn deliver(&self, delivery: Delivery) {
        let Some(app) = self.ids.get(&delivery.app_id) else {
            return;
        };
        for channel in delivery.channels {
            let mut frame =
                Frame::from_value(&delivery.event, delivery.data.clone(), Some(&channel));
            frame.user_id.clone_from(&delivery.user_id);
            app.broker
                .broadcast_event(&channel, &frame, delivery.excluded.as_deref());
        }
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

async fn upgrade(
    State(state): State<Arc<ServerState>>,
    Path(key): Path<String>,
    headers: HeaderMap,
    websocket: WebSocketUpgrade,
) -> Response {
    let app = state.keys.get(&key).cloned();
    let size = app
        .as_ref()
        .map_or(1024, |app| app.configuration.max_message_size);
    let allowed = app
        .as_ref()
        .is_some_and(|app| origin_allowed(&app.configuration, &headers));
    let active = state.sockets.token();
    websocket
        .read_buffer_size(4096)
        .write_buffer_size(4096)
        .max_message_size(size)
        .max_frame_size(size)
        .on_upgrade(move |socket| async move {
            let _active = active;
            match app {
                Some(app) => session(socket, app, allowed, &state).await,
                None => refuse(socket, error(4001, "Application does not exist")).await,
            }
        })
}

async fn refuse(mut socket: WebSocket, reason: Frame) {
    send_frame(&mut socket, reason).await;
    let _ = time::timeout(SEND_TIMEOUT, socket.send(Message::Close(None))).await;
}

fn origin_allowed(application: &Application, headers: &HeaderMap) -> bool {
    if application
        .allowed_origins
        .iter()
        .any(|origin| origin == "*")
    {
        return true;
    }
    let Some(origin) = headers
        .get(ORIGIN)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| url::Url::parse(value).ok())
    else {
        return false;
    };
    let Some(host) = origin.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    application
        .allowed_origins
        .iter()
        .any(|pattern| matches_host(&pattern.to_ascii_lowercase(), &host))
}

fn matches_host(pattern: &str, host: &str) -> bool {
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return pattern == host;
    };
    let Some(mut remaining) = host.strip_prefix(prefix) else {
        return false;
    };
    let mut parts = rest.split('*');
    let suffix = parts.next_back().unwrap_or_default();
    for part in parts {
        let Some((_, tail)) = remaining.split_once(part) else {
            return false;
        };
        remaining = tail;
    }
    remaining.ends_with(suffix)
}

enum Closing {
    Server,
    Client,
    Gone,
}

async fn session(mut websocket: WebSocket, app: Arc<App>, allowed: bool, state: &ServerState) {
    if !allowed {
        refuse(websocket, error(4009, "Origin not allowed")).await;
        return;
    }
    let socket = format!("{}.{}", fastrand::u32(..), fastrand::u32(..));
    #[cfg(feature = "redis")]
    let publisher = state.publisher.as_ref();
    let disconnected = state.shutdown.child_token();
    let (send, mut receive) = mpsc::channel(64);
    if !app.broker.connect(
        socket.clone(),
        send,
        disconnected.clone(),
        app.configuration.max_connections,
    ) {
        refuse(
            websocket,
            error(4004, "Application is over connection quota"),
        )
        .await;
        return;
    }

    state.debug.record(|| format!("connected socket={socket}"));
    let hello = handshake(&app, &socket);
    if send_frame(&mut websocket, hello).await {
        let mut channels = HashSet::new();
        let mut rate = app.rate_limit.map(|limit| Window {
            limit,
            started: Instant::now(),
            attempts: 0,
        });
        let mut deadline = Instant::now() + app.configuration.ping_interval;
        let mut waiting = false;
        let mut control_frames = false;
        let check = time::sleep_until(deadline);
        tokio::pin!(check);
        let closing = loop {
            let outgoing = tokio::select! {
                () = disconnected.cancelled() => break Closing::Server,
                () = &mut check => {
                    if Instant::now() < deadline {
                        check.as_mut().reset(deadline);
                        continue;
                    }
                    if waiting {
                        if !send_frame(&mut websocket, error(4201, "Pong reply not received in time")).await {
                            break Closing::Gone;
                        }
                        break Closing::Server;
                    }
                    waiting = true;
                    deadline = Instant::now() + app.configuration.ping_interval;
                    check.as_mut().reset(deadline);
                    if control_frames {
                        let ping = websocket.send(Message::Ping(Default::default()));
                        if !matches!(time::timeout(SEND_TIMEOUT, ping).await, Ok(Ok(()))) {
                            break Closing::Gone;
                        }
                        continue;
                    }
                    Some(Frame::new("pusher:ping", "{}".into(), None))
                }
                incoming = websocket.recv() => {
                    let Some(Ok(message)) = incoming else { break Closing::Gone };
                    waiting = false;
                    deadline = Instant::now() + app.configuration.ping_interval;
                    let bytes: &[u8] = match &message {
                        Message::Text(text) => text.as_bytes(),
                        Message::Binary(bytes) => bytes.as_ref(),
                        Message::Close(_) => break Closing::Client,
                        Message::Ping(_) | Message::Pong(_) => {
                            control_frames = true;
                            continue;
                        }
                    };
                    if let Some(window) = &mut rate
                        && !window.allows(Instant::now())
                    {
                        let frame = error(4301, "Rate limit exceeded");
                        if window.limit.terminate {
                            if !send_frame(&mut websocket, frame).await {
                                break Closing::Gone;
                            }
                            break Closing::Server;
                        }
                        Some(frame)
                    } else {
                        tokio::select! {
                            biased;
                            () = disconnected.cancelled() => break Closing::Server,
                            frame = client_message(&app, &socket, bytes, #[cfg(feature="redis")] publisher, &state.debug, &mut channels) => frame,
                        }
                    }
                }
                outgoing = receive.recv() => {
                    let Some(outgoing) = outgoing else { break Closing::Server };
                    if !send_batch(&mut websocket, outgoing, &mut receive, state, &socket).await {
                        break Closing::Gone;
                    }
                    continue;
                }
            };
            if let Some(frame) = outgoing {
                log_frame(&state.debug, &socket, &frame);
                if !send_frame(&mut websocket, frame).await {
                    break Closing::Gone;
                }
            }
        };
        receive.close();
        match closing {
            Closing::Server => {
                // 只排空关闭前已经入队的消息，写入失败时不再尝试发送关闭帧。
                let mut writable = true;
                while let Ok(frame) = receive.try_recv() {
                    if !send_batch(&mut websocket, frame, &mut receive, state, &socket).await {
                        writable = false;
                        break;
                    }
                }
                if writable {
                    let _ = time::timeout(SEND_TIMEOUT, websocket.send(Message::Close(None))).await;
                }
            }
            Closing::Client => {
                // WebSocket 库已自动排入关闭回复。
                let _ = time::timeout(SEND_TIMEOUT, websocket.flush()).await;
            }
            Closing::Gone => {}
        }
    }
    let distributed = app.broker.remove_connection(&socket);
    #[cfg(not(feature = "redis"))]
    drop(distributed);
    state
        .debug
        .record(|| format!("disconnected socket={socket}"));
    #[cfg(feature = "redis")]
    if let Some(publisher) = publisher {
        let id = &app.configuration.id;
        let socket = &socket;
        stream::iter(distributed)
            .for_each_concurrent(16, |(channel, join)| async move {
                publisher.leave(id, &channel, socket, &join).await;
            })
            .await;
    }
}

fn handshake(app: &App, socket: &str) -> Frame {
    Frame::new(
        "pusher:connection_established",
        json!({
            "socket_id": socket,
            "activity_timeout": app.configuration.activity_timeout.as_secs(),
        })
        .to_string(),
        None,
    )
}

fn log_frame(debug: &ActivityLog, socket: &str, frame: &Frame) {
    debug.record(|| {
        let channel = frame.channel.as_deref().map(debug_channel);
        format!(
            "sending socket={socket} event={:?} channel={channel:?}",
            frame.event
        )
    });
}

async fn send_batch(
    websocket: &mut WebSocket,
    first: Frame,
    receive: &mut mpsc::Receiver<Frame>,
    state: &ServerState,
    socket: &str,
) -> bool {
    // 仅合并当前已就绪的帧；整批共享写入超时，不等待凑满。
    let write = async {
        let queued = std::iter::from_fn(|| receive.try_recv().ok());
        for frame in std::iter::once(first).chain(queued).take(WRITE_BATCH) {
            log_frame(&state.debug, socket, &frame);
            let Ok(text) = serde_json::to_string(&frame) else {
                return false;
            };
            if websocket.feed(Message::Text(text.into())).await.is_err() {
                return false;
            }
        }
        websocket.flush().await.is_ok()
    };
    state.writers.write(write).await
}

async fn send_frame(websocket: &mut WebSocket, frame: Frame) -> bool {
    let Ok(text) = serde_json::to_string(&frame) else {
        return false;
    };
    matches!(
        time::timeout(SEND_TIMEOUT, websocket.send(Message::Text(text.into()))).await,
        Ok(Ok(()))
    )
}

#[derive(Deserialize)]
struct ClientMessage {
    event: String,
    channel: Option<String>,
    #[serde(default)]
    data: Value,
}

#[derive(Deserialize)]
struct Subscription {
    channel: String,
    auth: Option<String>,
    channel_data: Option<String>,
}

async fn client_message(
    app: &App,
    socket: &str,
    input: &[u8],
    #[cfg(feature = "redis")] publisher: Option<&Publisher>,
    debug: &ActivityLog,
    channels: &mut HashSet<String>,
) -> Option<Frame> {
    let Ok(mut message) = serde_json::from_slice::<ClientMessage>(input) else {
        return Some(error(4200, "Invalid message format"));
    };
    if let Value::String(encoded) = &message.data
        && let Ok(decoded) = serde_json::from_str(encoded)
    {
        message.data = decoded;
    }
    if message.event.starts_with("pusher:") {
        if !message.data.is_null() && !message.data.is_object() {
            return Some(error(4200, "Invalid message format"));
        }
    } else if message.channel.is_none()
        || !matches!(
            &message.data,
            Value::Null | Value::Object(_) | Value::Array(_)
        )
    {
        return Some(error(4200, "Invalid message format"));
    }
    debug.record(|| format!("received socket={socket} event={:?}", message.event));
    match message.event.as_str() {
        "pusher:ping" => Some(Frame::new("pusher:pong", "{}".into(), None)),
        "pusher:pong" => None,
        "pusher:connection_established" => Some(handshake(app, socket)),
        "pusher:signin" => Some(user_sign_in(app, socket, message.data)),
        "pusher:subscribe" | "pusher:unsubscribe" => {
            let Ok(subscription) = serde_json::from_value::<Subscription>(message.data) else {
                return Some(error(4200, "Invalid message format"));
            };
            if message.event == "pusher:unsubscribe" {
                if channels.remove(&subscription.channel) {
                    debug.record(|| {
                        format!(
                            "unsubscribed socket={socket} channel={:?}",
                            debug_channel(&subscription.channel)
                        )
                    });
                }
                let removed = app
                    .broker
                    .remove_subscription(socket, &subscription.channel);
                #[cfg(not(feature = "redis"))]
                drop(removed);
                #[cfg(feature = "redis")]
                if let Some(join) = removed
                    && let Some(publisher) = publisher
                {
                    publisher
                        .leave(&app.configuration.id, &subscription.channel, socket, &join)
                        .await;
                }
                None
            } else {
                let name = subscription.channel.clone();
                let full = channels.len() >= app.max_channels && !channels.contains(&name);
                match subscribe(
                    app,
                    socket,
                    subscription,
                    #[cfg(feature = "redis")]
                    publisher,
                    full,
                )
                .await
                {
                    Ok(()) => {
                        debug.record(|| {
                            format!(
                                "subscribed socket={socket} channel={:?}",
                                debug_channel(&name)
                            )
                        });
                        channels.insert(name);
                        None
                    }
                    Err(frame) => Some(*frame),
                }
            }
        }
        event if event.starts_with("client-") => client_event(
            app,
            socket,
            event,
            message.channel,
            message.data,
            #[cfg(feature = "redis")]
            publisher,
        )
        .await
        .err()
        .map(|frame| *frame),
        event if event.starts_with("pusher:") => Some(error(4200, "Invalid message format")),
        _ => None,
    }
}

#[derive(Deserialize)]
struct UserSignIn {
    auth: String,
    user_data: String,
}

#[derive(Deserialize)]
struct UserIdentity {
    id: String,
}

fn user_sign_in(app: &App, socket: &str, data: Value) -> Frame {
    if !data.is_object() {
        return error(4200, "Invalid sign-in message");
    }
    let Ok(request) = serde_json::from_value::<UserSignIn>(data) else {
        return error(4200, "Invalid sign-in message");
    };
    let authenticated = request
        .auth
        .split_once(':')
        .is_some_and(|(key, signature)| {
            key == app.configuration.key
                && signatures::verify_user(
                    app.configuration.secret.as_bytes(),
                    socket,
                    &request.user_data,
                    signature,
                )
        });
    if !authenticated {
        return error(4009, "Connection is unauthorized");
    }
    let Some(identity) = request
        .user_data
        .trim_start()
        .starts_with('{')
        .then(|| serde_json::from_str::<UserIdentity>(&request.user_data).ok())
        .flatten()
    else {
        return error(4200, "Invalid sign-in user data");
    };
    if identity.id.is_empty() {
        return error(4200, "Invalid sign-in user data");
    }
    if !app.broker.sign_in(socket, identity.id) {
        return error(4009, "Connection is unauthorized");
    }
    Frame::new(
        "pusher:signin_success",
        json!({"user_data": request.user_data}).to_string(),
        None,
    )
}

fn subscription_error(channel: &str, kind: &str, message: &str) -> Frame {
    Frame::new(
        "pusher:subscription_error",
        json!({"type": kind, "error": message, "status": 4300}).to_string(),
        Some(channel),
    )
}

async fn subscribe(
    app: &App,
    socket: &str,
    subscription: Subscription,
    #[cfg(feature = "redis")] publisher: Option<&Publisher>,
    full: bool,
) -> Result<(), Box<Frame>> {
    let channel = subscription.channel.as_str();
    if channel.chars().nth(164).is_some() {
        return Err(Box::new(subscription_error(
            channel,
            "InvalidChannelName",
            "Channel name is too long",
        )));
    }
    let data = subscription.channel_data.as_deref();
    if channel.starts_with("private-") || channel.starts_with("presence-") {
        let authenticated = subscription
            .auth
            .as_deref()
            .and_then(|auth| auth.split_once(':'))
            .is_some_and(|(key, signature)| {
                key == app.configuration.key
                    && signatures::verify_channel(
                        app.configuration.secret.as_bytes(),
                        socket,
                        channel,
                        data,
                        signature,
                    )
            });
        if !authenticated {
            return Err(Box::new(error(4009, "Connection is unauthorized")));
        }
    }
    if full {
        return Err(Box::new(subscription_error(
            channel,
            "LimitReached",
            "Connection is over channel quota",
        )));
    }
    let member = if channel.starts_with("presence-") {
        let member = data
            .and_then(|data| serde_json::from_str::<Member>(data).ok())
            .ok_or_else(|| error(4200, "Invalid presence member"))?;
        #[cfg(feature = "redis")]
        if let Some(publisher) = publisher {
            let join = app
                .broker
                .begin_presence(socket, channel, member.clone())
                .map_err(|_| error(4200, "Invalid channel subscription"))?;
            if publisher
                .join(&app.configuration.id, channel, socket, &member, &join)
                .await
                .is_err()
            {
                if let Some(join) = app.broker.remove_subscription(socket, channel) {
                    publisher
                        .leave(&app.configuration.id, channel, socket, &join)
                        .await;
                }
                return Err(Box::new(error(4200, "Presence scaling is unavailable")));
            }
            return Ok(());
        }
        Some(member)
    } else {
        None
    };
    app.broker
        .subscribe(socket, channel, member)
        .map_err(|_| {
            if user_channel_id(channel).is_some() {
                error(4009, "Connection is unauthorized")
            } else {
                error(4200, "Invalid channel subscription")
            }
        })
        .map_err(Box::new)
}

async fn client_event(
    app: &App,
    socket: &str,
    event: &str,
    channel: Option<String>,
    data: Value,
    #[cfg(feature = "redis")] publisher: Option<&Publisher>,
) -> Result<(), Box<Frame>> {
    let channel = channel.ok_or_else(|| error(4200, "Invalid message format"))?;
    let members_only = match app.configuration.client_events {
        ClientEvents::Disabled => {
            return Err(Box::new(error(
                4301,
                "The app does not have client messaging enabled.",
            )));
        }
        ClientEvents::Members => true,
        ClientEvents::All => false,
    };
    let Some(frame) = app
        .broker
        .client_frame(socket, &channel, event, data, members_only)
    else {
        return Err(Box::new(error(
            4009,
            "The client is not a member of the specified channel.",
        )));
    };
    #[cfg(feature = "redis")]
    if let Some(publisher) = publisher {
        publisher
            .publish(&Delivery {
                app_id: app.configuration.id.clone(),
                channels: vec![channel],
                event: frame.event,
                data: frame.data,
                excluded: Some(socket.to_owned()),
                user_id: frame.user_id,
            })
            .await
            .map_err(|_| error(4200, "Event scaling is unavailable"))?;
        return Ok(());
    }
    app.broker.broadcast_event(&channel, &frame, Some(socket));
    Ok(())
}

fn error(code: u16, message: &str) -> Frame {
    Frame::new(
        "pusher:error",
        json!({"code": code, "message": message}).to_string(),
        None,
    )
}

fn debug_channel(channel: &str) -> &str {
    if user_channel_id(channel).is_some() {
        "#server-to-user-[redacted]"
    } else {
        channel
    }
}
