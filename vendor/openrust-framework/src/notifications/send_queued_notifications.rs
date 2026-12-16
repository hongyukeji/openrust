use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    contracts::queue::JobHandler,
    database::Transaction,
    queue::{
        DispatchOptions, JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueManager,
        QueueResult, middleware::JobMiddleware,
    },
    support::facades::{Crypt, Facade, Queue},
};

use super::{
    NotificationError, NotificationFacade, NotificationResult, notification_sender::Delivery,
};
#[cfg(feature = "sms")]
use super::{
    channels::Channel,
    sms_delivery::{SmsTicket, Status},
};

/// The worker handler for one queued notification channel delivery.
pub struct SendQueuedNotifications;

#[derive(Serialize, Deserialize)]
struct Job<T> {
    delivery: T,
    payload: Value,
}

#[derive(Serialize, Deserialize)]
#[cfg(feature = "sms")]
struct SmsJob<T> {
    ticket: SmsTicket,
    job: Job<T>,
}

// 解码后保留投递方式，普通通知不携带短信凭证。
enum DeliveryMode {
    Standard,
    #[cfg(feature = "sms")]
    Sms(SmsTicket),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum QueuedDelivery {
    #[cfg(feature = "sms")]
    EncryptedSms {
        encrypted_sms_delivery: String,
    },
    #[cfg(feature = "sms")]
    Sms {
        sms_delivery: Box<SmsJob<Delivery>>,
    },
    Encrypted {
        encrypted_delivery: String,
    },
    Plain(Box<Job<Delivery>>),
}

fn decrypt_job<T: serde::de::DeserializeOwned>(value: &str) -> QueueResult<T> {
    let json = Crypt::decrypt_string(value).map_err(|_| QueueError::InvalidPayload)?;
    serde_json::from_slice(&json).map_err(|_| QueueError::InvalidPayload)
}

impl SendQueuedNotifications {
    pub(crate) const NAME: &str = "notifications.send_queued_notifications";

    /// Registers a middleware chain for notifications selecting this name.
    pub fn register_middleware(
        queue: &QueueManager,
        name: &str,
        middleware: Vec<Arc<dyn JobMiddleware>>,
    ) -> QueueResult<()> {
        queue.register(
            &Self::middleware_job(name)?,
            Arc::new(MiddlewareDelivery(middleware)),
        )
    }

    fn middleware_job(name: &str) -> QueueResult<String> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        {
            return Err(QueueError::InvalidConfiguration);
        }
        Ok(format!("{}.{name}", Self::NAME))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Extends the queued notification dispatch contract"
    )]
    pub(super) async fn dispatch(
        delivery: &Delivery,
        subject_type: &str,
        payload: Value,
        options: DispatchOptions,
        job_options: JobOptions,
        middleware: Option<&str>,
        encrypt: bool,
        sms: bool,
        transaction: Option<&mut Transaction>,
    ) -> NotificationResult<()> {
        let name = middleware
            .map(Self::middleware_job)
            .transpose()
            .map_err(NotificationError::Queue)?;
        if let Some(name) = &name {
            let queue = Queue::get_facade_root().map_err(super::delivery)?;
            if queue.command_handler(name).is_none() {
                return Err(NotificationError::Queue(QueueError::UnknownJob(
                    name.clone(),
                )));
            }
        }
        let job_options = if matches!(delivery.channel.as_str(), "mail" | "slack") {
            crate::queue::delivery::with_defaults(job_options)
        } else {
            job_options
        };
        let job = Job { delivery, payload };
        // 短信载荷使用独立外层字段，Worker 需从中读取稳定投递 ID。
        #[cfg(not(feature = "sms"))]
        let job = if sms {
            return Err(super::delivery("未启用短信扩展。"));
        } else {
            serde_json::to_value(job).map_err(super::delivery)?
        };
        #[cfg(feature = "sms")]
        let job = if sms {
            let sms_delivery = serde_json::to_value(SmsJob {
                ticket: SmsTicket::admit().await?,
                job,
            })
            .map_err(super::delivery)?;
            serde_json::json!({ "sms_delivery": sms_delivery })
        } else {
            serde_json::to_value(job).map_err(super::delivery)?
        };
        let payload = if encrypt {
            let (key, job) = if sms {
                ("encrypted_sms_delivery", &job["sms_delivery"])
            } else {
                ("encrypted_delivery", &job)
            };
            let json = serde_json::to_string(job).map_err(super::delivery)?;
            let encrypted_delivery = Crypt::encrypt_string(&json)
                .map_err(|_| super::delivery("Could not encrypt the queued notification."))?;
            Payload::new(
                name.as_deref().unwrap_or(Self::NAME),
                serde_json::json!({ (key): encrypted_delivery }),
            )
        } else {
            Payload::new(name.as_deref().unwrap_or(Self::NAME), job)
        }
        .map_err(NotificationError::Queue)?
        .with_job_subject(crate::queue::JobType::Notification, subject_type)
        .with_options(job_options);
        let dispatch = Queue::dispatch(payload, options, transaction);
        if encrypt {
            // 复用原生Context脱水：隐藏标记随作业恢复，明文和凭据仍不进入元数据。
            crate::log::context::Context::scope(
                Box::pin(dispatch),
                Default::default(),
                [(
                    crate::log::context::SENSITIVE_DATA.to_owned(),
                    Value::Bool(true),
                )]
                .into_iter()
                .collect(),
            )
            .await
            .map_err(super::delivery)?
            .map_err(NotificationError::Queue)?;
        } else {
            dispatch.await.map_err(NotificationError::Queue)?;
        }
        Ok(())
    }
}

