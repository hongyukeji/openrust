use std::{
    borrow::Cow,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio_util::task::task_tracker::TaskTrackerToken;

use crate::{
    contracts::queue::{ClearableQueue, Job, Queue as Contract, QueueMetrics},
    foundation::background::BackgroundTasks,
    redis::connections::Connection,
};

use super::{
    Delay, JobContext, Payload, Queue, QueueError, QueueFuture, QueueManager, QueueResult, backend,
    events::{JobQueued, JobSnapshot, RedisJobQueueing, RedisJobReserved, RedisJobsMigrated},
    job_popper::{complete_claim, may_resume_reservation, reservation_stopped},
    jobs::{Reservation, ReservedJob},
    new_id, queue_name,
};

const CLOCK: &str = r"
local t = redis.call('TIME')
local now = t[1] * 1000 + math.floor(t[2] / 1000)
local function relative_deadline(millis, nanos)
    if millis == 0 and nanos == 0 then return now end
    return now + millis + math.ceil(((t[2] % 1000) * 1000 + nanos) / 1000000)
end
local function deadline(millis, nanos)
    if nanos < 0 then return millis end
    return relative_deadline(millis, nanos)
end
";
const ENQUEUE: &str = r"
local available = deadline(tonumber(ARGV[2]), tonumber(ARGV[3]))
if available <= now then
    redis.call('RPUSH', KEYS[1], ARGV[1])
    redis.call('RPUSH', KEYS[3], 1)
else
    redis.call('ZADD', KEYS[2], available, ARGV[1])
end
return 1
";

const ENQUEUE_BULK: &str = r"
for _, job in ipairs(ARGV) do
    redis.call('RPUSH', KEYS[1], job)
    redis.call('RPUSH', KEYS[2], 1)
end
return #ARGV
";

const MIGRATE: &str = r"
local function move_due(source, ready, notify)
    local jobs = redis.call('ZRANGEBYSCORE', source, '-inf', now, 'LIMIT', 0, 1000)
    for _, job in ipairs(jobs) do
        redis.call('RPUSH', ready, job)
        redis.call('RPUSH', notify, 1)
        redis.call('ZREM', source, job)
    end
    return jobs
end
";
const RESERVE: &str = r"
local raw = redis.call('LINDEX', KEYS[1], 0)
if not raw then return false end
local job = cjson.decode(raw)
job.attempts = job.attempts + 1
local reserved = cjson.encode(job)
redis.call('ZADD', KEYS[2], relative_deadline(tonumber(ARGV[1]), 0), reserved)
redis.call('LPOP', KEYS[1])
if ARGV[2] == '0' then redis.call('LPOP', KEYS[3]) end
return reserved
";

const RESTORE_NOTIFICATION: &str = r"
if redis.call('LLEN', KEYS[1]) > redis.call('LLEN', KEYS[2]) then
    redis.call('RPUSH', KEYS[2], 1)
end
";

// The exact serialized reservation includes its attempt number, fencing stale workers.
const ACK: &str = r"
local expires = redis.call('ZSCORE', KEYS[1], ARGV[1])
if not expires or tonumber(expires) <= now then return 0 end
return redis.call('ZREM', KEYS[1], ARGV[1])
";

const RELEASE: &str = r"
local expires = redis.call('ZSCORE', KEYS[1], ARGV[1])
if not expires or tonumber(expires) <= now then return 0 end
redis.call('ZADD', KEYS[2], deadline(tonumber(ARGV[2]), tonumber(ARGV[3])), ARGV[1])
return redis.call('ZREM', KEYS[1], ARGV[1])
";

// 精确匹配尚未过期的保留项。未运行的任务回到队头并恢复领取前的尝试次数。
const RESTORE_UNSTARTED: &str = r"
local expires = redis.call('ZSCORE', KEYS[1], ARGV[1])
if not expires or tonumber(expires) <= now then return 0 end
local job = cjson.decode(ARGV[1])
job.attempts = job.attempts - 1
redis.call('RPUSH', KEYS[3], 1)
redis.call('LPUSH', KEYS[2], cjson.encode(job))
return redis.call('ZREM', KEYS[1], ARGV[1])
";

const CHAIN_ENQUEUE: &str = r"
local available = deadline(tonumber(ARGV[3]), tonumber(ARGV[4]))
local function check_type(key, expected)
    local kind = redis.call('TYPE', key).ok
    return kind == 'none' or kind == expected
end
if available <= now then
    if not check_type(KEYS[2], 'list') or not check_type(KEYS[4], 'list') then
        return redis.error_reply('Invalid chain queue key type')
    end
    redis.call('RPUSH', KEYS[2], ARGV[2])
    redis.call('RPUSH', KEYS[4], 1)
else
    if not check_type(KEYS[3], 'zset') then
        return redis.error_reply('Invalid delayed queue key type')
    end
    redis.call('ZADD', KEYS[3], available, ARGV[2])
end
";

const ADVANCE_CHAIN_START: &str = r"
local expires = redis.call('ZSCORE', KEYS[1], ARGV[1])
if not expires or tonumber(expires) <= now then return 0 end
";
const ADVANCE_CHAIN_END: &str = "return redis.call('ZREM', KEYS[1], ARGV[1])";

const SIZE: &str = r"
return redis.call('LLEN', KEYS[1]) + redis.call('ZCARD', KEYS[2]) + redis.call('ZCARD', KEYS[3])
";

const CLEAR: &str = r"
local count = redis.call('LLEN', KEYS[1]) + redis.call('ZCARD', KEYS[2]) + redis.call('ZCARD', KEYS[3])
redis.call('DEL', KEYS[1], KEYS[2], KEYS[3], KEYS[4])
return count
";

const METRICS: &str = r"
local due = redis.call('ZCOUNT', KEYS[2], '-inf', now)
local lapsed = redis.call('ZCOUNT', KEYS[3], '-inf', now)
return {
    redis.call('LLEN', KEYS[1]) + due + lapsed,
    redis.call('ZCARD', KEYS[2]) - due,
    redis.call('ZCARD', KEYS[3]) - lapsed,
    redis.call('LINDEX', KEYS[1], 0)
}
";

#[derive(Serialize, Deserialize)]
struct RedisJob {
    id: String,
    // Lua changes reservation metadata without rounding JSON numbers inside the payload.
    payload: String,
    attempts: u32,
    #[serde(default)]
    created_at: Option<u64>,
}

/// Stores and reserves jobs using a Redis connection.
pub struct RedisQueue {
    pub(super) name: String,
    pub(super) queue: String,
    pub(super) retry_after: i64,
    pub(super) block_for: Option<Duration>,
    pub(super) connection: Arc<Connection>,
    pub(super) registry: Arc<Queue>,
}

impl RedisQueue {
    /// 单节点停机核对使用实际键前缀，涵盖所有队列名称。
    pub(crate) async fn has_persisted_jobs(connection: &Connection) -> QueueResult<bool> {
        if connection.is_cluster() {
            return Err(QueueError::InvalidConfiguration);
        }
        let role = connection.command("ROLE", &[]).await.map_err(backend)?;
        let ::redis::Value::Array(fields) = role else {
            return Err(QueueError::InvalidConfiguration);
        };
        if !matches!(fields.first(), Some(::redis::Value::BulkString(role)) if role == b"master") {
            return Err(QueueError::InvalidConfiguration);
        }
        let prefix = connection.key("queues:");
        let mut pattern = String::new();
        for character in prefix.chars() {
            if matches!(character, '*' | '?' | '[' | ']' | '\\') {
                pattern.push('\\');
            }
            pattern.push(character);
        }
        pattern.push('*');
        let mut cursor = 0_u64;
        loop {
            let (next, keys): (u64, Vec<Vec<u8>>) = connection
                .query(
                    ::redis::cmd("SCAN")
                        .arg(cursor)
                        .arg("MATCH")
                        .arg(&pattern)
                        .arg("COUNT")
                        .arg(256),
                )
                .await
                .map_err(backend)?;
            if keys
                .iter()
                .any(|key| key.starts_with(prefix.as_bytes()) && !key.ends_with(b":notify"))
            {
                return Ok(true);
            }
            if next == 0 {
                return Ok(false);
            }
            cursor = next;
        }
    }

    pub(super) fn queue_name<'a>(&'a self, selected: Option<&'a str>) -> QueueResult<&'a str> {
        let queue = selected.unwrap_or(&self.queue);
        Self::validate_queue_name(queue)?;
        Ok(queue)
    }

    /// 验证原生 Redis 队列名称及传输内部的保留后缀。
    pub fn validate_queue_name(name: &str) -> QueueResult<()> {
        queue_name(Some(name), "")?;
        if [":delayed", ":reserved", ":notify"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        {
            return Err(QueueError::InvalidConfiguration);
        }
        Ok(())
    }

    fn keys(&self, queue: &str) -> [String; 3] {
        let mut ready = self.connection.key(&format!("queues:{queue}"));
        if self.connection.is_cluster() && !Connection::has_hash_tag(&ready) {
            ready = self.connection.key(&format!("queues:{{{queue}}}"));
        }
        let delayed = format!("{ready}:delayed");
        let reserved = format!("{ready}:reserved");
        [ready, delayed, reserved]
    }

    async fn enqueue(
        &self,
        delay: Delay,
        payload: &Payload,
        queue: Option<&str>,
    ) -> QueueResult<Option<String>> {
        let queue = self.queue_name(queue)?;
        let [ready, delayed, _] = self.keys(queue);
        let notify = format!("{ready}:notify");
        let manager = self.registry.manager()?;
        let dispatched = payload.for_dispatch();
        let payload = dispatched.as_ref();
        let payload = manager.prepare_redis_payload(payload).await?;
        let job = RedisJob {
            id: new_id()?,
            payload: payload.encode()?,
            attempts: 0,
            created_at: Some(created_at()),
        };
        let raw = serde_json::to_string(&job).map_err(|_| QueueError::InvalidPayload)?;
        let mut command = script(ENQUEUE, &[&ready, &delayed, &notify]);
        command.arg(raw);
        add_delay(&mut command, delay)?;
        if manager.observes_worker_event(RedisJobQueueing::NAME)? {
            manager
                .emit_control_event(RedisJobQueueing {
                    connection_name: self.name.clone(),
                    queue: queue.into(),
                    id: job.id.clone(),
                    job: payload.as_ref().clone(),
                })
                .await?;
        }
        self.connection
            .query::<u32>(&command)
            .await
            .map_err(backend)?;
        if manager.observes_worker_event(JobQueued::NAME)? {
            manager
                .emit_control_event(JobQueued {
                    connection_name: self.name.clone(),
                    queue: queue.into(),
                    id: job.id.clone(),
                    job: payload.into_owned(),
                })
                .await?;
        }
        Ok(Some(job.id))
    }

    async fn reserve(&self, queue: &str, notified: bool) -> QueueResult<Option<Box<dyn Job>>> {
        let lease = self
            .retry_after
            .checked_mul(1000)
            .ok_or(QueueError::InvalidConfiguration)?;
        let keys = self.keys(queue);
        let [ready, delayed, reserved] = &keys;
        let notify = format!("{ready}:notify");
        let manager = self.registry.manager().ok();
        let mut command = if let Some(manager) = manager.as_ref().filter(|manager| {
            matches!(
                manager.observes_worker_event(RedisJobsMigrated::NAME),
                Ok(true)
            )
        }) {
            for source in [delayed, reserved] {
                self.migrate(manager, queue, source, ready, &notify).await?;
            }
            script(RESERVE, &[ready, reserved, &notify])
        } else {
            script(
                &format!(
                    "{MIGRATE}move_due(KEYS[4], KEYS[1], KEYS[3])\nmove_due(KEYS[2], KEYS[1], KEYS[3])\n{RESERVE}"
                ),
                &[ready, reserved, &notify, delayed],
            )
        };
        if reservation_stopped() {
            if notified {
                self.restore_notification(ready, &notify).await?;
            }
            return Ok(None);
        }
        command.arg(lease).arg(u8::from(notified));
        complete_claim(self.finish_reservation(queue, keys, notify, command, manager, notified))
            .await
    }

    async fn finish_reservation(
        &self,
        queue: &str,
        [ready, delayed, reserved]: [String; 3],
        notify: String,
        command: ::redis::Cmd,
        manager: Option<Arc<QueueManager>>,
        notified: bool,
    ) -> QueueResult<Option<Box<dyn Job>>> {
        let background = if let Some(tasks) = self.registry.background_tasks() {
            let Some(token) = tasks.admit(true) else {
                if notified {
                    self.restore_notification(&ready, &notify).await?;
                }
                return Ok(None);
            };
            Some((tasks, token))
        } else {
            None
        };
        let connection = self.connection.clone();
        let restore = script(RESTORE_UNSTARTED, &[&reserved, &ready, &notify]);
        // Redis 可能在调用方取消等待之后才返回已领取的任务。
        let Some(mut claim) = tokio::spawn(async move {
            let raw: Option<String> = if let Some((tasks, _)) = &background {
                tokio::select! {
                    () = tasks.cancelled() => return Ok(None),
                    result = connection.query(&command) => result,
                }
            } else {
                connection.query(&command).await
            }
            .map_err(backend)?;
            Ok::<_, QueueError>(raw.map(|raw| RedisClaim {
                connection,
                restore,
                raw: Some(raw),
                runtime: tokio::runtime::Handle::current(),
                background,
            }))
        })
        .await
        .map_err(backend)??
        else {
            return Ok(None);
        };
        // 领取请求与所有权检查可走不同连接。只在复核通过后把保留交给 Worker。
        let allowed = may_resume_reservation().await;
        if !matches!(allowed, Ok(true)) {
            claim.restore().await?;
            allowed?;
            return Ok(None);
        }
        let decoded =
            serde_json::from_str::<RedisJob>(claim.raw.as_deref().expect("领取结果含载荷"))
                .map_err(|_| QueueError::InvalidPayload)
                .and_then(|job| Payload::decode(&job.payload).map(|payload| (job, payload)));
        let (job, payload) = match decoded {
            Ok(decoded) => decoded,
            Err(error) => {
                claim.raw.take();
                return Err(error);
            }
        };
        let reserved_at = tokio::time::Instant::now();
        if let Some(manager) = manager
            && matches!(
                manager.observes_worker_event(RedisJobReserved::NAME),
                Ok(true)
            )
        {
            manager
                .observe_confirmed_event(RedisJobReserved {
                    connection_name: self.name.clone(),
                    job: JobSnapshot {
                        id: job.id.clone(),
                        queue: queue.into(),
                        attempts: job.attempts,
                        payload: payload.clone(),
                    },
                })
                .await;
        }
        let storage = RedisReservation {
            connection: self.connection.clone(),
            registry: self.registry.clone(),
            connection_name: self.name.clone(),
            queue: queue.into(),
            ready,
            delayed,
            reserved,
            raw: claim.raw.take().expect("领取结果含载荷"),
            reserved_at,
        };
        let reservation = ReservedJob {
            registry: self.registry.clone(),
            storage: Box::new(storage),
            id: job.id,
            context: JobContext {
                connection: self.name.clone(),
                queue: queue.into(),
                attempts: job.attempts,
                transaction: None,
                ..JobContext::default()
            },
            payload,
            deleted: false,
            released: false,
            failed: false,
        };
        Ok(Some(Box::new(reservation)))
    }

    async fn restore_notification(&self, ready: &str, notify: &str) -> QueueResult<()> {
        let command = script(RESTORE_NOTIFICATION, &[ready, notify]);
        self.connection.query::<()>(&command).await.map_err(backend)
    }

    async fn migrate(
        &self,
        manager: &QueueManager,
        queue: &str,
        source: &str,
        ready: &str,
        notify: &str,
    ) -> QueueResult<()> {
        let command = script(
            &format!("{MIGRATE}return move_due(KEYS[1], KEYS[2], KEYS[3])"),
            &[source, ready, notify],
        );
        let raw: Vec<String> = self.connection.query(&command).await.map_err(backend)?;
        let mut jobs = Vec::with_capacity(raw.len());
        for raw in raw {
            let job = serde_json::from_str::<RedisJob>(&raw)
                .map_err(|_| QueueError::InvalidPayload)
                .and_then(|job| {
                    Ok(JobSnapshot {
                        id: job.id,
                        queue: queue.into(),
                        attempts: job.attempts,
                        payload: Payload::decode(&job.payload)?,
                    })
                });
            match job {
                Ok(job) => jobs.push(job),
                Err(error) => manager.report_confirmed_event_error(&error).await,
            }
        }
        manager
            .observe_confirmed_event(RedisJobsMigrated {
                connection_name: self.name.clone(),
                queue: queue.into(),
                jobs,
            })
            .await;
        Ok(())
    }
    async fn pop_waiting(
        &self,
        queue: &str,
        wait: Option<Duration>,
    ) -> QueueResult<Option<Box<dyn Job>>> {
        let started = tokio::time::Instant::now();
        let first = self.reserve(queue, false).await?;
        let Some(duration) = self.block_for.filter(|_| first.is_none()) else {
            return Ok(first);
        };
        let configured = (!duration.is_zero()).then_some(duration);
        let limit = match (configured, wait) {
            (Some(configured), Some(wait)) => Some(configured.min(wait)),
            (configured, wait) => configured.or(wait),
        };
        let deadline = limit.and_then(|limit| started.checked_add(limit));
        if deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline) {
            return Ok(None);
        }
        let [ready, _, _] = self.keys(queue);
        let notify = format!("{ready}:notify");
        // A dedicated connection keeps BLPOP from stalling unrelated Redis commands.
        let mut connection = self
            .connection
            .blocking_transport()
            .await
            .map_err(backend)?;
        loop {
            let remaining = deadline
                .map(|deadline| deadline.saturating_duration_since(tokio::time::Instant::now()));
            if reservation_stopped() || remaining.is_some_and(|remaining| remaining.is_zero()) {
                return Ok(None);
            }
            let slice = remaining
                .unwrap_or(Duration::from_secs(1))
                .min(Duration::from_secs(1))
                .max(Duration::from_millis(1));
            // Bounded waits allow delayed jobs and expired reservations to be promoted.
            let mut command = ::redis::cmd("BLPOP");
            command.arg(&notify).arg(slice.as_secs_f64());
            // 等到本轮短轮询返回，才能确认 Redis 是否已经移除了通知。
            let (allowed, job) = complete_claim(async {
                let notification: Option<(String, String)> = tokio::time::timeout(
                    slice + Duration::from_secs(2),
                    connection.query(&command),
                )
                .await
                .map_err(backend)?
                .map_err(backend)?;
                let notified = notification.is_some();
                let allowed = if reservation_stopped() {
                    Ok(false)
                } else {
                    may_resume_reservation().await
                };
                if !matches!(allowed, Ok(true)) {
                    if notified {
                        self.restore_notification(&ready, &notify).await?;
                    }
                    return allowed.map(|allowed| (allowed, None));
                }
                Ok((true, self.reserve(queue, notified).await?))
            })
            .await?;
            if !allowed {
                return Ok(None);
            }
            if let Some(job) = job {
                return Ok(Some(job));
            }
        }
    }
}

impl ClearableQueue for RedisQueue {
    fn clear<'a>(&'a self, queue: &'a str) -> QueueFuture<'a, QueueResult<u64>> {
        Box::pin(async move {
            let [ready, delayed, reserved] = self.keys(self.queue_name(Some(queue))?);
            let notify = format!("{ready}:notify");
            let command = script(CLEAR, &[&ready, &delayed, &reserved, &notify]);
            self.connection.query(&command).await.map_err(backend)
        })
    }
}

impl Contract for RedisQueue {
    fn clearable(&self) -> Option<&dyn ClearableQueue> {
        Some(self)
    }

    fn get_connection_name(&self) -> String {
        self.name.clone()
    }

    fn default_queue(&self) -> &str {
        &self.queue
    }

    fn size<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<u64>> {
        Box::pin(async move {
            let [ready, delayed, reserved] = self.keys(self.queue_name(queue)?);
            let command = script(SIZE, &[&ready, &delayed, &reserved]);
            self.connection.query(&command).await.map_err(backend)
        })
    }

    fn metrics<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<QueueMetrics>> {
        Box::pin(async move {
            let [ready, delayed, reserved] = self.keys(self.queue_name(queue)?);
            let command = script(METRICS, &[&ready, &delayed, &reserved]);
            let (pending, delayed, reserved, first): (u64, u64, u64, Option<Vec<u8>>) =
                self.connection.query(&command).await.map_err(backend)?;
            let oldest_pending = first
                .and_then(|raw| serde_json::from_slice::<RedisJob>(&raw).ok())
                .and_then(|job| job.created_at);
            Ok(QueueMetrics {
                size: pending + delayed + reserved,
                pending: Some(pending),
                delayed: Some(delayed),
                reserved: Some(reserved),
                oldest_pending,
                approximate: false,
            })
        })
    }

    fn bulk<'a>(&'a self, queue: &'a str, jobs: &'a [Payload]) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let queue = self.queue_name(Some(queue))?;
            let manager = self.registry.manager()?;
            if manager.observes_worker_event(RedisJobQueueing::NAME)?
                || manager.observes_worker_event(JobQueued::NAME)?
            {
                for job in jobs {
                    self.push(job, Some(queue)).await?;
                }
                return Ok(());
            }
            let [ready, _, _] = self.keys(queue);
            let notify = format!("{ready}:notify");
            for chunk in jobs.chunks(100) {
                let mut command = script(ENQUEUE_BULK, &[&ready, &notify]);
                for payload in chunk {
                    let dispatched = payload.for_dispatch();
                    let job = RedisJob {
                        id: new_id()?,
                        payload: manager.prepare_redis_payload(&dispatched).await?.encode()?,
                        attempts: 0,
                        created_at: Some(created_at()),
                    };
                    command
                        .arg(serde_json::to_string(&job).map_err(|_| QueueError::InvalidPayload)?);
                }
                self.connection
                    .query::<u32>(&command)
                    .await
                    .map_err(backend)?;
            }
            Ok(())
        })
    }

    fn push<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        Box::pin(self.enqueue(Delay::For(Duration::ZERO), payload, queue))
    }

    fn later<'a>(
        &'a self,
        delay: Delay,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        Box::pin(self.enqueue(delay, payload, queue))
    }

    fn pop<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        Box::pin(async move { self.pop_waiting(self.queue_name(queue)?, None).await })
    }
    fn pop_within<'a>(
        &'a self,
        queue: Option<&'a str>,
        wait: Duration,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        Box::pin(async move { self.pop_waiting(self.queue_name(queue)?, Some(wait)).await })
    }

    fn pop_now<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        Box::pin(async move { self.reserve(self.queue_name(queue)?, false).await })
    }
}

