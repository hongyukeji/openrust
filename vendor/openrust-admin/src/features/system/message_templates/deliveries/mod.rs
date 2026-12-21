//! 派发以确认单为单位。框架负责排队和延迟，业务记录保留已确认的版本、收件人及投递结果。
mod audience;
mod history;
mod worker;
use super::{
    Parameters, Rendered, TEMPLATES, VERSIONS, actor_id, available, begin_access_change, conflict,
    definition, id, input, invalid, page_number,
};
use audience::Audience;
use openrust::{
    database::{Row, query::Values},
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    routing::Router,
    support::{
        Str,
        facades::{Crypt, Db},
    },
    time::Timestamp,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub(crate) use worker::register;

const SEND: &str = "admin.messages.dispatch";
const BATCHES: &str = "admin_message_batches";
const ITEMS: &str = "admin_message_deliveries";
pub(super) fn routes(router: &mut Router) {
    router
        .get("/deliveries/templates", templates)
        .name("admin.api.deliveries.templates")
        .can(SEND, &[]);
    router
        .post("/deliveries/test", trial)
        .name("admin.api.deliveries.test")
        .can(SEND, &[])
        .middleware_name("throttle:3,1,admin-template-test");
    router
        .get("/deliveries", history::index)
        .name("admin.api.deliveries.index")
        .can(SEND, &[]);
    router
        .get("/deliveries/options/{kind}", audience::options)
        .name("admin.api.deliveries.options")
        .can(SEND, &[]);
    router
        .post("/deliveries/preview", preview)
        .name("admin.api.deliveries.preview")
        .can(SEND, &[]);
    router
        .post("/deliveries", confirm)
        .name("admin.api.deliveries.confirm")
        .can(SEND, &[]);
    router
        .post("/deliveries/{batch}/cancel", history::cancel)
        .name("admin.api.deliveries.cancel")
        .can(SEND, &[]);
    router
        .post("/deliveries/{batch}/retry/{delivery}", history::retry)
        .name("admin.api.deliveries.retry")
        .can(SEND, &[]);
}
fn now() -> i64 {
    Timestamp::now().as_second()
}
fn unavailable() -> HttpError {
    openrust::abort_with(503, "暂时无法处理投递，请核对队列与应用密钥").into()
}
fn paged(page: u64, total: u64, items: Vec<Value>) -> Result<Response, HttpError> {
    Response::json(
        StatusCode::OK,
        ApiResult::success(items).with_meta(PageMeta {
            page,
            per_page: 20,
            total,
            total_pages: total.div_ceil(20),
        }),
    )
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    template: i64,
    version: i64,
    values: Parameters,
    audience: Audience,
    #[serde(default)]
    scheduled_at: i64,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ticket {
    token: String,
    owner: i64,
    issued: i64,
    plan: Plan,
    users: Vec<i64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    ticket: String,
}

impl Plan {
    async fn render(
        &self,
        actor: i64,
        current: bool,
    ) -> Result<(String, String, Rendered), HttpError> {
        let row = Db::table(TEMPLATES)?
            .use_write_pdo()
            .r#where("id", "=", self.template)
            .r#where("owner_id", "=", actor)
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let channel = row.try_get::<String>("channel")?;
        if !available(&channel)
            || row.try_get::<i64>("enabled")? != 1
            || (current && row.try_get::<i64>("published_version")? != self.version)
        {
            return Err(conflict());
        }
        let version = Db::table(VERSIONS)?
            .use_write_pdo()
            .r#where("template_id", "=", self.template)
            .r#where("version", "=", self.version)
            .first_row()
            .await?
            .ok_or_else(conflict)?;
        let text = definition(&version.try_get::<String>("definition")?)?.render(&self.values)?;
        Ok((row.try_get::<String>("code")?, channel, text))
    }
    fn validate_time(&self) -> Result<(), HttpError> {
        if self.scheduled_at != 0 && !(now() + 1..=now() + 86400 * 30).contains(&self.scheduled_at)
        {
            return Err(invalid());
        }
        Ok(())
    }
}
async fn verify(
    _request: &mut Request,
    actor: i64,
    plan: &Plan,
) -> Result<(String, String, Rendered), HttpError> {
    plan.validate_time()?;
    let output = plan.render(actor, true).await?;
    #[cfg(feature = "settings")]
    match output.1.as_str() {
        "mail" => super::trial_grant(_request, "ui_mail").await?,
        "sms" => super::trial_grant(_request, "ui_sms").await?,
        _ => {}
    }

    Ok(output)
}
fn preview(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let owner = actor_id(request).await?;
        let plan: Plan = input(request).await?;
        let (code, channel, text) = verify(request, owner, &plan).await?;
        let users = plan.audience.resolve(None).await?;
        let count = users.len();
        let scheduled_at = plan.scheduled_at;
        let ticket = Ticket {
            token: Str::random(48),
            owner,
            issued: now(),
            plan,
            users,
        };
        let envelope = Crypt::encrypt_string(serde_json::to_vec(&ticket).map_err(|_| invalid())?)
            .map_err(|_| unavailable())?;
        Response::json(StatusCode::OK,ApiResult::success(json!({"ticket":envelope,"count":count,"code":code,"channel":channel,"scheduled_at":scheduled_at,"title":text.title,"body":text.body}))).map(|r|r.with_header("cache-control","private, no-store"))
    })
}
fn decode(ticket: &str) -> Result<Ticket, HttpError> {
    let bytes = Crypt::decrypt_string(ticket).map_err(|_| invalid())?;
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}
fn accepted(batch: i64) -> Result<Response, HttpError> {
    Response::json(
        StatusCode::ACCEPTED,
        ApiResult::success(json!({"id":batch})),
    )
}
async fn existing(actor: i64, token: &str) -> Result<Option<i64>, HttpError> {
    let row = Db::table(BATCHES)?
        .use_write_pdo()
        .r#where("owner_id", "=", actor)
        .r#where("token", "=", token.to_owned())
        .first_row()
        .await?;
    Ok(row.map(|r| r.try_get::<i64>("id")).transpose()?)
}
fn confirm(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let confirmation: Confirmation = input(request).await?;
        let ticket = decode(&confirmation.ticket)?;
        if ticket.owner != actor {
            return Err(HttpError::NotFound);
        }
        if let Some(batch) = existing(actor, &ticket.token).await? {
            return accepted(batch);
        }
        if now() - ticket.issued > 300 {
            return Err(conflict());
        }
        let (guard, provider) = crate::resources::queue_identity(request)?;
        let (code, channel, _) = verify(request, actor, &ticket.plan).await?;
        if ticket.users != ticket.plan.audience.resolve(None).await? {
            return Err(conflict());
        }
        let mut tx = begin_access_change().await?;
        let scheduled = ticket.plan.scheduled_at;
        let saved = tx
            .table(BATCHES)
            .insert_get_id(
                Values::new()
                    .set("owner_id", actor)
                    .set("template_id", ticket.plan.template)
                    .set("version", ticket.plan.version)
                    .set("guard_name", guard)
                    .set("provider_name", provider)
                    .set("token", ticket.token.clone())
                    .set("code", code)
                    .set("channel", channel)
                    .set("created_at", now())
                    .set("scheduled_at", scheduled)
                    .set("cancelled", 0_i64)
                    .set("envelope", confirmation.ticket),
                "id",
            )
            .await;
        let batch = match saved {
            Err(e) if e.is_unique_violation() => {
                tx.rollback().await?;
                return accepted(existing(actor, &ticket.token).await?.ok_or_else(conflict)?);
            }
            result => result?,
        };
        for chunk in ticket.users.chunks(50) {
            let rows = chunk
                .iter()
                .map(|&user| {
                    Values::new()
                        .set("batch_id", batch)
                        .set("user_id", user)
                        .set("status", "queued")
                        .set("attempt", 1_i64)
                        .set("reason", "")
                        .set("masked_address", "")
                        .set("updated_at", now())
                })
                .collect::<Vec<_>>();
            tx.table(ITEMS).insert_values(&rows).await?;
        }
        tx.commit().await?;
        worker::dispatch(batch, 0, 1, scheduled).await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("confirm", vec![batch]));
        accepted(batch)
    })
}

