//! 组织、部门、岗位和成员分配。应用在资源查询中显式选用部门范围。
use crate::role_api::{begin_access_change, conflict, id};
use openrust::{
    contracts::validation::Validator as _,
    database::{
        Transaction,
        query::{Builder, Values},
    },
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Db, Validator},
    validation::{Data, RuleSet},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MANAGE: &str = "admin.organization.manage";
const ASSIGNMENTS: &str = "admin_assignments";

pub(crate) fn routes(router: &mut Router) {
    router
        .put("/organization/companies/{record}/default", set_default)
        .name("admin.api.organization.default")
        .can(MANAGE, &[]);
    router
        .put("/organization/{kind}/{record}/status", status)
        .name("admin.api.organization.status")
        .can(MANAGE, &[]);
    router
        .put("/organization/departments/{record}/leader", leader::<false>)
        .name("admin.api.organization.leader")
        .can(MANAGE, &[]);
    router
        .put("/organization/companies/{record}/leader", leader::<true>)
        .name("admin.api.organization.company_leader")
        .can(MANAGE, &[]);
    router
        .get("/organization/{kind}/{record}/members", roster)
        .name("admin.api.organization.roster")
        .can(MANAGE, &[]);
    router
        .get("/organization/users", users)
        .name("admin.api.organization.users")
        .can(MANAGE, &[]);
    router
        .put("/organization/users/{user}/primary", primary)
        .name("admin.api.organization.primary")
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
        .patch(path, assign)
        .name("admin.api.organization.transfer")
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
        let mut query = Db::table("users")?.r#where("id", "<>", actor);
        if let Some(filter) = request.query(Some("assignment"))? {
            query = filter_members(query, &catalog().await?, &filter)?;
        }
        match request.query(Some("with_assignments"))? {
            None => crate::role_api::user_page(request, query).await,
            Some(value) if value == "1" => crate::role_api::assignment_page(request, query).await,
            _ => Err(openrust::abort(422).into()),
        }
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
    let mut query = Db::table(table)?;
    if table == "admin_departments" {
        query = query.order_by_column("sort_order", "asc");
    }
    for row in query
        .order_by_column("name", "asc")
        .order_by_column("id", "asc")
        .get_rows()
        .await?
    {
        let mut item =
            json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?});
        if table == "admin_departments" {
            item["parent_id"] = json!(row.try_get::<i64>("parent_id")?);
            item["sort_order"] = json!(row.try_get::<i64>("sort_order")?);
        }
        if table != "admin_positions" {
            item["leader_id"] = json!(row.try_get::<i64>("leader_id")?);
        }
        item["enabled"] = json!(row.try_get::<i64>("enabled")? != 0);
        if table == "admin_organizations" {
            item["is_default"] = json!(row.try_get::<i64>("is_default")? != 0);
            let code = row.try_get::<String>("code")?;
            item["code"] = json!(if code.is_empty() {
                format!("org-{}", item["id"])
            } else {
                code
            });
        }
        if table == "admin_positions" {
            let code = row.try_get::<Option<String>>("code")?;
            item["code"] = json!(code.unwrap_or_else(|| format!("pos-{}", item["id"])));
            if row.try_get::<i64>("department_id")? == 0 {
                item["shared_organization_id"] =
                    json!(row.try_get::<i64>("shared_organization_id")?);
            }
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

pub(crate) async fn catalog() -> Result<Value, HttpError> {
    Ok(
        json!({"companies":names("admin_organizations").await?,"departments":names("admin_departments").await?,"positions":names("admin_positions").await?}),
    )
}

pub(crate) fn filter_members(
    mut users: openrust::database::query::Builder<'static>,
    catalog: &Value,
    filter: &Value,
) -> Result<openrust::database::query::Builder<'static>, HttpError> {
    let (kind, value) = filter
        .as_str()
        .and_then(|s| s.split_once(':'))
        .ok_or_else(|| openrust::abort(422))?;
    let key = value
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| openrust::abort(422))?;
    let items = catalog[kind]
        .as_array()
        .ok_or_else(|| openrust::abort(422))?;
    let node = items
        .iter()
        .find(|item| item["id"] == key)
        .ok_or_else(|| openrust::abort(422))?;
    let mut jobs = Db::table(ASSIGNMENTS)?.select(["user_id"]);
    match kind {
        "positions" => jobs = jobs.r#where("position_id", "=", key),
        "companies" => {
            let mut departments =
                Db::table("admin_departments")?
                    .select(["id"])
                    .r#where("organization_id", "=", key);
            jobs = jobs.where_in_sub("department_id", &mut departments)?;
        }
        "departments" => {
            let mut children = BTreeMap::<i64, Vec<i64>>::new();
            for item in items
                .iter()
                .filter(|d| d["organization_id"] == node["organization_id"])
            {
                if let (Some(parent), Some(id)) = (item["parent_id"].as_i64(), item["id"].as_i64())
                {
                    children.entry(parent).or_default().push(id);
                }
            }
            let mut pending = vec![key];
            let mut ids = std::collections::BTreeSet::new();
            while let Some(id) = pending.pop() {
                if ids.insert(id) {
                    pending.extend(children.remove(&id).unwrap_or_default());
                }
            }
            jobs = jobs.where_in("department_id", ids.into_iter().map(Into::into).collect());
        }
        _ => return Err(openrust::abort(422).into()),
    }
    users = users.where_in_sub("users.id", &mut jobs)?;
    Ok(users)
}