struct RedisClaim {
    connection: Arc<Connection>,
    restore: ::redis::Cmd,
    raw: Option<String>,
    runtime: tokio::runtime::Handle,
    background: Option<(Arc<BackgroundTasks>, TaskTrackerToken)>,
}

impl RedisClaim {
    async fn restore(&mut self) -> QueueResult<()> {
        let mut command = self.restore.clone();
        command.arg(self.raw.as_deref().expect("领取结果含载荷"));
        self.connection
            .query::<u32>(&command)
            .await
            .map_err(backend)?;
        self.raw.take();
        Ok(())
    }
}

impl Drop for RedisClaim {
    fn drop(&mut self) {
        if let Some(raw) = self.raw.take() {
            let connection = self.connection.clone();
            let mut command = self.restore.clone();
            command.arg(raw);
            let restore = async move {
                if let Err(error) = connection.query::<u32>(&command).await {
                    tracing::warn!(%error, "恢复未执行的 Redis 任务失败");
                }
            };
            if let Some((tasks, token)) = self.background.take() {
                self.runtime
                    .spawn(async move { tasks.run(token, restore).await });
            } else {
                self.runtime.spawn(restore);
            }
        }
    }
}

struct RedisReservation {
    connection: Arc<Connection>,
    registry: Arc<Queue>,
    connection_name: String,
    queue: String,
    ready: String,
    delayed: String,
    reserved: String,
    raw: String,
    reserved_at: tokio::time::Instant,
}

