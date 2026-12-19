//! 角色数据范围。管理端只接受已登记资源和固定策略，不接受表名、字段或 SQL。
use crate::role_api::{actor_id, administrator, id, user_page};
use crate::{
    organization::{permitted_owners, supports_department_tree},
    panel::Registry,
};
use openrust::{
    database::Transaction,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Db, Gate},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const RULES: &str = "admin_data_scopes";
const LINKS: &str = "admin_scope_departments";
const MANAGE: &str = "admin.roles.manage";
pub(super) fn routes(router: &mut Router) {
    router
        .get("/roles/scopes", index)
        .name("admin.api.scopes.index")
        .can(MANAGE, &[]);
    router
        .put("/roles/{role}/scopes", save)
        .name("admin.api.scopes.save")
        .can(MANAGE, &[]);
    router
        .get("/roles/scopes/users", users)
        .name("admin.api.scopes.users")
        .can(MANAGE, &[]);
    router
        .get("/roles/scopes/preview/{user}", preview)
        .name("admin.api.scopes.preview")
        .can(MANAGE, &[]);
    router
        .post("/roles/scopes/effective/{user}", effective)
        .name("admin.api.scopes.effective")
        .can(MANAGE, &[]);
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Effective {
    resource: String,
    operation: String,
}

fn effective(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        authorized(request).await?.commit().await?;
        let user = id(request, "user")?;
        let input: Effective =
            serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                .map_err(|_| openrust::abort(422))?;
        let data = App::make::<Registry>()
            .await?
            .scope_counts(request, &input.resource, user, &input.operation)
            .await?;
        Ok(Response::json(StatusCode::OK, ApiResult::success(data))?
            .with_header("cache-control", "private, no-store"))
    })
}

async fn authorized(request: &mut Request) -> Result<Transaction, HttpError> {
    let actor = actor_id(request).await?;
    let mut tx = if request.method() == "PUT" {
        crate::role_api::begin_access_change().await?
    } else {
        Db::begin_transaction().await?
    };
    if !administrator(&mut tx, actor).await? {
        return Err(openrust::abort(403).into());
    }
    Ok(tx)
}

async fn can_filter_groups(request: &mut Request) -> Result<bool, HttpError> {
    Ok(Gate::for_request(request)
        .await?
        .allows(crate::groups::MANAGE, &[])
        .await?)
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut tx = authorized(request).await?;
        let registry = App::make::<Registry>().await?;
        let resources = registry.scoped_resources();
        let mut custom = json!({});
        for &path in resources.keys() {
            for scope in registry.owner_scopes(path) {
                custom[path][scope.mode] = json!(scope.label);
            }
        }
        let mut roles = Vec::new();
        for row in tx
            .table("admin_roles")
            .r#where("name", "<>", "administrator")
            .order_by_column("name", "asc")
            .get_rows()
            .await?
        {
            roles.push(
                json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?}),
            );
        }
        let mut organizations = BTreeMap::new();
        for row in tx.table("admin_organizations").get_rows().await? {
            organizations.insert(row.try_get::<i64>("id")?, row.try_get::<String>("name")?);
        }
        let mut departments = Vec::new();
        for row in tx
            .table("admin_departments")
            .r#where("enabled", "=", 1_i64)
            .order_by_column("name", "asc")
            .get_rows()
            .await?
        {
            let organization = row.try_get::<i64>("organization_id")?;
            departments.push(json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?,"organization":organization,"organization_name":organizations.get(&organization),"parent_id":row.try_get::<i64>("parent_id")?}));
        }
        let mut links = BTreeMap::<_, Vec<i64>>::new();
        for row in tx
            .table(LINKS)
            .order_by_column("department_id", "asc")
            .get_rows()
            .await?
        {
            links
                .entry((
                    row.try_get::<i64>("role_id")?,
                    row.try_get::<String>("resource")?,
                    row.try_get::<String>("operation")?,
                ))
                .or_default()
                .push(row.try_get("department_id")?);
        }
        let mut rules = Vec::new();
        for row in tx.table(RULES).get_rows().await? {
            let key = (
                row.try_get::<i64>("role_id")?,
                row.try_get::<String>("resource")?,
                row.try_get::<String>("operation")?,
            );
            if resources.contains_key(key.1.as_str()) {
                rules.push(json!({"role":key.0,"resource":key.1,"operation":key.2,"mode":row.try_get::<String>("mode")?,"departments":links.remove(&key).unwrap_or_default()}));
            }
        }
        tx.commit().await?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"roles":roles,"resources":resources,"custom":custom,"departments":departments,"rules":rules,"department_tree":supports_department_tree()?,"can_filter_groups":can_filter_groups(request).await?}),
            ),
        )
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    resource: String,
    operation: String,
    mode: String,
    departments: Vec<i64>,
    original: Option<Snapshot>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    mode: String,
    departments: BTreeSet<i64>,
}