pub(crate) async fn assignments(ids: Vec<i64>) -> Result<BTreeMap<i64, Vec<Value>>, HttpError> {
    let mut result = BTreeMap::<i64, Vec<Value>>::new();
    if !ids.is_empty() {
        for row in Db::table(ASSIGNMENTS)?
            .where_in("user_id", ids.into_iter().map(Into::into).collect())
            .order_by_column("department_id", "asc")
            .order_by_column("position_id", "asc")
            .get_rows()
            .await?
        {
            result
                .entry(row.try_get("user_id")?)
                .or_default()
                .push(json!({
                    "department":row.try_get::<i64>("department_id")?,
                    "position":row.try_get::<i64>("position_id")?,
                    "primary":row.try_get::<Option<i64>>("is_primary")? == Some(1),
                }));
        }
    }
    Ok(result)
}

fn with_departments(jobs: Builder<'_>) -> Builder<'_> {
    jobs.join_columns(
        "admin_departments",
        "admin_departments.id",
        "=",
        "admin_assignments.department_id",
    )
}

fn roster(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (table, column) = table(request)?;
        let record = id(request, "record")?;
        if !Db::table(table)?
            .r#where("id", "=", record)
            .exists()
            .await?
        {
            return Err(HttpError::NotFound);
        }
        // 只读名册包含操作人本人，用子查询避免同部门多岗重复。
        let mut jobs = Db::table(ASSIGNMENTS)?.select(["user_id"]);
        jobs = if table == "admin_organizations" {
            with_departments(jobs).r#where("admin_departments.organization_id", "=", record)
        } else {
            jobs.r#where(column, "=", record)
        };
        let members = Db::table("users")?.where_in_sub("id", &mut jobs)?;
        crate::role_api::user_page(request, members).await
    })
}

