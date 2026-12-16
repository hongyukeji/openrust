use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    NotificationResult, Result,
    channel::stop_sms,
    delivery, new_id,
    openrust::contracts::queue::JobHandler,
    openrust::database::{DatabaseError, Db},
    openrust::notifications::channels::ChannelResponse,
    openrust::queue::{DispatchOptions, JobContext, Payload, QueueError, QueueFuture, QueueResult},
    openrust::support::facades::{Crypt, Facade, Queue},
    sms_delivery::SmsTicket,
};

use super::{QueuedSmsStatus as Status, Sms, SmsMessage};

#[derive(Serialize, Deserialize)]
struct Message {
    sender: String,
    message: SmsMessage,
}

#[derive(Serialize, Deserialize)]
struct Job {
    ticket: SmsTicket,
    encrypted_message: String,
}

pub(crate) struct NativeSmsDelivery;

impl NativeSmsDelivery {
    pub(crate) const NAME: &'static str = "sms.deliver.v1";
}

impl super::SmsManager {
    pub(crate) fn apply_queue_defaults(&self, options: &mut DispatchOptions) -> Result<()> {
        if options.connection.is_none() {
            options.connection = self
                .queue_setting("sms.queue_connection")
                .map_err(openrust::fail)?;
        }
        if options.queue.is_none() {
            options.queue = self.queue_setting("sms.queue").map_err(openrust::fail)?;
        }
        Ok(())
    }
}

pub(crate) async fn queue_native(
    sender: Option<String>,
    message: crate::sms::Sms,
    mut options: DispatchOptions,
    display_name: Option<&'static str>,
) -> Result<()> {
    let manager = Sms::get_facade_root()?;
    let sender = manager.select_profile(sender.as_deref())?;
    manager.apply_queue_defaults(&mut options)?;
    let queue = Queue::get_facade_root()?;
    let (connection, queue_name) = queue.route_chain_step(&options)?;
    if let Some(recording) = manager.native_fakes.active() {
        Db::after_commit(move || async move {
            let delay = options
                .delay
                .map(openrust::queue::Delay::remaining)
                .unwrap_or_default();
            recording.queued(message, connection, queue_name, delay);
            Ok(())
        })
        .await?;
        return Ok(());
    }
    options.connection = Some(connection);
    options.queue = Some(queue_name);
    let message = message.transport()?;
    let encrypted_message =
        Crypt::encrypt_string(serde_json::to_vec(&Message { sender, message })?)?;
    let dispatch =
        move || async move { dispatch_native(encrypted_message, options, display_name).await };
    if Db::has_active_transaction()? {
        Db::after_commit(move || async move {
            dispatch()
                .await
                .map_err(|error| DatabaseError::AfterCommit {
                    source: error.into(),
                })
        })
        .await?;
    } else {
        dispatch().await?;
    }
    Ok(())
}

async fn dispatch_native(
    encrypted_message: String,
    options: DispatchOptions,
    display_name: Option<&'static str>,
) -> Result<()> {
    let ticket = SmsTicket::admit().await?;
    let mut payload = Payload::new(
        NativeSmsDelivery::NAME,
        serde_json::to_value(Job {
            ticket,
            encrypted_message,
        })?,
    )?
    .with_options(openrust::queue::delivery::options());
    if let Some(name) = display_name {
        payload = payload.with_display_name(name.into());
    }
    openrust::log::context::Context::scope(
        Queue::dispatch(payload, options, None),
        Default::default(),
        [(
            openrust::log::context::SENSITIVE_DATA.to_owned(),
            json!(true),
        )]
        .into_iter()
        .collect(),
    )
    .await??;
    Ok(())
}

impl JobHandler for NativeSmsDelivery {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let result = deliver(context, payload).await;
            result.map_err(|source| QueueError::Execution {
                source: Arc::new(source),
            })
        })
    }
}

async fn deliver(context: &mut JobContext<'_>, payload: &Payload) -> NotificationResult<()> {
    openrust::log::context::Context::add_hidden(
        openrust::log::context::SENSITIVE_DATA,
        json!(true),
    )
    .map_err(delivery)?;
    let job: Job = serde_json::from_value(payload.data().clone()).map_err(|error| {
        context.fail_without_retry();
        delivery(error)
    })?;
    let message: Message = Crypt::decrypt_string(&job.encrypted_message)
        .map_err(delivery)
        .and_then(|bytes| serde_json::from_slice(&bytes).map_err(delivery))
        .inspect_err(|_| context.fail_without_retry())?;
    let ledger = job
        .ticket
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
    let owner = new_id()?;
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
    let result = async {
        Sms::driver(&message.sender)?
            .submit(message.message)
            .await
            .map(|submission| Some(ChannelResponse::Sms(submission)))
    }
    .await;
    match ledger
        .finish(&owner, &result)
        .await
        .inspect_err(|_| context.fail_without_retry())?
    {
        Status::Accepted | Status::Retryable => result.map(drop),
        status => stop_sms(context, ledger.id(), Some(status)),
    }
}