fn trial(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let confirmation: Confirmation = input(request).await?;
        let ticket = decode(&confirmation.ticket)?;
        if ticket.owner != actor {
            return Err(HttpError::NotFound);
        }
        if now() - ticket.issued > 300 {
            return Err(conflict());
        }
        let (_, channel, text) = verify(request, actor, &ticket.plan).await?;
        super::send_trial(
            #[cfg(feature = "settings")]
            request,
            actor,
            &channel,
            &text,
        )
        .await?;
        Ok(Response::no_content())
    })
}
fn templates(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let page = page_number(request)?;
        let mut q = Db::table(TEMPLATES)?
            .join_columns(
                VERSIONS,
                "admin_message_templates.id",
                "=",
                "admin_message_versions.template_id",
            )
            .where_column("published_version", "=", "version")
            .r#where("owner_id", "=", actor)
            .r#where("enabled", "=", 1_i64);
        if let Some(raw) = request.query(Some("name"))? {
            let keyword = raw.as_str().filter(|s| s.len() <= 64).ok_or_else(invalid)?;
            q = q.r#where("code", "like", format!("%{keyword}%"));
        }
        let total = q.clone_query().count_column("*").await?;
        let mut items = Vec::new();
        for row in q
            .select([
                "template_id",
                "version",
                "definition",
                "channel",
                "code",
                "locale",
            ])
            .order_by_desc("template_id")
            .offset((page - 1) * 20)
            .limit(20)
            .get_rows()
            .await?
        {
            let render = definition(&row.try_get::<String>("definition")?)?;
            let channel = row.try_get::<String>("channel")?;
            items.push(json!({"id":row.try_get::<i64>("template_id")?,"name":row.try_get::<String>("code")?,
                "locale":row.try_get::<String>("locale")?,"version":row.try_get::<i64>("version")?,
                "channel":channel,"available":available(&channel),"variables":render.variables}));
        }
        paged(page, total, items)
    })
}
