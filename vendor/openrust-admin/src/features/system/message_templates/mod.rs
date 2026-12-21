//! 模板键、语言和通道标识同一作者的一个系列。发布保存不可变版本，编辑只改草稿。
mod definition;
pub(crate) mod deliveries;
use super::page_number;
use crate::role_api::{actor_id, begin_access_change, id};
use definition::{Definition, Parameters, Rendered};
use openrust::{
    database::{Row, query::Values},
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
    routing::Router,
    support::facades::Db,
    time::Timestamp,
};
use serde::Deserialize;
use serde_json::{Value, json};

const TEMPLATES: &str = "admin_message_templates";
const VERSIONS: &str = "admin_message_versions";
const MANAGE: &str = "admin.messages.manage";

pub(crate) fn routes(router: &mut Router) {
    deliveries::routes(router);
    router
        .get("/message-templates", index)
        .name("admin.api.templates.index")
        .can(MANAGE, &[]);
    router
        .post("/message-templates", create)
        .name("admin.api.templates.create")
        .can(MANAGE, &[]);
    router
        .patch("/message-templates/{template}", change)
        .name("admin.api.templates.change")
        .can(MANAGE, &[]);
    router
        .get("/message-templates/{template}/versions", versions)
        .name("admin.api.templates.versions")
        .can(MANAGE, &[]);
    router
        .post("/message-templates/{template}/preview", preview)
        .name("admin.api.templates.preview")
        .can(MANAGE, &[]);
    router
        .post("/message-templates/{template}/test", test)
        .name("admin.api.templates.test")
        .can(MANAGE, &[])
        .middleware_name("throttle:3,1,admin-template-test");
}

fn invalid() -> HttpError {
    openrust::abort(422).into()
}
fn conflict() -> HttpError {
    openrust::abort(409).into()
}
fn definition(raw: &str) -> Result<Definition, HttpError> {
    serde_json::from_str(raw).map_err(|_| openrust::abort_with(500, "模板内容损坏").into())
}
fn valid_locale(locale: &str) -> bool {
    let mut parts = locale.split('-');
    locale.len() <= 35
        && parts.next().is_some_and(|p| {
            (2..=3).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphabetic())
        })
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric()))
}
fn available(channel: &str) -> bool {
    match channel {
        "database" => true,
        "mail" => cfg!(feature = "settings"),
        "sms" => cfg!(all(feature = "settings", feature = "sms")),
        _ => false,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTemplate {
    code: String,
    locale: String,
    channel: String,
    draft: Definition,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Edit { revision: i64, draft: Definition },
    Publish { revision: i64 },
    Enable { revision: i64, enabled: bool },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    revision: i64,
    values: Parameters,
}

// 保留模板排版和变量两端的换行，在渲染标题前校验原文，避免 TrimStrings 改写参数。
async fn input<T: serde::de::DeserializeOwned>(request: &mut Request) -> Result<T, HttpError> {
    if !request.is_json() {
        return Err(invalid());
    }
    serde_json::from_slice(&request.body_bytes().await?).map_err(|_| invalid())
}

fn create(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let input: NewTemplate = input(request).await?;
        if !crate::dictionary::valid_code(&input.code)
            || !valid_locale(&input.locale)
            || !available(&input.channel)
        {
            return Err(invalid());
        }
        input.draft.validate()?;
        let record = match Db::table(TEMPLATES)?
            .insert_get_id(
                Values::new()
                    .set("owner_id", actor)
                    .set("code", input.code)
                    .set("locale", input.locale.to_ascii_lowercase())
                    .set("channel", input.channel)
                    .set("enabled", 0_i64)
                    .set("revision", 1_i64)
                    .set("published_version", 0_i64)
                    .set("draft", json!(input.draft).to_string()),
                "id",
            )
            .await
        {
            Err(e) if e.is_unique_violation() => return Err(conflict()),
            result => result?,
        };
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("create", vec![record]));
        Response::json(
            StatusCode::CREATED,
            ApiResult::success(json!({"id":record})),
        )
    })
}
fn history_row(row: &Row) -> Result<Value, HttpError> {
    Ok(
        json!({"version":row.try_get::<i64>("version")?,"published_at":row.try_get::<i64>("published_at")?,
        "definition":definition(&row.try_get::<String>("definition")?)?}),
    )
}
fn summary(row: &Row) -> Result<Value, HttpError> {
    let channel = row.try_get::<String>("channel")?;
    Ok(
        json!({"id":row.try_get::<i64>("id")?,"code":row.try_get::<String>("code")?,"locale":row.try_get::<String>("locale")?,
        "channel":channel,"available":available(&channel),"revision":row.try_get::<i64>("revision")?,
        "version":row.try_get::<i64>("published_version")?,"enabled":row.try_get::<i64>("enabled")?!=0,
        "draft":definition(&row.try_get::<String>("draft")?)?}),
    )
}
fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(list(request, false))
}
fn versions(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(list(request, true))
}
async fn list(request: &mut Request, history: bool) -> Result<Response, HttpError> {
    let page = page_number(request)?;
    let actor = actor_id(request).await?;
    let mut query = Db::table(TEMPLATES)?.r#where("owner_id", "=", actor);
    if history {
        let key = id(request, "template")?;
        if !query.r#where("id", "=", key).exists().await? {
            return Err(HttpError::NotFound);
        }
        query = Db::table(VERSIONS)?.r#where("template_id", "=", key);
    } else {
        for field in ["locale", "channel", "enabled"] {
            if let Some(raw) = request.query(Some(field))? {
                let v = raw.as_str().ok_or_else(invalid)?;
                query = match field {
                    "locale" if valid_locale(v) => {
                        query.r#where(field, "=", v.to_ascii_lowercase())
                    }
                    "channel" if matches!(v, "database" | "mail" | "sms") => {
                        query.r#where(field, "=", v.to_owned())
                    }
                    "enabled" if matches!(v, "1" | "0") => {
                        query.r#where(field, "=", i64::from(v == "1"))
                    }
                    _ => return Err(invalid()),
                };
            }
        }
    }
    let total = query.clone_query().count_column("*").await?;
    let mut items = Vec::new();
    for row in query
        .order_by_desc("id")
        .offset((page - 1) * 20)
        .limit(20)
        .get_rows()
        .await?
    {
        items.push(if history {
            history_row(&row)?
        } else {
            summary(&row)?
        });
    }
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