async fn member_counts(data: &mut Value, kind: &str, column: &str) -> Result<(), HttpError> {
    let mut counts = BTreeMap::new();
    let mut users = Db::table("users")?.select(["id"]);
    let mut jobs = Db::table(ASSIGNMENTS)?;
    if kind == "companies" {
        jobs = with_departments(jobs);
    }
    for row in jobs
        .where_in_sub("user_id", &mut users)?
        .select([column])
        .select_raw("COUNT(DISTINCT user_id) AS members", vec![])
        .group_by([column])
        .get_rows()
        .await?
    {
        counts.insert(row.try_get::<i64>(column)?, row.try_get::<i64>("members")?);
    }
    if let Some(items) = data[kind].as_array_mut() {
        for item in items {
            item["members"] = json!(
                item["id"]
                    .as_i64()
                    .and_then(|id| counts.get(&id))
                    .copied()
                    .unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn set_default(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let target = id(request, "record")?;
        let body = request.json_field(None).await?.unwrap_or_default();
        let original = body["original"]
            .as_i64()
            .filter(|v| *v > 0 && body.as_object().is_some_and(|o| o.len() == 1))
            .ok_or_else(|| openrust::abort(422))?;
        let mut tx = begin_access_change().await?;
        let rows = tx
            .table("admin_organizations")
            .where_in("id", vec![original.into(), target.into()])
            .order_by_column("id", "asc")
            .lock_for_update()
            .get_rows()
            .await?;
        let mut valid = false;
        let mut enabled = None;
        for row in rows {
            let key = row.try_get::<i64>("id")?;
            if key == original {
                valid = row.try_get::<i64>("is_default")? == 1;
            }
            if key == target {
                enabled = Some(row.try_get::<i64>("enabled")? == 1);
            }
        }
        if !enabled.ok_or(HttpError::NotFound)? || !valid {
            return Err(openrust::abort(409).into());
        }
        for (key, value) in [(original, 0_i64), (target, 1_i64)] {
            tx.table("admin_organizations")
                .r#where("id", "=", key)
                .update(Values::new().set("is_default", value))
                .await?;
        }
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                "set_default",
                vec![original, target],
            ));
        Ok(Response::no_content())
    })
}

fn status(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (target, key) = table(request)?;
        let record = id(request, "record")?;
        let body = request.json_field(None).await?.unwrap_or_default();
        let enabled = body["enabled"]
            .as_bool()
            .filter(|_| body.as_object().is_some_and(|v| v.len() == 1))
            .ok_or_else(|| openrust::abort(422))?;
        let mut tx = begin_access_change().await?;
        let row = tx
            .table(target)
            .r#where("id", "=", record)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        // 禁止静默撤销任职或改变角色范围。岗位定义保留，重新启用后可继续分配。
        if !enabled {
            if target == "admin_organizations" && row.try_get::<i64>("is_default")? != 0 {
                return Err(openrust::abort(409).into());
            }
            if target != "admin_positions" && row.try_get::<i64>("leader_id")? != 0 {
                return Err(openrust::abort(409).into());
            }
            let references: &[(&str, &str)] = match target {
                "admin_organizations" => &[
                    ("admin_departments", key),
                    ("admin_positions", "shared_organization_id"),
                ],
                "admin_positions" => &[(ASSIGNMENTS, key)],
                _ => &[
                    ("admin_departments", "parent_id"),
                    (ASSIGNMENTS, "department_id"),
                    ("admin_scope_departments", "department_id"),
                ],
            };
            for &(table, column) in references {
                if tx
                    .table(table)
                    .r#where(column, "=", record)
                    .exists()
                    .await?
                {
                    return Err(openrust::abort(409).into());
                }
            }
        }
        tx.table(target)
            .r#where("id", "=", record)
            .update(Values::new().set("enabled", i64::from(enabled)))
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                match (target, enabled) {
                    ("admin_organizations", true) => "enable_company",
                    ("admin_organizations", false) => "disable_company",
                    ("admin_positions", true) => "enable_position",
                    ("admin_positions", false) => "disable_position",
                    (_, true) => "enable",
                    (_, false) => "disable",
                },
                vec![record],
            ));
        Ok(Response::no_content())
    })
}