impl RedisReservation {
    async fn run(&self, command: ::redis::Cmd) -> QueueResult<()> {
        let count = self
            .connection
            .query::<u32>(&command)
            .await
            .map_err(backend)?;
        if count == 1 {
            Ok(())
        } else {
            Err(QueueError::LostReservation)
        }
    }
}

impl Reservation for RedisReservation {
    fn redis_reserved_at(&self) -> Option<tokio::time::Instant> {
        Some(self.reserved_at)
    }

    fn advance_chain<'a>(
        &'a mut self,
        next: &'a Payload,
        queue: Option<&'a str>,
        delay: Option<Delay>,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let target = queue.unwrap_or(&self.queue);
            RedisQueue::validate_queue_name(target)?;
            let ready = queue.map_or_else(
                || self.ready.clone(),
                |queue| self.connection.key(&format!("queues:{queue}")),
            );
            let delayed = format!("{ready}:delayed");
            let notify = format!("{ready}:notify");
            let manager = self.registry.manager().ok();
            let dispatched = next.for_dispatch();
            let next = dispatched.as_ref();
            let next = match &manager {
                Some(manager) => manager.prepare_redis_payload(next).await?,
                None => Cow::Borrowed(next),
            };
            let (command, id) = chain_enqueue_command(
                [&self.reserved, &ready, &delayed, &notify],
                &self.raw,
                &next,
                delay,
            )?;
            if let Some(manager) = &manager
                && matches!(
                    manager.observes_worker_event(RedisJobQueueing::NAME),
                    Ok(true)
                )
            {
                manager
                    .emit_control_event(RedisJobQueueing {
                        connection_name: self.connection_name.clone(),
                        queue: target.into(),
                        id: id.clone(),
                        job: next.as_ref().clone(),
                    })
                    .await?;
            }
            self.run(command).await?;
            if let Some(manager) = manager
                && matches!(manager.observes_worker_event(JobQueued::NAME), Ok(true))
            {
                manager
                    .observe_confirmed_event(JobQueued {
                        connection_name: self.connection_name.clone(),
                        queue: target.into(),
                        id,
                        job: next.into_owned(),
                    })
                    .await;
            }
            Ok(())
        })
    }

    fn delete(&mut self) -> QueueFuture<'_, QueueResult<()>> {
        Box::pin(async move {
            let mut command = script(ACK, &[&self.reserved]);
            command.arg(&self.raw);
            self.run(command).await
        })
    }

    fn release(&mut self, delay: Duration) -> QueueFuture<'_, QueueResult<()>> {
        Box::pin(async move {
            let mut command = script(RELEASE, &[&self.reserved, &self.delayed]);
            command.arg(&self.raw);
            add_delay(&mut command, Delay::For(delay))?;
            self.run(command).await
        })
    }
}

