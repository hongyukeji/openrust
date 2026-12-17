//! 部门、岗位和成员分配。应用在资源查询中显式选用部门范围。
use crate::role_api::id;
use openrust::{
    contracts::validation::Validator as _,
    database::query::{Builder, Values},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Db, Validator},
    validation::{Data, RuleSet},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MANAGE: &str = "admin.organization.manage";
const ASSIGNMENTS: &str = "admin_assignments";

/// 按数据所有者列过滤，只返回与当前用户至少同属一个部门的成员记录。
pub fn same_department(
    query: Builder<'static>,
    owner: &str,
    actor: &Value,
) -> Result<Builder<'static>, HttpError> {
    let actor = actor
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| openrust::abort(403))?;
    let mut departments = Db::table(ASSIGNMENTS)?
        .select(["department_id"])
        .r#where("user_id", "=", actor);
    let mut users = Db::table(ASSIGNMENTS)?
        .select(["user_id"])
        .where_in_sub("department_id", &mut departments)?;
    Ok(query.where_in_sub(owner, &mut users)?)
}

pub(super) fn routes(router: &mut Router) {
    router
        .get("/organization/users", users)
        .name("admin.api.organization.users")
        .can(MANAGE, &[]);
    router
        .get("/organization", index)
        .name("admin.api.organization.index")
        .can(MANAGE, &[]);
    router
        .post("/organization/{kind}", save)
        .name("admin.api.organization.create")
        .can(MANAGE, &[]);
    router
        .put("/organization/{kind}/{record}", save)
        .name("admin.api.organization.rename")
        .can(MANAGE, &[]);
    router
        .delete("/organization/{kind}/{record}", remove)
        .name("admin.api.organization.delete")
        .can(MANAGE, &[]);
    let path = "/organization/members/{user}/{department}/{position}";
    router
        .put(path, assign)
        .name("admin.api.organization.assign")
        .can(MANAGE, &[]);
    router
        .delete(path, assign)
        .name("admin.api.organization.detach")
        .can(MANAGE, &[]);
}

fn users(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = openrust::auth::user_id(request)
            .await?
            .and_then(|(id, _)| id.as_i64())
            .ok_or_else(|| openrust::abort(403))?;
        crate::role_api::user_page(request, Db::table("users")?.r#where("id", "<>", actor)).await
    })
}

fn table(request: &Request) -> Result<(&'static str, &'static str), HttpError> {
    match request.route("kind") {
        Some("departments") => Ok(("admin_departments", "department_id")),
        Some("positions") => Ok(("admin_positions", "position_id")),
        _ => Err(HttpError::NotFound),
    }
}

async fn names(table: &str) -> Result<Vec<Value>, HttpError> {
    let mut items = vec![];
    for row in Db::table(table)?
        .order_by_column("name", "asc")
        .get_rows()
        .await?
    {
        items.push(json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?}));
    }
    Ok(items)
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut assignments = vec![];
        if let Some(value) = request.query(Some("user"))? {
            let user = value
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| openrust::abort(422))?;
            for row in Db::table(ASSIGNMENTS)?
                .r#where("user_id", "=", user)
                .order_by_column("department_id", "asc")
                .order_by_column("position_id", "asc")
                .get_rows()
                .await?
            {
                assignments.push(json!({"department":row.try_get::<i64>("department_id")?,"position":row.try_get::<i64>("position_id")?}));
            }
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({
                "departments":names("admin_departments").await?,"positions":names("admin_positions").await?,"assignments":assignments,
            })),
        )
    })
}

fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (table, _) = table(request)?;
        let record = request
            .route("record")
            .map(|_| id(request, "record"))
            .transpose()?;
        let data = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let values = Validator::make(
            Data::new(data)?,
            RuleSet::parse([("name", "required|string|max:100")])?,
        )?
        .validate()
        .await?
        .into_value();
        let name = values["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| openrust::abort(422))?;
        let mut tx = Db::begin_transaction().await?;
        let mut duplicate = tx.table(table).r#where("name", "=", name);
        if let Some(record) = record {
            duplicate = duplicate.r#where("id", "!=", record);
        }
        if duplicate.exists().await? {
            return Err(openrust::abort(409).into());
        }
        let values = Values::new().set("name", name.to_owned());
        let (status, record) = if let Some(record) = record {
            if tx
                .table(table)
                .r#where("id", "=", record)
                .lock_for_update()
                .first_row()
                .await?
                .is_none()
            {
                return Err(HttpError::NotFound);
            }
            tx.table(table)
                .r#where("id", "=", record)
                .update(values)
                .await?;
            (StatusCode::OK, record)
        } else {
            (
                StatusCode::CREATED,
                tx.table(table).insert_get_id(values, "id").await?,
            )
        };
        tx.commit().await?;
        Response::json(status, ApiResult::success(json!({"id":record})))
    })
}

fn remove(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (table, key) = table(request)?;
        let record = id(request, "record")?;
        let mut tx = Db::begin_transaction().await?;
        if tx
            .table(table)
            .r#where("id", "=", record)
            .lock_for_update()
            .first_row()
            .await?
            .is_none()
        {
            return Err(HttpError::NotFound);
        }
        if tx
            .table(ASSIGNMENTS)
            .r#where(key, "=", record)
            .exists()
            .await?
        {
            return Err(openrust::abort(409).into());
        }
        tx.table(table).r#where("id", "=", record).delete().await?;
        tx.commit().await?;
        Ok(Response::no_content())
    })
}

fn assign(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = id(request, "user")?;
        let department = id(request, "department")?;
        let position = id(request, "position")?;
        let actor = openrust::auth::user_id(request)
            .await?
            .and_then(|(id, _)| id.as_i64())
            .ok_or_else(|| openrust::abort(403))?;
        if actor == user {
            return Err(openrust::abort(403).into());
        }
        let mut tx = Db::begin_transaction().await?;
        for (table, record) in [
            ("admin_departments", department),
            ("admin_positions", position),
            ("users", user),
        ] {
            if tx
                .table(table)
                .select(["id"])
                .r#where("id", "=", record)
                .lock_for_update()
                .first_row()
                .await?
                .is_none()
            {
                return Err(HttpError::NotFound);
            }
        }
        if request.method() == "DELETE" {
            tx.table(ASSIGNMENTS)
                .r#where("user_id", "=", user)
                .r#where("department_id", "=", department)
                .r#where("position_id", "=", position)
                .delete()
                .await?;
        } else {
            tx.table(ASSIGNMENTS)
                .insert_or_ignore(&[BTreeMap::from([
                    ("user_id".into(), user.into()),
                    ("department_id".into(), department.into()),
                    ("position_id".into(), position.into()),
                ])])
                .await?;
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}