fn leader<const COMPANY: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let table = if COMPANY {
            "admin_organizations"
        } else {
            "admin_departments"
        };
        let record = id(request, "record")?;
        let data = request.json_field(None).await?.unwrap_or_default();
        let number = |key: &str| {
            data[key]
                .as_i64()
                .filter(|v| *v >= 0)
                .ok_or_else(|| openrust::abort(422))
        };
        let target = number("leader_id")?;
        let original = number("original")?;
        if data.as_object().is_none_or(|obj| obj.len() != 2) {
            return Err(openrust::abort(422).into());
        }
        let mut tx = begin_access_change().await?;
        // 与撤销任职共用组织或部门行锁，避免交接期间失去最后的任职。
        let current = tx
            .table(table)
            .r#where("id", "=", record)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if current.try_get::<i64>("leader_id")? != original {
            return Err(openrust::abort(409).into());
        }
        if target != 0 && current.try_get::<i64>("enabled")? == 0 {
            return Err(openrust::abort(409).into());
        }
        if target != 0 {
            let jobs = tx
                .table(ASSIGNMENTS)
                .join_columns("users", "users.id", "=", "admin_assignments.user_id")
                .r#where("users.id", "=", target);
            let jobs = if COMPANY {
                with_departments(jobs).r#where("admin_departments.organization_id", "=", record)
            } else {
                jobs.r#where("admin_assignments.department_id", "=", record)
            };
            if !jobs.exists().await? {
                return Err(openrust::abort(422).into());
            }
        }
        tx.table(table)
            .r#where("id", "=", record)
            .update(Values::new().set("leader_id", target))
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                if target == 0 {
                    "clear_leader"
                } else {
                    "set_leader"
                },
                vec![original, target]
                    .into_iter()
                    .filter(|id| *id > 0)
                    .collect(),
            ));
        Ok(Response::no_content())
    })
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut data = catalog().await?;
        let mut ids = Db::table("admin_departments")?
            .select(["leader_id"])
            .r#where("leader_id", ">", 0_i64);
        let mut company_ids = Db::table("admin_organizations")?
            .select(["leader_id"])
            .r#where("leader_id", ">", 0_i64);
        let mut leaders = BTreeMap::new();
        for row in Db::table("users")?
            .select(["id", "name"])
            .where_in_sub("id", &mut ids)?
            .or_where_in_sub("id", &mut company_ids)?
            .get_rows()
            .await?
        {
            leaders.insert(row.try_get::<i64>("id")?, row.try_get::<String>("name")?);
        }
        for kind in ["companies", "departments"] {
            for d in data[kind].as_array_mut().into_iter().flatten() {
                d["leader_name"] = json!(d["leader_id"].as_i64().and_then(|id| leaders.get(&id)));
            }
        }
        member_counts(&mut data, "companies", "organization_id").await?;
        member_counts(&mut data, "departments", "department_id").await?;
        member_counts(&mut data, "positions", "position_id").await?;
        data["assignments"] = json!([]);
        if let Some(value) = request.query(Some("user"))? {
            let user = value
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| openrust::abort(422))?;
            data["assignments"] = json!(
                assignments(vec![user])
                    .await?
                    .remove(&user)
                    .unwrap_or_default()
            );
        }
        Response::json(StatusCode::OK, ApiResult::success(data))
    })
}