impl JobHandler for SendQueuedNotifications {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let (job, sensitive) = match serde_json::from_value(payload.data().clone()) {
                #[cfg(feature = "sms")]
                Ok(QueuedDelivery::Sms { sms_delivery }) => (
                    Ok((sms_delivery.job, DeliveryMode::Sms(sms_delivery.ticket))),
                    false,
                ),
                #[cfg(feature = "sms")]
                Ok(QueuedDelivery::EncryptedSms {
                    encrypted_sms_delivery,
                }) => (
                    decrypt_job::<SmsJob<Delivery>>(&encrypted_sms_delivery)
                        .map(|sms| (sms.job, DeliveryMode::Sms(sms.ticket))),
                    true,
                ),
                Ok(QueuedDelivery::Plain(job)) => (Ok((*job, DeliveryMode::Standard)), false),
                Ok(QueuedDelivery::Encrypted { encrypted_delivery }) => (
                    decrypt_job(&encrypted_delivery).map(|job| (job, DeliveryMode::Standard)),
                    true,
                ),
                Err(_) => (Err(QueueError::InvalidPayload), false),
            };
            let (Job { delivery, payload }, mode) = match job {
                Ok(job) => job,
                Err(error) => {
                    context.fail_without_retry();
                    return Err(error);
                }
            };
            if sensitive {
                // 已入队的旧载荷也保护整个原生作业作用域；失败和中断后的诊断仍须脱敏。
                crate::log::context::Context::add_hidden(
                    crate::log::context::SENSITIVE_DATA,
                    Value::Bool(true),
                )
                .map_err(|source| QueueError::Execution {
                    source: Arc::new(source),
                })?;
            }
            let operation = Box::pin(async {
                let manager = NotificationFacade::get_facade_root().map_err(super::delivery)?;
                delivery
                    .localized(async {
                        if let Some(guard) = &delivery.guard
                            && !manager.allows_queued(guard).await?
                        {
                            return delivery.skipped().await;
                        }
                        let channel = manager.channel(Some(&delivery.channel))?;
                        match mode {
                            #[cfg(feature = "sms")]
                            DeliveryMode::Sms(ticket) => {
                                if !channel.is_sms() {
                                    context.fail_without_retry();
                                    return Err(super::delivery("短信任务的原投递渠道不可用。"));
                                }
                                Box::pin(send_durable_sms(
                                    context,
                                    &ticket,
                                    &delivery,
                                    channel.as_ref(),
                                    payload,
                                ))
                                .await
                            }
                            DeliveryMode::Standard
                                if channel.is_sms() || delivery.channel == "sms" =>
                            {
                                context.fail_without_retry();
                                Err(super::delivery("短信任务缺少持久投递 ID。"))
                            }
                            DeliveryMode::Standard => {
                                delivery.send(channel.send_queued(payload)).await
                            }
                        }
                    })
                    .await
            });
            let result = operation.await;
            if let Err(error) = &result
                && crate::queue::delivery::refused_source(error)
            {
                context.fail_without_retry();
            }
            result.map_err(|source| QueueError::Execution {
                source: std::sync::Arc::new(source),
            })
        })
    }
}

#[cfg(feature = "sms")]
async fn send_durable_sms(
    context: &mut JobContext<'_>,
    ticket: &SmsTicket,
    delivery: &Delivery,
    channel: &dyn Channel,
    payload: Value,
) -> NotificationResult<()> {
    let ledger = ticket
        .ledger()
        .inspect_err(|_| context.fail_without_retry())?;
    let status = ledger
        .status()
        .await
        .inspect_err(|_| context.fail_without_retry())?;
    let previous = match status {
        Some(Status::Accepted) => return Ok(()),
        Some(previous @ (Status::Ready | Status::Retryable)) => previous,
        _ => return stop_sms(context, ledger.id(), status),
    };
    if !delivery.can_send().await? {
        return delivery.skipped().await;
    }
    let owner = super::new_id()?;
    if !ledger
        .claim(previous, &owner)
        .await
        .inspect_err(|_| context.fail_without_retry())?
    {
        let status = ledger
            .status()
            .await
            .inspect_err(|_| context.fail_without_retry())?;
        return stop_sms(context, ledger.id(), status);
    }
    let result = channel.send_queued(payload).await;
    match ledger.finish(&owner, &result).await {
        Ok(Status::Accepted | Status::Retryable) => {}
        Ok(Status::Unknown) => {
            let _ = delivery.complete(result).await;
            return stop_sms(context, ledger.id(), Some(Status::Unknown));
        }
        Ok(_) => context.fail_without_retry(),
        Err(error) => {
            context.fail_without_retry();
            let _ = delivery.complete(result).await;
            return Err(error);
        }
    }
    delivery.complete(result).await
}

#[cfg(feature = "sms")]
pub(super) fn stop_sms(
    context: &mut JobContext<'_>,
    id: uuid::Uuid,
    status: Option<Status>,
) -> NotificationResult<()> {
    if status == Some(Status::Accepted) {
        return Ok(());
    }
    context.fail_without_retry();
    let message = if status == Some(Status::Rejected) {
        format!("短信投递 {id} 已被供应商拒绝。")
    } else {
        format!("无法确认短信投递 {id} 的受理结果，请核对供应商记录。")
    };
    Err(super::delivery(message))
}

struct MiddlewareDelivery(Vec<Arc<dyn JobMiddleware>>);

impl JobHandler for MiddlewareDelivery {
    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        self.0.clone()
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        SendQueuedNotifications.handle(context, payload)
    }
}