fn created_at() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn chain_enqueue_command(
    keys: [&str; 4],
    reservation: &str,
    payload: &Payload,
    delay: Option<Delay>,
) -> QueueResult<(::redis::Cmd, String)> {
    let job = RedisJob {
        id: new_id()?,
        payload: payload.encode()?,
        attempts: 0,
        created_at: Some(created_at()),
    };
    let raw = serde_json::to_string(&job).map_err(|_| QueueError::InvalidPayload)?;
    let mut command = script(
        &format!("{ADVANCE_CHAIN_START}{CHAIN_ENQUEUE}{ADVANCE_CHAIN_END}"),
        &keys,
    );
    command.arg(reservation).arg(raw);
    add_delay(&mut command, delay.unwrap_or(Delay::For(Duration::ZERO)))?;
    Ok((command, job.id))
}

fn script(body: &str, keys: &[&str]) -> ::redis::Cmd {
    let mut command = ::redis::cmd("EVAL");
    command
        .arg(format!("{CLOCK}{body}"))
        .arg(keys.len())
        .arg(keys);
    command
}

fn add_delay(command: &mut ::redis::Cmd, delay: Delay) -> QueueResult<()> {
    let (millis, nanos) = match delay {
        Delay::For(duration) => (
            duration.as_millis(),
            (duration.subsec_nanos() % 1_000_000).cast_signed(),
        ),
        Delay::Until(at) => (
            at.duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                .div_ceil(1_000_000),
            -1,
        ),
    };
    // Redis 分值和 Lua 数字可精确表示 2^53 以内的整数。
    if millis > 1_u128 << 52 {
        return Err(QueueError::InvalidPayload);
    }
    command
        .arg(i64::try_from(millis).expect("bounded duration"))
        .arg(nanos);
    Ok(())
}