fn position_code(
    value: &Value,
    record: Option<i64>,
) -> Result<openrust::database::Value, HttpError> {
    use openrust::database::Value as DbValue;
    if value.is_null() {
        return Ok(DbValue::Null);
    }
    let code = value
        .as_str()
        .ok_or_else(|| openrust::abort(422))?
        .trim()
        .to_ascii_lowercase();
    if code.is_empty() || record.is_some_and(|id| code == format!("pos-{id}")) {
        return Ok(DbValue::Null);
    }
    if code.starts_with("pos-") || !crate::dictionary::valid_code(&code) {
        return Err(openrust::abort(422).into());
    }
    Ok(code.into())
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
                    && !(table == "admin_positions" && k == "code")
                    && !(table == "admin_departments"
                        && matches!(k.as_str(), "parent_id" | "sort_order"))
                    && relation.is_none_or(|(_, key)| key != k)
            })
        }) {
            return Err(openrust::abort(422).into());
        }
        let code = data
            .get("code")
            .map(|value| position_code(value, record))
            .transpose()?;
        let sort = data
            .get("sort_order")
            .map(|value| {
                value
                    .as_i64()
                    .filter(|v| (0..=999999).contains(v))
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?;
        let superior = data
            .get("parent_id")
            .map(|v| {
                v.as_i64()
                    .filter(|id| *id >= 0)
                    .ok_or_else(|| openrust::abort(422))
            })
            .transpose()?;
        let mut requested = relation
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
        let mut tx = begin_access_change().await?;
        let mut values = Values::new().set("name", name.to_owned());
        if let Some(code) = code {
            values = values.set("code", code);
        }
        if record.is_none() && requested.is_none() && relation.is_some() {
            let default = tx
                .table("admin_organizations")
                .r#where("is_default", "=", 1_i64)
                .r#where("enabled", "=", 1_i64)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or_else(|| openrust::abort(409))?
                .try_get::<i64>("id")?;
            if table == "admin_departments" {
                requested = Some(default);
            } else {
                // 旧客户端创建无部门岗位时，限定在创建时的默认组织内共享。
                values = values.set("shared_organization_id", default);
            }
        } else if let (Some((parent_table, _)), Some(id)) = (relation, requested) {
            let parent = tx
                .table(parent_table)
                .r#where("id", "=", id)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?;
            if parent.try_get::<i64>("enabled")? == 0 {
                return Err(openrust::abort(409).into());
            }
        }
        // 与多级分类相同，按主键顺序锁定拓扑，再校验移动后的祖先链。
        let mut departments = BTreeMap::new();
        if table == "admin_departments" {
            for row in tx
                .table(table)
                .select(["id", "organization_id", "parent_id", "enabled"])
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
                        row.try_get::<i64>("enabled")? != 0,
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
        if let Some(sort) = sort {
            values = values.set("sort_order", sort);
        }
        if let Some((_, key)) = relation {
            let previous = existing
                .as_ref()
                .map(|row| row.try_get::<i64>(key))
                .transpose()?
                .unwrap_or(0);
            let target = requested.unwrap_or(previous);
            if table == "admin_positions" && target != 0 {
                values = values.set("shared_organization_id", 0_i64);
            }
            if table == "admin_departments" {
                let parent_id = superior
                    .or_else(|| record.and_then(|id| departments.get(&id).map(|d| d.1)))
                    .unwrap_or(0);
                let mut cursor = parent_id;
                let mut visited = std::collections::BTreeSet::new();
                while cursor != 0 {
                    let &(organization, next, enabled) = departments
                        .get(&cursor)
                        .ok_or_else(|| openrust::abort(422))?;
                    if !enabled {
                        return Err(openrust::abort(409).into());
                    }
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
                if table == "admin_positions" {
                    if tx
                        .table(ASSIGNMENTS)
                        .r#where("position_id", "=", id)
                        .r#where("department_id", "<>", target)
                        .lock_for_update()
                        .first_row()
                        .await?
                        .is_some()
                    {
                        return Err(openrust::abort(409).into());
                    }
                } else if previous != 0 {
                    // 跨组织移动不能让指定部门授权跟着原主键进入另一组织。
                    for reference in [ASSIGNMENTS, "admin_scope_departments"] {
                        if tx
                            .table(reference)
                            .r#where("department_id", "=", id)
                            .lock_for_update()
                            .first_row()
                            .await?
                            .is_some()
                        {
                            return Err(openrust::abort(409).into());
                        }
                    }
                }
            }
            values = values.set(key, target);
        }
        // 由唯一索引按数据库的排序规则原子判重，包含并发创建、改名和移动。
        let (status, record) = if let Some(record) = record {
            tx.table(table)
                .r#where("id", "=", record)
                .update(values)
                .await
                .map_err(conflict)?;
            (StatusCode::OK, record)
        } else {
            (
                StatusCode::CREATED,
                tx.table(table)
                    .insert_get_id(values, "id")
                    .await
                    .map_err(conflict)?,
            )
        };
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        if table == "admin_positions" {
            let action = if existing.is_some() {
                "update_position"
            } else {
                "create_position"
            };
            request
                .parts_mut()
                .extensions
                .insert(crate::panel::ActionInfo(action, vec![record]));
        } else if table == "admin_departments" {
            let action = match departments.get(&record) {
                None => "create_department",
                Some((org, parent, _))
                    if requested.is_some_and(|id| id != *org)
                        || superior.is_some_and(|id| id != *parent) =>
                {
                    "move_department"
                }
                _ => "update_department",
            };
            request
                .parts_mut()
                .extensions
                .insert(crate::panel::ActionInfo(action, vec![record]));
        }
        Response::json(status, ApiResult::success(json!({"id":record})))
    })
}

fn remove(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (table, key) = table(request)?;
        let record = id(request, "record")?;
        let mut tx = begin_access_change().await?;
        let row = tx
            .table(table)
            .r#where("id", "=", record)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if table != "admin_positions" && row.try_get::<i64>("leader_id")? != 0 {
            return Err(openrust::abort(409).into());
        }
        if table == "admin_organizations"
            && (row.try_get::<i64>("is_default")? != 0
                || tx
                    .table("admin_positions")
                    .r#where("shared_organization_id", "=", record)
                    .exists()
                    .await?)
        {
            return Err(openrust::abort(409).into());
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

#[derive(Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    department: i64,
    position: i64,
}

fn assignment_value(input: &Value) -> Result<Option<Assignment>, HttpError> {
    if input.is_null() {
        return Ok(None);
    }
    let value: Assignment =
        serde_json::from_value(input.clone()).map_err(|_| openrust::abort(422))?;
    if value.department <= 0 || value.position <= 0 {
        return Err(openrust::abort(422).into());
    }
    Ok(Some(value))
}

async fn other_user(request: &mut Request) -> Result<i64, HttpError> {
    let user = id(request, "user")?;
    let actor = openrust::auth::user_id(request)
        .await?
        .and_then(|(id, _)| id.as_i64())
        .ok_or_else(|| openrust::abort(403))?;
    if actor == user {
        return Err(openrust::abort(403).into());
    }
    Ok(user)
}

fn primary(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = other_user(request).await?;
        let data = request.json_field(None).await?.unwrap_or_default();
        if !data.as_object().is_some_and(|map| {
            map.len() == 2 && map.contains_key("original") && map.contains_key("primary")
        }) {
            return Err(openrust::abort(422).into());
        }
        let original = assignment_value(&data["original"])?;
        let next = assignment_value(&data["primary"])?;
        if next == original {
            return Err(openrust::abort(422).into());
        }
        let mut tx = begin_access_change().await?;
        // 任职增删、调岗均先锁定用户再写任职；即使首次指定主职也有同一把锁。
        tx.table("users")
            .r#where("id", "=", user)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let mut current = None;
        let mut found = next.is_none();
        for row in tx
            .table(ASSIGNMENTS)
            .r#where("user_id", "=", user)
            .lock_for_update()
            .get_rows()
            .await?
        {
            let job = Assignment {
                department: row.try_get("department_id")?,
                position: row.try_get("position_id")?,
            };
            if row.try_get::<Option<i64>>("is_primary")? == Some(1) {
                current = Some(job);
            }
            found |= next == Some(job);
        }
        if current != original || !found {
            return Err(openrust::abort(409).into());
        }
        if current.is_some() {
            tx.table(ASSIGNMENTS)
                .r#where("user_id", "=", user)
                .r#where("is_primary", "=", 1_i64)
                .update(Values::new().set("is_primary", openrust::database::Value::Null))
                .await?;
        }
        if let Some(job) = next {
            tx.table(ASSIGNMENTS)
                .r#where("user_id", "=", user)
                .r#where("department_id", "=", job.department)
                .r#where("position_id", "=", job.position)
                .update(Values::new().set("is_primary", 1_i64))
                .await
                .map_err(conflict)?;
        }
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                match (original, next) {
                    (_, None) => "clear_primary",
                    (None, _) => "set_primary",
                    _ => "change_primary",
                },
                original
                    .into_iter()
                    .chain(next)
                    .flat_map(|j| [j.department, j.position])
                    .collect(),
            ));
        Ok(Response::no_content())
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Destination {
    organization: i64,
    department: i64,
    position: i64,
}