// 角色行已锁定。使用当前读，避免可重复读事务拿到等待锁之前的快照。
async fn check_original(tx: &mut Transaction, role: i64, policy: &Policy) -> Result<(), HttpError> {
    let mode = tx
        .table(RULES)
        .r#where("role_id", "=", role)
        .r#where("resource", "=", policy.resource.as_str())
        .r#where("operation", "=", policy.operation.as_str())
        .lock_for_update()
        .first_row()
        .await?
        .map(|row| row.try_get::<String>("mode"))
        .transpose()?;
    let Some(original) = &policy.original else {
        if mode.as_deref().is_some_and(|m| m.starts_with("custom:")) {
            return Err(openrust::abort(409).into());
        }
        return Ok(());
    };
    let mut departments = BTreeSet::new();
    for row in tx
        .table(LINKS)
        .r#where("role_id", "=", role)
        .r#where("resource", "=", policy.resource.as_str())
        .r#where("operation", "=", policy.operation.as_str())
        .order_by_column("department_id", "asc")
        .lock_for_update()
        .get_rows()
        .await?
    {
        departments.insert(row.try_get::<i64>("department_id")?);
    }
    if original.mode != mode.as_deref().unwrap_or("inherit") || original.departments != departments
    {
        return Err(openrust::abort_with(409, "数据范围已变更，请刷新后重试").into());
    }
    Ok(())
}

async fn validate(resource: &str, operation: &str) -> Result<(), HttpError> {
    if !matches!(operation, "read" | "write")
        || !App::make::<Registry>()
            .await?
            .scoped_resources()
            .contains_key(resource)
    {
        return Err(openrust::abort(422).into());
    }
    Ok(())
}

fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = id(request, "role")?;
        let p: Policy = serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
            .map_err(|_| openrust::abort(422))?;
        let mut tx = authorized(request).await?;
        validate(&p.resource, &p.operation).await?;
        let ids: BTreeSet<_> = p.departments.iter().copied().collect();
        let custom = App::make::<Registry>()
            .await?
            .owner_scopes(&p.resource)
            .iter()
            .find(|s| s.mode == p.mode);
        if (custom.is_none()
            && !matches!(
                p.mode.as_str(),
                "inherit" | "all" | "own" | "department" | "department_tree" | "selected"
            ))
            || ids.len() > 100
            || (custom.is_some() && p.original.is_none())
            || (p.mode == "department_tree" && !supports_department_tree()?)
            || ids.len() != p.departments.len()
            || (p.mode == "selected") == ids.is_empty()
            || ids.iter().any(|v| *v <= 0)
        {
            return Err(openrust::abort(422).into());
        }
        let record = tx
            .table("admin_roles")
            .r#where("id", "=", role)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if record.try_get::<String>("name")? == "administrator" {
            return Err(openrust::abort(403).into());
        }
        if !ids.is_empty()
            && tx
                .table("admin_departments")
                .select(["id"])
                .r#where("enabled", "=", 1_i64)
                .where_in("id", ids.iter().copied().map(Into::into).collect())
                .order_by_column("id", "asc")
                .lock_for_update()
                .get_rows()
                .await?
                .len()
                != ids.len()
        {
            return Err(HttpError::NotFound);
        }
        check_original(&mut tx, role, &p).await?;
        for table in [LINKS, RULES] {
            tx.table(table)
                .r#where("role_id", "=", role)
                .r#where("resource", "=", p.resource.as_str())
                .r#where("operation", "=", p.operation.as_str())
                .delete()
                .await?;
        }
        if p.mode != "inherit" {
            tx.table(RULES)
                .insert(&[BTreeMap::from([
                    ("role_id".into(), role.into()),
                    ("resource".into(), p.resource.clone().into()),
                    ("operation".into(), p.operation.clone().into()),
                    ("mode".into(), p.mode.clone().into()),
                ])])
                .await?;
            if !ids.is_empty() {
                let rows: Vec<_> = ids
                    .iter()
                    .map(|v| {
                        BTreeMap::from([
                            ("role_id".into(), role.into()),
                            ("resource".into(), p.resource.clone().into()),
                            ("operation".into(), p.operation.clone().into()),
                            ("department_id".into(), (*v).into()),
                        ])
                    })
                    .collect();
                tx.table(LINKS).insert(&rows).await?;
            }
        }
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ScopeInfo(p.resource, p.mode.clone()));
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                match (p.operation.as_str(), p.mode.as_str()) {
                    ("read", "own") => "read.own",
                    ("read", "all") => "read.all",
                    ("read", "department_tree") => "read.department_tree",
                    ("read", "department") => "read.department",
                    ("read", "selected") => "read.selected",
                    ("read", _) if custom.is_some() => "read.custom",
                    ("read", _) => "read.inherit",
                    (_, "own") => "write.own",
                    (_, "all") => "write.all",
                    (_, "department_tree") => "write.department_tree",
                    (_, "department") => "write.department",
                    (_, "selected") => "write.selected",
                    _ if custom.is_some() => "write.custom",
                    _ => "write.inherit",
                },
                ids.into_iter().collect(),
            ));
        Ok(Response::no_content())
    })
}