fn change(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let key = id(request, "template")?;
        let input: Change = input(request).await?;
        let mut tx = begin_access_change().await?;
        let row = tx
            .table(TEMPLATES)
            .r#where("owner_id", "=", actor)
            .r#where("id", "=", key)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let saved = row.try_get::<i64>("revision")?;
        let version = row.try_get::<i64>("published_version")?;
        let active = available(&row.try_get::<String>("channel")?);
        let values = Values::new().set("revision", saved + 1);
        let (_event, patch) = match input {
            Change::Edit { revision, draft } if saved == revision => {
                draft.validate()?;
                ("edit", values.set("draft", json!(draft).to_string()))
            }
            Change::Enable { revision, enabled }
                if saved == revision && version > 0 && (!enabled || active) =>
            {
                ("enable", values.set("enabled", i64::from(enabled)))
            }
            Change::Publish { revision } if saved == revision && active => {
                let content = row.try_get::<String>("draft")?;
                definition(&content)?.validate()?;
                tx.table(VERSIONS)
                    .insert(
                        Values::new()
                            .set("template_id", key)
                            .set("version", version + 1)
                            .set("published_at", Timestamp::now().as_second())
                            .set("definition", content),
                    )
                    .await?;
                (
                    "publish",
                    values
                        .set("published_version", version + 1)
                        .set("enabled", 1_i64),
                )
            }
            _ => return Err(conflict()),
        };
        tx.table(TEMPLATES)
            .r#where("id", "=", key)
            .update(patch)
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(_event, vec![key]));
        Ok(Response::no_content())
    })
}
fn preview(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(render(request, false))
}
fn test(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(render(request, true))
}

async fn render(request: &mut Request, submit: bool) -> Result<Response, HttpError> {
    let actor = actor_id(request).await?;
    let key = id(request, "template")?;
    let input: Preview = input(request).await?;
    let row = Db::table(TEMPLATES)?
        .r#where("owner_id", "=", actor)
        .r#where("id", "=", key)
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    if row.try_get::<i64>("revision")? != input.revision {
        return Err(conflict());
    }
    let view = definition(&row.try_get::<String>("draft")?)?.render(&input.values)?;
    if !submit {
        return Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"title":view.title,"body":view.body})),
        );
    }
    let channel = row.try_get::<String>("channel")?;
    send_trial(
        #[cfg(feature = "settings")]
        request,
        actor,
        &channel,
        &view,
    )
    .await?;
    #[cfg(feature = "activitylog")]
    request
        .parts_mut()
        .extensions
        .insert(crate::panel::ActionInfo("test", vec![key]));
    Ok(Response::no_content())
}
#[cfg(feature = "settings")]
async fn trial_grant(request: &mut Request, group: &str) -> Result<(), HttpError> {
    let abilities = crate::panel::abilities(request).await?;
    if crate::settings::abilities(group)
        .iter()
        .all(|grant| abilities.contains(grant))
    {
        Ok(())
    } else {
        Err(openrust::abort(403).into())
    }
}
impl Notification for Rendered {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some("admin.template".into()),
            data: json!({"title":self.title,"body":self.body}),
            read_at: None,
        }))
    }
}

async fn send_trial(
    #[cfg(feature = "settings")] request: &mut Request,
    actor: i64,
    channel: &str,
    view: &Rendered,
) -> Result<(), HttpError> {
    match channel {
        "database" => {
            crate::AdminRecipient(actor)
                .notify(view)
                .await
                .map_err(|_| openrust::abort_with(502, "站内消息投递失败"))?;
        }
        #[cfg(feature = "settings")]
        "mail" => {
            trial_grant(request, "ui_mail").await?;
            let user = openrust::auth::Auth::user(request)
                .await?
                .ok_or(HttpError::NotFound)?;
            let Some(openrust::database::Value::Text(email)) = user.get_auth_attribute("email")?
            else {
                return Err(invalid());
            };
            crate::send_admin_mail(&email, &view.title, &view.body).await?;
        }
        #[cfg(all(feature = "settings", feature = "sms"))]
        "sms" => {
            trial_grant(request, "ui_sms").await?;
            let phone = crate::sms::own_phone(request).await?;
            let settings = crate::sms::current().await?.ok_or_else(conflict)?;
            settings.send_text(&phone, &view.body).await?;
        }
        _ => return Err(conflict()),
    }
    Ok(())
}
