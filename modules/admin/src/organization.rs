//! 组织、部门、岗位和成员分配。应用在资源查询中显式选用部门范围。
use crate::role_api::id;
use openrust::{
    contracts::validation::Validator as _,
    database::query::Values,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Db, Validator},
    validation::{Data, RuleSet},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MANAGE: &str = "admin.organization.manage";
const ASSIGNMENTS: &str = "admin_assignments";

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
        Some("companies") => Ok(("admin_organizations", "organization_id")),
        Some("departments") => Ok(("admin_departments", "department_id")),
        Some("positions") => Ok(("admin_positions", "position_id")),
        _ => Err(HttpError::NotFound),
    }
}

fn parent(table: &str) -> Option<(&'static str, &'static str)> {
    match table {
        "admin_departments" => Some(("admin_organizations", "organization_id")),
        "admin_positions" => Some(("admin_departments", "department_id")),
        _ => None,
    }
}

async fn names(table: &str) -> Result<Vec<Value>, HttpError> {
    let mut items = vec![];
    for row in Db::table(table)?
        .order_by_column("name", "asc")
        .get_rows()
        .await?
    {
        let mut item =
            json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?});
        if table == "admin_departments" {
            item["parent_id"] = json!(row.try_get::<i64>("parent_id")?);
        }
        if let Some((_, key)) = parent(table) {
            let id = row.try_get::<i64>(key)?;
            if id > 0 {
                item[key] = json!(id);
            }
        }
        items.push(item);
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
                "companies":names("admin_organizations").await?,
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
        let relation = parent(table);
        if data.as_object().is_none_or(|obj| {
            obj.keys().any(|k| {
                k != "name"
                    && !(table == "admin_departments" && k == "parent_id")
                    && relation.is_none_or(|(_, key)| key != k)
            })
        }) {
            return Err(openrust::abort(422).into());
        }
        let superior = data
            .get("parent_id")
            .map(|v| {
                v.as_i64()
                    .filter(|id| *id >= 0)
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?;
        let requested = relation
            .and_then(|(_, key)| data.get(key))
            .map(|value| {
                value
                    .as_i64()
                    .filter(|v| *v > 0)
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?;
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
        if let (Some((parent_table, _)), Some(id)) = (relation, requested)
            && tx
                .table(parent_table)
                .r#where("id", "=", id)
                .lock_for_update()
                .first_row()
                .await?
                .is_none()
        {
            return Err(HttpError::NotFound);
        }
        // 与多级分类相同，按主键顺序锁定拓扑，再校验移动后的祖先链。
        let mut departments = BTreeMap::new();
        if table == "admin_departments" {
            for row in tx
                .table(table)
                .select(["id", "organization_id", "parent_id"])
                .order_by_column("id", "asc")
                .lock_for_update()
                .get_rows()
                .await?
            {
                departments.insert(
                    row.try_get::<i64>("id")?,
                    (
                        row.try_get::<i64>("organization_id")?,
                        row.try_get::<i64>("parent_id")?,
                    ),
                );
            }
        }
        let existing = if let Some(id) = record {
            Some(
                tx.table(table)
                    .r#where("id", "=", id)
                    .lock_for_update()
                    .first_row()
                    .await?
                    .ok_or(HttpError::NotFound)?,
            )
        } else {
            None
        };
        let mut scope = None;
        let mut values = Values::new().set("name", name.to_owned());
        if let Some((_, key)) = relation {
            let previous = existing
                .as_ref()
                .map(|row| row.try_get::<i64>(key))
                .transpose()?
                .unwrap_or(0);
            let target = requested.unwrap_or(previous);
            if table == "admin_departments" {
                let parent_id = superior
                    .or_else(|| record.and_then(|id| departments.get(&id).map(|d| d.1)))
                    .unwrap_or(0);
                let mut cursor = parent_id;
                let mut visited = std::collections::BTreeSet::new();
                while cursor != 0 {
                    let &(organization, next) = departments
                        .get(&cursor)
                        .ok_or_else(|| openrust::abort(422))?;
                    if target == 0
                        || organization != target
                        || Some(cursor) == record
                        || !visited.insert(cursor)
                    {
                        return Err(openrust::abort(422).into());
                    }
                    cursor = next;
                }
                if previous != target
                    && record.is_some_and(|id| departments.values().any(|d| d.1 == id))
                {
                    return Err(openrust::abort(409).into());
                }
                values = values.set("parent_id", parent_id);
            }
            if let Some(id) = record
                && previous != target
            {
                let conflict = if table == "admin_positions" {
                    tx.table(ASSIGNMENTS)
                        .r#where("position_id", "=", id)
                        .r#where("department_id", "<>", target)
                        .lock_for_update()
                        .first_row()
                        .await?
                        .is_some()
                } else {
                    previous != 0
                        && tx
                            .table(ASSIGNMENTS)
                            .r#where("department_id", "=", id)
                            .lock_for_update()
                            .first_row()
                            .await?
                            .is_some()
                };
                if conflict {
                    return Err(openrust::abort(409).into());
                }
            }
            scope = Some((key, target));
            values = values.set(key, target);
        }
        let mut duplicate = tx.table(table).r#where("name", "=", name);
        if let Some((key, target)) = scope {
            duplicate = duplicate.r#where(key, "=", target);
        }
        if let Some(record) = record {
            duplicate = duplicate.r#where("id", "!=", record);
        }
        if duplicate.exists().await? {
            return Err(openrust::abort(409).into());
        }
        let (status, record) = if let Some(record) = record {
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
        if table == "admin_departments"
            && tx
                .table(table)
                .r#where("parent_id", "=", record)
                .lock_for_update()
                .first_row()
                .await?
                .is_some()
        {
            return Err(openrust::abort(409).into());
        }
        let references: &[&str] = match table {
            "admin_organizations" => &["admin_departments"],
            "admin_departments" => &["admin_positions", ASSIGNMENTS, "admin_scope_departments"],
            _ => &[ASSIGNMENTS],
        };
        for child in references {
            if tx
                .table(child)
                .r#where(key, "=", record)
                .lock_for_update()
                .first_row()
                .await?
                .is_some()
            {
                return Err(openrust::abort(409).into());
            }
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
        let mut grouped = false;
        for (table, record) in [
            ("admin_departments", department),
            ("admin_positions", position),
            ("users", user),
        ] {
            let row = tx
                .table(table)
                .r#where("id", "=", record)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?;
            if table == "admin_departments" {
                grouped = row.try_get::<i64>("organization_id")? > 0;
            }
            if table == "admin_positions" && request.method() == "PUT" {
                let bound = row.try_get::<i64>("department_id")?;
                if (grouped || bound != 0) && bound != department {
                    return Err(openrust::abort(422).into());
                }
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