// 核验对象可以是本人或无后台准入的用户，不能按当前编辑的单个角色缩小名单。
fn users(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        authorized(request).await?.commit().await?;
        Ok(user_page(request, Db::table("users")?)
            .await?
            .with_header("cache-control", "private, no-store"))
    })
}

fn preview(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        authorized(request).await?.commit().await?;
        let user = id(request, "user")?;
        let params = request.query(None)?.unwrap_or_default();
        let path = params
            .get("resource")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let op = params
            .get("operation")
            .and_then(Value::as_str)
            .unwrap_or_default();
        validate(path, op).await?;
        if !Db::table("users")?
            .r#where("id", "=", user)
            .exists()
            .await?
        {
            return Err(HttpError::NotFound);
        }
        let mut owners = permitted_owners(user, path, op)?;
        let mut users = Db::table("users")?.where_in_sub("users.id", &mut owners)?;
        let filter_id = |key: &str| {
            params
                .get(key)
                .map(|value| {
                    value
                        .as_str()
                        .and_then(|s| s.parse::<i64>().ok())
                        .filter(|id| *id > 0)
                        .ok_or_else(|| openrust::abort(422))
                })
                .transpose()
        };
        let organization = filter_id("organization_id")?;
        let department = filter_id("department_id")?;
        if let Some(group) = filter_id("group_id")? {
            if !can_filter_groups(request).await? {
                return Err(openrust::abort(403).into());
            }
            let mut memberships = crate::groups::active_memberships()?
                .select(["user_id"])
                .r#where("admin_group_members.group_id", "=", group);
            users = users.where_in_sub("users.id", &mut memberships)?;
        }
        let primary = match params.get("primary") {
            None => false,
            Some(v) if v == "1" => true,
            _ => return Err(openrust::abort(422).into()),
        };
        if organization.is_some() || department.is_some() || primary {
            // 组织、直属部门和主职必须落在同一条任职上，避免跨组织兼职造成误匹配。
            let mut departments = Db::table("admin_departments")?.select(["id"]);
            if let Some(id) = organization {
                departments = departments.r#where("organization_id", "=", id);
            }
            if let Some(id) = department {
                departments = departments.r#where("id", "=", id);
            }
            // 只筛选已获准的所有者。多岗位任职不能重复计数，也不能修改目标用户的授权范围。
            let mut members = Db::table("admin_assignments")?
                .select(["user_id"])
                .where_in_sub("department_id", &mut departments)?;
            if primary {
                members = members.r#where("is_primary", "=", 1_i64);
            }
            users = users.where_in_sub("users.id", &mut members)?;
        }
        Ok(user_page(request, users)
            .await?
            .with_header("cache-control", "private, no-store"))
    })
}
