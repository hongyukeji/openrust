//! 队列只带批次和尝试编号。出站前先落 submitting，Worker 异常退出也不能自动补发。
use super::*;
use openrust::{
    contracts::queue::JobHandler,
    notifications::Notifiable,
    queue::{
        DispatchOptions, JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueResult,
    },
    routing::RoutingError,
    support::facades::Queue,
};
use std::sync::Arc;
const NAME: &str = "admin.messages.deliver";
struct Worker;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    batch: i64,
    item: i64,
    attempt: i64,
}

pub(crate) fn register() -> Result<(), RoutingError> {
    Queue::register(NAME, Arc::new(Worker))
        .map_err(|e| RoutingError::ExtensionRegistration { source: e.into() })
}
fn queued(
    batch: i64,
    item: i64,
    attempt: i64,
) -> Result<openrust::database::query::Builder<'static>, HttpError> {
    let mut q = Db::table(ITEMS)?
        .use_write_pdo()
        .r#where("batch_id", "=", batch)
        .r#where("attempt", "=", attempt)
        .r#where("status", "=", "queued");
    if item != 0 {
        q = q.r#where("id", "=", item);
    }
    Ok(q)
}
fn state(status: &str, reason: &str) -> Values {
    Values::new()
        .set("status", status.to_owned())
        .set("reason", reason.to_owned())
        .set("updated_at", now())
}
pub(super) async fn dispatch(
    batch: i64,
    item: i64,
    attempt: i64,
    scheduled: i64,
) -> Result<(), HttpError> {
    let payload = Payload::new(
        NAME,
        Work {
            batch,
            item,
            attempt,
        },
    )
    .map_err(|_| unavailable())?
    .with_options(JobOptions {
        max_tries: Some(3),
        ..Default::default()
    });
    let mut options = DispatchOptions::default();
    if scheduled > now() {
        options = options.delay(Timestamp::from_second(scheduled).map_err(|_| invalid())?);
    }
    if Queue::dispatch(payload, options, None).await.is_err() {
        // 即使驱动已接收，迟到任务也只能领取原尝试中尚未标为失败的行。
        queued(batch, item, attempt)?
            .update(state("failed", "queue"))
            .await?;
        return Err(unavailable());
    }
    Ok(())
}
impl JobHandler for Worker {
    fn handle<'a>(
        &'a self,
        ctx: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let work: Work = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            if work.batch <= 0
                || work.attempt < 1
                || work.item < 0
                || (work.attempt == 1) != (work.item == 0)
            {
                return Err(QueueError::InvalidPayload);
            }
            work.perform(ctx)
                .await
                .map_err(|_| QueueError::InvalidPayload)
        })
    }
}
struct Target {
    channel: String,
    text: Rendered,
    address: String,
    mask: String,
}
impl Work {
    async fn perform(&self, ctx: &mut JobContext<'_>) -> Result<(), HttpError> {
        let header = Db::table(BATCHES)?
            .use_write_pdo()
            .r#where("id", "=", self.batch)
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if header.try_get::<i64>("cancelled")? != 0 {
            return Ok(());
        }
        let due = header.try_get::<i64>("scheduled_at")?;
        let wait = due - now();
        if wait > 0 {
            ctx.release(std::time::Duration::from_secs(wait as u64));
            return Ok(());
        }
        let ticket = decode(&header.try_get::<String>("envelope")?)?;
        if header.try_get::<String>("token")? != ticket.token
            || header.try_get::<i64>("owner_id")? != ticket.owner
        {
            return Err(conflict());
        }
        for row in queued(self.batch, self.item, self.attempt)?
            .get_rows()
            .await?
        {
            let key = row.try_get::<i64>("id")?;
            let user = row.try_get::<i64>("user_id")?;
            let target = match prepare(&header, &ticket, user).await {
                Ok(target) => target,
                Err(reason) => {
                    queued(self.batch, key, self.attempt)?
                        .update(state("failed", reason))
                        .await?;
                    continue;
                }
            };
            // 取消与领取在同一批次行上串行。事务不跨越外部请求。
            let mut tx = begin_access_change().await?;
            let current = tx
                .table(BATCHES)
                .r#where("id", "=", self.batch)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?;
            if current.try_get::<i64>("cancelled")? != 0 {
                return Ok(());
            }
            let claimed = tx
                .table(ITEMS)
                .r#where("id", "=", key)
                .r#where("attempt", "=", self.attempt)
                .r#where("status", "=", "queued")
                .update(state("submitting", "").set("masked_address", target.mask.clone()))
                .await?;
            tx.commit().await?;
            if claimed == 0 {
                continue;
            }
            let result = if target.send(user).await {
                state("sent", "")
            } else {
                state("uncertain", "unconfirmed")
            };
            Db::table(ITEMS)?
                .r#where("id", "=", key)
                .r#where("attempt", "=", self.attempt)
                .r#where("status", "=", "submitting")
                .update(result)
                .await?;
        }
        Ok(())
    }
}
async fn prepare(header: &Row, ticket: &Ticket, user: i64) -> Result<Target, &'static str> {
    const ACCESS: &str = "access";
    const RECIPIENT: &str = "recipient";
    const ADDRESS: &str = "address";
    let guard = header.try_get::<String>("guard_name").map_err(|_| ACCESS)?;
    let provider = header
        .try_get::<String>("provider_name")
        .map_err(|_| ACCESS)?;
    let gate = crate::resources::worker_gate(ticket.owner, &guard, &provider)
        .await
        .map_err(|_| ACCESS)?;
    for ability in ["admin.access", SEND] {
        if !gate.allows(ability, &[]).await.map_err(|_| ACCESS)? {
            return Err(ACCESS);
        }
    }
    let plan = &ticket.plan;
    if !ticket.users.contains(&user) || plan.audience.resolve(Some(user)).await.is_err() {
        return Err(RECIPIENT);
    }
    let (_, channel, text) = plan
        .render(ticket.owner, false)
        .await
        .map_err(|_| "template")?;
    if channel == "database" {
        return Ok(Target {
            channel,
            text,
            address: String::new(),
            mask: String::new(),
        });
    }
    #[cfg(feature = "settings")]
    for ability in crate::settings::abilities(if channel == "mail" {
        "ui_mail"
    } else {
        "ui_sms"
    }) {
        if !gate.allows(&ability, &[]).await.map_err(|_| ACCESS)? {
            return Err(ACCESS);
        }
    }
    let (field, method) = if channel == "mail" {
        ("email", "email_code")
    } else {
        ("phone", "sms_code")
    };
    let users = || {
        Db::table("users")
            .map(|q| q.use_write_pdo())
            .map_err(|_| ADDRESS)
    };
    let address = users()?
        .r#where("id", "=", user)
        .first_row()
        .await
        .map_err(|_| ADDRESS)?
        .ok_or(ADDRESS)?
        .try_get::<String>(field)
        .map_err(|_| ADDRESS)?;
    if !crate::login_code::valid_destination(method, &address)
        || users()?
            .r#where(field, "=", address.clone())
            .count_column("*")
            .await
            .map_err(|_| ADDRESS)?
            != 1
    {
        return Err(ADDRESS);
    }
    let mask = if channel == "mail" {
        "***@***".to_owned()
    } else {
        format!(
            "***{}",
            address
                .chars()
                .skip(address.chars().count().saturating_sub(2))
                .collect::<String>()
        )
    };
    Ok(Target {
        channel,
        text,
        address,
        mask,
    })
}
impl Target {
    async fn send(self, user: i64) -> bool {
        match self.channel.as_str() {
            "database" if self.address.is_empty() => {
                crate::AdminRecipient(user).notify(&self.text).await.is_ok()
            }
            #[cfg(feature = "settings")]
            "mail" => crate::send_admin_mail(&self.address, &self.text.title, &self.text.body)
                .await
                .is_ok(),
            #[cfg(all(feature = "settings", feature = "sms"))]
            "sms" => match crate::sms::current().await {
                Ok(Some(sender)) => sender
                    .send_text(&self.address, &self.text.body)
                    .await
                    .is_ok(),
                _ => false,
            },
            _ => false,
        }
    }
}