// 同一成员的任职变更按组织、部门、岗位、用户顺序锁定。双向调岗也按主键升序取锁。
async fn lock_assignment_nodes(
    tx: &mut Transaction,
    table: &'static str,
    first: i64,
    second: i64,
) -> Result<BTreeMap<i64, openrust::database::Row>, HttpError> {
    let mut rows = BTreeMap::new();
    for key in BTreeSet::from([first, second]) {
        let row = tx
            .table(table)
            .r#where("id", "=", key)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        rows.insert(key, row);
    }
    Ok(rows)
}

fn assign(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = other_user(request).await?;
        let department = id(request, "department")?;
        let position = id(request, "position")?;
        let transfer = request.method() == "PATCH";
        let removing = request.method() != "PUT";
        let destination = if transfer {
            let next: Destination =
                serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                    .map_err(|_| openrust::abort(422))?;
            if next.organization <= 0
                || next.department <= 0
                || next.position <= 0
                || (next.department, next.position) == (department, position)
            {
                return Err(openrust::abort(422).into());
            }
            Some(next)
        } else {
            None
        };
        // 先定位原组织，取得部门锁后复核，避免与跨组织移动形成反向锁序。
        let company = if removing {
            Some(
                Db::table("admin_departments")?
                    .use_write_pdo()
                    .r#where("id", "=", department)
                    .first_row()
                    .await?
                    .ok_or(HttpError::NotFound)?
                    .try_get::<i64>("organization_id")?,
            )
        } else {
            None
        };
        let mut tx = begin_access_change().await?;
        let company_leader = if let Some(company) = company {
            tx.table("admin_organizations")
                .r#where("id", "=", company)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?
                .try_get::<i64>("leader_id")?
                == user
        } else {
            false
        };
        let next_department = destination.as_ref().map_or(department, |v| v.department);
        let next_position = destination.as_ref().map_or(position, |v| v.position);
        let departments =
            lock_assignment_nodes(&mut tx, "admin_departments", department, next_department)
                .await?;
        let positions =
            lock_assignment_nodes(&mut tx, "admin_positions", position, next_position).await?;
        tx.table("users")
            .r#where("id", "=", user)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let organization = departments[&department].try_get::<i64>("organization_id")?;
        let is_leader = departments[&department].try_get::<i64>("leader_id")? == user;
        if company.is_some_and(|key| key != organization) {
            return Err(openrust::abort(409).into());
        }
        if request.method() != "DELETE" {
            let department_row = &departments[&next_department];
            let position_row = &positions[&next_position];
            let target_company = department_row.try_get::<i64>("organization_id")?;
            if department_row.try_get::<i64>("enabled")? == 0
                || position_row.try_get::<i64>("enabled")? == 0
                || destination
                    .as_ref()
                    .is_some_and(|v| v.organization != target_company)
            {
                return Err(openrust::abort(409).into());
            }
            let bound = position_row.try_get::<i64>("department_id")?;
            if (bound == 0
                && position_row.try_get::<i64>("shared_organization_id")? != target_company)
                || (bound != 0 && bound != next_department)
            {
                return Err(openrust::abort(422).into());
            }
        }
        if removing {
            let source = tx
                .table(ASSIGNMENTS)
                .r#where("user_id", "=", user)
                .r#where("department_id", "=", department)
                .r#where("position_id", "=", position);
            if transfer {
                let changes = Values::new()
                    .set("department_id", next_department)
                    .set("position_id", next_position);
                if source.update(changes).await.map_err(conflict)? != 1 {
                    return Err(openrust::abort(409).into());
                }
            } else {
                source.delete().await?;
            }
            // 用变更后的事务视图核对负责人，允许留在原组织或部门的调岗。
            if company_leader
                && !with_departments(tx.table(ASSIGNMENTS))
                    .r#where("admin_departments.organization_id", "=", organization)
                    .r#where("user_id", "=", user)
                    .exists()
                    .await?
            {
                return Err(openrust::abort(409).into());
            }
            if is_leader
                && !tx
                    .table(ASSIGNMENTS)
                    .r#where("user_id", "=", user)
                    .r#where("department_id", "=", department)
                    .exists()
                    .await?
            {
                return Err(openrust::abort(409).into());
            }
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
        #[cfg(feature = "activitylog")]
        if let Some(next) = destination {
            request
                .parts_mut()
                .extensions
                .insert(crate::panel::ActionInfo(
                    "transfer_assignment",
                    vec![next.organization, next.department, next.position],
                ));
        }
        Ok(Response::no_content())
    })
}
