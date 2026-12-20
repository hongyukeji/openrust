use crate::panel::{Registry, abilities};
use openrust::{
    contracts::validation::Validator as _,
    database::{DatabaseError, Transaction, query::Values},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Config, Db, Hash, Schema, Validator},
    validation::{Data, Rule, RuleSet},
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn conflict(e: DatabaseError) -> HttpError {
    if e.is_unique_violation() {
        openrust::abort(409).into()
    } else {
        e.into()
    }
}

/// SQLite 的延迟事务无法用 FOR UPDATE 锁行。先执行不命中记录的写语句，
/// 让并发写入者在读取权限或编辑快照前排队，避免从旧读快照升级写锁。
pub(crate) async fn begin_access_change() -> Result<Transaction, HttpError> {
    let mut tx = Db::begin_transaction().await?;
    if tx.get_connection().get_driver_name() == "sqlite" {
        tx.table("admin_roles")
            .where_raw("1 = 0", vec![])
            .update(Values::new().set("id", 0_i64))
            .await?;
    }
    Ok(tx)
}

pub fn routes(router: &mut Router) {
    #[cfg(feature = "excel")]
    router
        .post("/roles/members/export", export_members)
        .name("admin.api.members.export")
        .can("admin.users.manage", &[]);
    router
        .post("/roles/members", create_member)
        .name("admin.api.members.store")
        .can("admin.users.manage", &[])
        .middleware_name("throttle:10,1,admin-create-member");
    router
        .patch("/roles/members/{user}", rename_member)
        .name("admin.api.members.update")
        .can("admin.users.manage", &[]);
    router
        .put("/roles/members/suspensions", suspension)
        .name("admin.api.members.bulk-suspend")
        .can("admin.users.manage", &[]);
    router
        .delete("/roles/members/suspensions", suspension)
        .name("admin.api.members.bulk-resume")
        .can("admin.users.manage", &[]);
    router
        .put("/roles/members/{user}/suspension", suspension)
        .name("admin.api.members.suspend")
        .can("admin.users.manage", &[]);
    router
        .delete("/roles/members/{user}/suspension", suspension)
        .name("admin.api.members.resume")
        .can("admin.users.manage", &[]);
    router
        .get("/roles/members", directory)
        .name("admin.api.roles.directory")
        .can("admin.users.manage", &[]);
    router
        .post("/roles/members/lookup", directory)
        .name("admin.api.roles.directory.lookup")
        .can("admin.users.manage", &[]);
    router
        .get("/assignable-roles", assignable)
        .name("admin.api.roles.assignable")
        .can("admin.users.manage", &[]);
    router
        .get("/roles", index)
        .name("admin.api.roles.index")
        .can("admin.roles.manage", &[]);
    router
        .post("/roles", save)
        .name("admin.api.roles.store")
        .can("admin.roles.manage", &[]);
    router
        .post("/roles/{role}/copy", copy_role)
        .name("admin.api.roles.copy")
        .can("admin.roles.manage", &[]);
    router
        .put("/roles/{role}", save)
        .name("admin.api.roles.update")
        .can("admin.roles.manage", &[]);
    router
        .delete("/roles/{role}", destroy)
        .name("admin.api.roles.destroy")
        .can("admin.roles.manage", &[]);
    router
        .get("/roles/{role}/users", members::<false>)
        .name("admin.api.roles.members")
        .can("admin.users.manage", &[]);
    router
        .get("/roles/{role}/candidates", members::<true>)
        .name("admin.api.roles.candidates")
        .can("admin.users.manage", &[]);
    router
        .put("/roles/{role}/users/{user}", assign)
        .name("admin.api.roles.attach")
        .can("admin.users.manage", &[]);
    router
        .delete("/roles/{role}/users/{user}", assign)
        .name("admin.api.roles.detach")
        .can("admin.users.manage", &[]);
}

fn members<const CANDIDATES: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = id(request, "role")?;
        let allowed = abilities(request).await?;
        let mut tx = Db::begin_transaction().await?;
        editable(&mut tx, role, &allowed).await?;
        let query = if CANDIDATES {
            let actor = openrust::auth::user_id(request)
                .await?
                .and_then(|id| id.0.as_i64())
                .ok_or_else(openrust::auth::unauthenticated)?;
            let mut links = Db::table("admin_role_users")?
                .select(["user_id"])
                .r#where("role_id", "=", role);
            tx.table("users")
                .r#where("users.id", "<>", actor)
                .where_not_in_sub("users.id", &mut links)?
        } else {
            tx.table("admin_role_users")
                .r#where("admin_role_users.role_id", "=", role)
                .join_columns("users", "users.id", "=", "admin_role_users.user_id")
        };
        let response = user_page(request, query).await?;
        tx.commit().await?;
        Ok(response)
    })
}

pub(crate) async fn user_page(
    request: &mut Request,
    query: openrust::database::query::Builder<'_>,
) -> Result<Response, HttpError> {
    let (users, meta) = page_users(request, query, false).await?;
    let items: Vec<_> = users
        .into_iter()
        .map(|user| json!({"id":user.id,"name":user.name}))
        .collect();
    Response::json(StatusCode::OK, ApiResult::success(items).with_meta(meta))
}

pub(crate) async fn assignment_page(
    request: &mut Request,
    query: openrust::database::query::Builder<'_>,
) -> Result<Response, HttpError> {
    let (users, meta) = page_users(request, query, false).await?;
    let mut jobs =
        crate::organization_api::assignments(users.iter().map(|u| u.id).collect()).await?;
    let items: Vec<_> = users.into_iter().map(|user| json!({
        "id": user.id, "name": user.name, "assignments":jobs.remove(&user.id).unwrap_or_default(),
    })).collect();
    Response::json(StatusCode::OK, ApiResult::success(items).with_meta(meta))
}

struct MemberRow {
    id: i64,
    name: String,
    created_at: Option<String>,
}

async fn page_users(
    request: &mut Request,
    mut query: openrust::database::query::Builder<'_>,
    timestamps: bool,
) -> Result<(Vec<MemberRow>, openrust::http::PageMeta), HttpError> {
    let params = request.query(None)?.unwrap_or_default();
    let (page, per_page, offset) = crate::panel::pagination(&params)?;
    if let Some(value) = params.get("search") {
        let search = value
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 255)
            .ok_or_else(|| openrust::abort(422))?;
        query = match search.parse::<i64>() {
            Ok(id) => query.r#where("users.id", "=", id),
            Err(_) => query.where_like("users.name", &format!("%{search}%"), false),
        };
    }
    let total = query.clone_query().count_column("*").await?;
    let mut columns = vec!["users.id", "users.name"];
    if timestamps {
        columns.push("users.created_at");
    }
    let rows = query
        .select(columns)
        .order_by_column("users.id", "asc")
        .offset(offset)
        .limit(per_page)
        .get_rows()
        .await?;
    let mut users = Vec::new();
    for row in rows {
        users.push(MemberRow {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            created_at: if timestamps {
                // PostgreSQL 时间戳按驱动原生类型解码，不能按文本列读取。
                match row.try_get::<openrust::database::Value>("created_at")? {
                    openrust::database::Value::Text(value) => Some(value),
                    openrust::database::Value::Null => None,
                    _ => return Err(openrust::abort(500).into()),
                }
            } else {
                None
            },
        });
    }
    Ok((
        users,
        openrust::http::PageMeta {
            page,
            per_page,
            total,
            total_pages: total.div_ceil(per_page),
        },
    ))
}

pub(crate) fn id(request: &Request, key: &str) -> Result<i64, HttpError> {
    request
        .route(key)
        .and_then(|s| s.parse().ok())
        .filter(|id| *id > 0)
        .ok_or_else(|| openrust::abort(404).into())
}

fn assignable(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let roles = assignable_roles(request).await?;
        Response::json(StatusCode::OK, ApiResult::success(role_items(&roles)))
    })
}

fn role_items(roles: &BTreeMap<i64, String>) -> Vec<serde_json::Value> {
    roles
        .iter()
        .map(|(id, name)| json!({"id":id,"name":name}))
        .collect()
}

pub(crate) async fn assignable_roles(
    request: &mut Request,
) -> Result<BTreeMap<i64, String>, HttpError> {
    let allowed = abilities(request).await?;
    let mut excluded = BTreeSet::new();
    for row in Db::table("admin_role_permissions")?
        .select(["role_id", "ability"])
        .get_rows()
        .await?
    {
        if !allowed.contains(&row.try_get::<String>("ability")?) {
            excluded.insert(row.try_get::<i64>("role_id")?);
        }
    }
    let mut roles = BTreeMap::new();
    for row in Db::table("admin_roles")?
        .select(["id", "name"])
        .order_by_column("id", "asc")
        .get_rows()
        .await?
    {
        let id = row.try_get::<i64>("id")?;
        let name = row.try_get::<String>("name")?;
        if name != "administrator" && !excluded.contains(&id) {
            roles.insert(id, name);
        }
    }
    Ok(roles)
}

pub(crate) async fn administrator(tx: &mut Transaction, user: i64) -> Result<bool, HttpError> {
    Ok(tx
        .table("admin_role_users")
        .join_columns(
            "admin_roles",
            "admin_roles.id",
            "=",
            "admin_role_users.role_id",
        )
        .r#where("admin_roles.name", "=", "administrator")
        .r#where("admin_role_users.user_id", "=", user)
        .exists()
        .await?)
}

pub(crate) fn local_accounts() -> Result<bool, HttpError> {
    Ok(crate::panel::editable()?
        && crate::panel::password_path()?.as_deref() == Some("me/password"))
}

pub(crate) async fn actor_id(request: &mut Request) -> Result<i64, HttpError> {
    Ok(openrust::auth::user_id(request)
        .await?
        .and_then(|id| id.0.as_i64())
        .ok_or_else(openrust::auth::unauthenticated)?)
}

fn member_fields() -> Result<Vec<&'static str>, HttpError> {
    let configured = Config::get("admin.member_fields")?.unwrap_or_default();
    Ok(crate::panel::login_fields()?
        .into_iter()
        .filter(|key| {
            *key != "email"
                && configured
                    .as_array()
                    .is_some_and(|fields| fields.iter().any(|value| value == key))
        })
        .collect())
}

// 邮箱始终是宿主账号键。关闭邮箱登录后，建号还须填入一种当前可登录的标识。
// None 表示邮箱已足够，空数组表示应由宿主维护登录标识。
async fn initial_identifiers(
    policy: &crate::security::Security,
    writable: &[&'static str],
) -> Result<Option<Vec<&'static str>>, HttpError> {
    let mut fields = if policy.password_login {
        crate::session::effective_fields(&policy.login_mode)?
    } else {
        Vec::new()
    };
    if fields.contains(&"email") || crate::login_code::enabled(policy, "email_code").await? {
        return Ok(None);
    }
    if !fields.contains(&"phone") && crate::login_code::enabled(policy, "sms_code").await? {
        fields.push("phone");
    }
    fields.retain(|name| writable.contains(name));
    Ok(Some(fields))
}

async fn member_input(
    request: &mut Request,
    creating: bool,
) -> Result<serde_json::Value, HttpError> {
    let body = request
        .json_field(None)
        .await?
        .ok_or_else(|| openrust::abort(422))?;
    let mut rules = vec![("name", "required|string|max:100")];
    if creating {
        rules.extend([
            ("email", "required|string|email|max:254"),
            ("password", "required|string|confirmed"),
            ("password_confirmation", "required|string"),
            ("role_id", "required|integer|min:1"),
        ]);
    }
    let writable = member_fields()?;
    for &field in &writable {
        if body.get(field).is_some() {
            let rule = match field {
                "username" => r"required|string|regex:/^[\p{L}_][\p{L}0-9_.-]{0,63}$/u",
                "phone" => r"required|string|regex:/^\+?[0-9]{7,15}$/",
                _ => return Err(openrust::abort(422).into()),
            };
            rules.push((field, rule));
        }
    }
    if !body.as_object().is_some_and(|fields| {
        fields
            .keys()
            .all(|key| rules.iter().any(|(name, _)| key == name))
    }) || body["password"].as_str().is_some_and(|s| s.len() > 72)
    {
        return Err(openrust::abort(422).into());
    }
    let mut rules = RuleSet::parse(rules)?;
    if creating {
        let policy = crate::security::current().await?;
        rules = rules.append_field("password", [policy.password_rule()])?;
        if let Some(fields) = initial_identifiers(&policy, &writable).await? {
            let Some((field, others)) = fields.split_first() else {
                return Err(openrust::abort_with(
                    422,
                    "当前登录方式需要由宿主维护的标识，请在宿主建号后分配角色",
                )
                .into());
            };
            let requirement = if others.is_empty() {
                Rule::required()
            } else {
                Rule::required_without_all(others.iter().copied()).into()
            };
            rules = rules.append_field(*field, [requirement])?;
        }
    }
    Ok(Validator::make(Data::new(body)?, rules)?
        .validate_request(request)
        .await?
        .into_value())
}

// 标识查询必须覆盖所有可登录列，包括尚未开放给管理员修改的宿主列。
async fn account_values(
    tx: &mut Transaction,
    user: Option<i64>,
    input: &serde_json::Value,
    mut values: Values,
) -> Result<Values, HttpError> {
    // 邮箱仍是宿主账号键，即使关闭邮箱登录也要检查重复。
    let mut fields = crate::panel::login_fields()?;
    if !fields.contains(&"email") {
        fields.insert(0, "email");
    }
    for &key in &fields {
        let Some(value) = input[key].as_str() else {
            continue;
        };
        let value = if key == "email" {
            value.trim().to_lowercase()
        } else {
            value.to_owned()
        };
        if value.len() > 254 {
            return Err(openrust::abort(422).into());
        }
        let mut matches = tx.table("users").r#where("email", "=", value.clone());
        for &field in &fields[1..] {
            matches = matches.or_where(field, "=", value.clone());
        }
        if matches
            .limit(2)
            .pluck::<i64>("id")
            .await?
            .into_iter()
            .any(|id| Some(id) != user)
        {
            return Err(openrust::abort(409).into());
        }
        values = values.set(key, value);
    }
    Ok(values)
}

fn create_member(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !local_accounts()? {
            return Err(HttpError::NotFound);
        }
        let actor = actor_id(request).await?;
        let allowed = abilities(request).await?;
        let input = member_input(request, true).await?;
        let role = input["role_id"]
            .as_i64()
            .ok_or_else(|| openrust::abort(422))?;
        let name = input["name"].as_str().unwrap_or_default().trim();
        if name.is_empty() {
            return Err(openrust::abort(422).into());
        }
        let values = crate::panel::new_user_values()
            .await?
            .set("name", name.to_owned());
        // 先检查内置管理员身份，避免委派成员专员触发高成本哈希。
        let mut tx = begin_access_change().await?;
        if !administrator(&mut tx, actor).await? {
            return Err(openrust::abort(403).into());
        }
        editable(&mut tx, role, &allowed).await?;
        if !tx
            .table("admin_role_permissions")
            .r#where("role_id", "=", role)
            .r#where("ability", "=", "admin.access")
            .exists()
            .await?
        {
            return Err(openrust::abort(422).into());
        }
        let values = account_values(&mut tx, None, &input, values).await?;
        let password = input["password"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?;
        let hash = Hash::make(password, &Default::default())
            .await
            .map_err(|_| openrust::abort(500))?;
        let user = tx
            .table("users")
            .insert_get_id(values.set("password", hash), "id")
            .await?;
        tx.table("admin_role_users")
            .insert(&[BTreeMap::from([
                ("role_id".into(), role.into()),
                ("user_id".into(), user.into()),
            ])])
            .await?;
        tx.commit().await?;
        Response::json(StatusCode::CREATED, ApiResult::success(json!({"id":user})))
    })
}

async fn lock_members(
    request: &mut Request,
    users: &BTreeSet<i64>,
) -> Result<Transaction, HttpError> {
    let actor = actor_id(request).await?;
    if users.contains(&actor) {
        return Err(openrust::abort(403).into());
    }
    let mut tx = begin_access_change().await?;
    let mut ids: Vec<_> = users.iter().map(|id| (*id).into()).collect();
    // 按主键顺序锁定整批目标，再检查内置管理员身份，避免与 admin:user 并发改权。
    let targets = tx
        .table("users")
        .select(["id"])
        .where_in("id", ids.clone())
        .order_by_column("id", "asc")
        .lock_for_update()
        .get_rows()
        .await?;
    ids.push(actor.into());
    let admins = tx
        .table("admin_role_users")
        .join_columns(
            "admin_roles",
            "admin_roles.id",
            "=",
            "admin_role_users.role_id",
        )
        .r#where("admin_roles.name", "=", "administrator")
        .where_in("admin_role_users.user_id", ids)
        .pluck::<i64>("user_id")
        .await?;
    if admins != [actor] {
        return Err(openrust::abort(403).into());
    }
    if targets.len() != users.len() {
        return Err(openrust::abort(404).into());
    }
    Ok(tx)
}

pub(crate) async fn lock_account(
    request: &mut Request,
    user: i64,
) -> Result<Transaction, HttpError> {
    let mut tx = lock_members(request, &BTreeSet::from([user])).await?;
    if tx
        .table("admin_role_users")
        .r#where("user_id", "=", user)
        .lock_for_update()
        .first_row()
        .await?
        .is_none()
    {
        return Err(openrust::abort(403).into());
    }
    Ok(tx)
}

fn rename_member(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !local_accounts()? {
            return Err(HttpError::NotFound);
        }
        let input = member_input(request, false).await?;
        let name = input["name"].as_str().unwrap_or_default().trim();
        if name.is_empty() {
            return Err(openrust::abort(422).into());
        }
        let user = id(request, "user")?;
        let mut tx = lock_account(request, user).await?;
        let values = account_values(
            &mut tx,
            Some(user),
            &input,
            Values::new().set("name", name.to_owned()),
        )
        .await?;
        tx.table("users")
            .r#where("id", "=", user)
            .update(values)
            .await?;
        tx.commit().await?;
        Ok(Response::no_content())
    })
}

fn suspension(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let resume = request.method() == "DELETE";
        let users = if request.route("user").is_some() {
            BTreeSet::from([id(request, "user")?])
        } else {
            let ids = crate::panel::bulk_ids(request).await?;
            #[cfg(feature = "activitylog")]
            request
                .parts_mut()
                .extensions
                .insert(crate::panel::ActionInfo(
                    if resume { "resume" } else { "suspend" },
                    ids.iter().copied().collect(),
                ));
            ids
        };
        let mut tx = lock_members(request, &users).await?;
        let rows = tx.table("admin_suspensions");
        if resume {
            rows.where_in("user_id", users.into_iter().map(Into::into).collect())
                .delete()
                .await?;
        } else {
            let existing: BTreeSet<_> = rows
                .where_in("user_id", users.iter().map(|id| (*id).into()).collect())
                .pluck::<i64>("user_id")
                .await?
                .into_iter()
                .collect();
            let values: Vec<_> = users
                .difference(&existing)
                .map(|user| BTreeMap::from([("user_id".into(), (*user).into())]))
                .collect();
            if !values.is_empty() {
                tx.table("admin_suspensions").insert(&values).await?;
            }
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}

// 目录只反映后台角色准入和禁用记录，不替宿主对其他用户执行 Gate。
fn admitted_members() -> Result<openrust::database::query::Builder<'static>, HttpError> {
    Ok(Db::table("admin_role_users")?
        .join_columns(
            "admin_roles",
            "admin_roles.id",
            "=",
            "admin_role_users.role_id",
        )
        .join_columns(
            "admin_role_permissions",
            "admin_role_permissions.role_id",
            "=",
            "admin_roles.id",
        )
        .r#where("admin_role_permissions.ability", "=", "admin.access")
        .select(["admin_role_users.user_id"]))
}

pub(crate) fn administrators() -> Result<openrust::database::query::Builder<'static>, HttpError> {
    Ok(Db::table("admin_role_users")?
        .join_columns(
            "admin_roles",
            "admin_roles.id",
            "=",
            "admin_role_users.role_id",
        )
        .r#where("admin_roles.name", "=", "administrator")
        .select(["admin_role_users.user_id"]))
}

async fn member_access(
    actor: i64,
    users: &BTreeSet<i64>,
    roles: &BTreeMap<i64, String>,
) -> Result<MemberAccess, HttpError> {
    // 只批量读取所选成员关系，隐藏无权分配的角色，写入时仍由 assign 在事务内复核。
    let mut grants: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut protected = BTreeSet::new();
    if !users.is_empty() && !roles.is_empty() {
        for row in Db::table("admin_role_users")?
            .select(["user_id", "role_id"])
            .where_in("user_id", users.iter().map(|id| (*id).into()).collect())
            .order_by_column("role_id", "asc")
            .get_rows()
            .await?
        {
            let role = row.try_get::<i64>("role_id")?;
            if roles.contains_key(&role) {
                grants
                    .entry(row.try_get::<i64>("user_id")?)
                    .or_default()
                    .push(role);
            } else {
                protected.insert(row.try_get::<i64>("user_id")?);
            }
        }
    }
    let mut ids: Vec<_> = users.iter().map(|id| (*id).into()).collect();
    ids.push(actor.into());
    let admins = administrators()?
        .where_in("admin_role_users.user_id", ids.clone())
        .pluck::<i64>("user_id")
        .await?;
    let granted = admitted_members()?
        .where_in("admin_role_users.user_id", ids.clone())
        .pluck::<i64>("admin_role_users.user_id")
        .await?;
    let suspended = Db::table("admin_suspensions")?
        .where_in("user_id", ids)
        .pluck::<i64>("user_id")
        .await?;
    Ok(MemberAccess {
        grants,
        protected,
        admins,
        granted,
        suspended,
    })
}

struct MemberAccess {
    grants: BTreeMap<i64, Vec<i64>>,
    protected: BTreeSet<i64>,
    admins: Vec<i64>,
    granted: Vec<i64>,
    suspended: Vec<i64>,
}

impl MemberAccess {
    fn status(&self, id: i64) -> &'static str {
        if self.suspended.contains(&id) {
            "suspended"
        } else if self.granted.contains(&id) {
            "granted"
        } else {
            "unassigned"
        }
    }
}

#[cfg(feature = "excel")]
fn export_members(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        openrust::support::facades::Gate::authorize(request, "admin.users.export", &[]).await?;
        let actor = actor_id(request).await?;
        let ids = crate::panel::bulk_ids(request).await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                "export",
                ids.iter().copied().collect(),
            ));
        let roles = assignable_roles(request).await?;
        let access = member_access(actor, &ids, &roles).await?;
        if ids.contains(&actor) || ids.iter().any(|id| access.admins.contains(id)) {
            return Err(openrust::abort(403).into());
        }
        let rows = Db::table("users")?
            .select(["id", "name"])
            .where_in("id", ids.iter().map(|id| (*id).into()).collect())
            .order_by_column("id", "asc")
            .get_rows()
            .await?;
        if rows.len() != ids.len() {
            return Err(openrust::abort(404).into());
        }
        let mut records = Vec::new();
        for row in rows {
            let id = row.try_get::<i64>("id")?;
            let names = access
                .grants
                .get(&id)
                .into_iter()
                .flatten()
                .map(|role| roles[role].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            records.push(json!({"id":id,"name":row.try_get::<String>("name")?,"roles":names,"status":access.status(id)}));
        }
        const FIELDS: [crate::Field; 4] = [
            crate::Field::new("id", "编号"),
            crate::Field::new("name", "姓名"),
            crate::Field::new("roles", "角色"),
            crate::Field::new("status", "准入"),
        ];
        crate::panel::download("members", FIELDS.iter().collect(), records).await
    })
}

fn directory(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let roles = assignable_roles(request).await?;
        let mut query = Db::table("users")?.r#where("users.id", "<>", actor);
        let organization = if openrust::support::facades::Gate::allows(
            request,
            crate::organization_api::MANAGE,
            &[],
        )
        .await?
        {
            Some(crate::organization_api::catalog().await?)
        } else {
            None
        };
        if let Some(filter) = request.query(Some("assignment"))? {
            query = crate::organization_api::filter_members(
                query,
                organization.as_ref().ok_or_else(|| openrust::abort(403))?,
                &filter,
            )?;
        }
        let mut groups = Vec::new();
        for row in Db::table(crate::groups::GROUPS)?
            .select(["id", "name", "code", "enabled"])
            .order_by_column("id", "asc")
            .get_rows()
            .await?
        {
            groups.push(json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?,"code":row.try_get::<String>("code")?,"enabled":row.try_get::<i64>("enabled")?!=0}));
        }
        if let Some(value) = request.query(Some("group_id"))? {
            let group = value
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|id| *id == 0 || groups.iter().any(|g| g["id"] == *id))
                .ok_or_else(|| openrust::abort(422))?;
            let mut members = Db::table(crate::groups::MEMBERS)?.select(["user_id"]);
            query = if group == 0 {
                query.where_not_in_sub("users.id", &mut members)?
            } else {
                members = members.r#where("group_id", "=", group);
                query.where_in_sub("users.id", &mut members)?
            };
        }
        if request.method() == "POST" {
            if !local_accounts()?
                || !administrators()?
                    .r#where("admin_role_users.user_id", "=", actor)
                    .exists()
                    .await?
            {
                return Err(openrust::abort(403).into());
            }
            let body = request.json_field(None).await?.unwrap_or_default();
            let login = body["login"]
                .as_str()
                .map(str::trim)
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 254
                        && body.as_object().is_some_and(|m| m.len() == 1)
                })
                .ok_or_else(|| openrust::abort(422))?;
            // 先限制到可查看标识的账号，再统计和分页，避免通过总数探查隐藏账号。
            let mut editable = Db::table("admin_role_users")?
                .select(["user_id"])
                .where_in("role_id", roles.keys().map(|id| (*id).into()).collect());
            let fields = member_fields()?;
            query = query
                .where_in_sub("users.id", &mut editable)?
                .where_not_in_sub("users.id", &mut administrators()?)?
                .where_nested(|group| {
                    let mut matches = group.r#where("email", "=", login.to_lowercase());
                    for field in fields {
                        matches = matches.or_where(field, "=", login.to_owned());
                    }
                    matches
                });
        }
        if let Some(value) = request.query(Some("role"))? {
            let role = value
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|id| roles.contains_key(id))
                .ok_or_else(|| openrust::abort(422))?;
            let mut members = Db::table("admin_role_users")?
                .select(["user_id"])
                .r#where("role_id", "=", role);
            query = query.where_in_sub("users.id", &mut members)?;
        }
        if let Some(value) = request.query(Some("status"))? {
            let mut suspended = Db::table("admin_suspensions")?.select(["user_id"]);
            query = match value.as_str() {
                Some("suspended") => query.where_in_sub("users.id", &mut suspended)?,
                Some("granted") => query
                    .where_not_in_sub("users.id", &mut suspended)?
                    .where_in_sub("users.id", &mut admitted_members()?)?,
                Some("unassigned") => query
                    .where_not_in_sub("users.id", &mut suspended)?
                    .where_not_in_sub("users.id", &mut admitted_members()?)?,
                _ => return Err(openrust::abort(422).into()),
            };
        }
        let timestamps = Schema::has_column("users", "created_at").await?;
        let start = crate::panel::filter_date(request, "created_from")?;
        let end = crate::panel::filter_date(request, "created_through")?;
        if (!timestamps && (start.is_some() || end.is_some()))
            || matches!((start,end),(Some(a),Some(b)) if a>b)
        {
            return Err(openrust::abort(422).into());
        }
        if let Some(start) = start {
            query = query.r#where("users.created_at", ">=", format!("{start} 00:00:00"));
        }
        if let Some(end) = end {
            let next = end.tomorrow().map_err(|_| openrust::abort(422))?;
            query = query.r#where("users.created_at", "<", format!("{next} 00:00:00"));
        }
        if let Some(sort) = request.query(Some("sort"))? {
            let direction = match sort.as_str() {
                Some("created_at") if timestamps => "asc",
                Some("-created_at") if timestamps => "desc",
                _ => return Err(openrust::abort(422).into()),
            };
            query = query
                .order_by_raw("CASE WHEN created_at IS NULL THEN 1 ELSE 0 END", vec![])
                .order_by_column("users.created_at", direction);
        }
        let (users, meta) = page_users(request, query, timestamps).await?;
        #[cfg(feature = "activitylog")]
        let logins = crate::panel::latest_logins(
            request,
            &users.iter().map(|user| user.id).collect::<Vec<_>>(),
        )
        .await?;
        let mut assignments = if organization.is_some() {
            crate::organization_api::assignments(users.iter().map(|u| u.id).collect()).await?
        } else {
            BTreeMap::new()
        };
        let mut memberships = BTreeMap::<i64, Vec<i64>>::new();
        if !users.is_empty() && !groups.is_empty() {
            for row in Db::table(crate::groups::MEMBERS)?
                .select(["user_id", "group_id"])
                .where_in("user_id", users.iter().map(|u| u.id.into()).collect())
                .order_by_column("group_id", "asc")
                .get_rows()
                .await?
            {
                memberships
                    .entry(row.try_get("user_id")?)
                    .or_default()
                    .push(row.try_get("group_id")?);
            }
        }
        let access =
            member_access(actor, &users.iter().map(|user| user.id).collect(), &roles).await?;
        let admins = &access.admins;
        let grants = &access.grants;
        let export = cfg!(feature = "excel")
            && openrust::support::facades::Gate::for_request(request)
                .await?
                .allows("admin.users.export", &[])
                .await?;
        let manage_accounts = admins.contains(&actor) && local_accounts()?;
        let reset_password = manage_accounts
            && openrust::support::facades::Gate::allows(request, "admin.users.reset_password", &[])
                .await?;
        let view_devices = crate::profile::password_path()?.as_deref() == Some("me/password")
            && openrust::support::facades::Gate::allows(request, "admin.sessions.view", &[])
                .await?;
        let mut initial_roles = Vec::new();
        if manage_accounts && !roles.is_empty() {
            initial_roles = Db::table("admin_role_permissions")?
                .r#where("ability", "=", "admin.access")
                .where_in("role_id", roles.keys().map(|id| (*id).into()).collect())
                .pluck::<i64>("role_id")
                .await?;
        }
        // 只为可维护的成员补充登录标识。
        let fields = if manage_accounts {
            member_fields()?
        } else {
            vec![]
        };
        let identifiers = if manage_accounts {
            initial_identifiers(&crate::security::current().await?, &fields).await?
        } else {
            None
        };
        let mut accounts = BTreeMap::new();
        let editable_ids: Vec<_> = grants
            .keys()
            .filter(|id| !admins.contains(id))
            .map(|id| (*id).into())
            .collect();
        if manage_accounts && !editable_ids.is_empty() {
            for row in Db::table("users")?
                .select(
                    ["id", "email"]
                        .into_iter()
                        .chain(fields.iter().copied())
                        .collect::<Vec<_>>(),
                )
                .where_in("id", editable_ids)
                .get_rows()
                .await?
            {
                let mut account = json!({"email":row.try_get::<String>("email")?});
                for &field in &fields {
                    account[field] = json!(row.try_get::<Option<String>>(field)?);
                }
                accounts.insert(row.try_get::<i64>("id")?, account);
            }
        }
        let avatars =
            crate::media::avatars(&users.iter().map(|user| user.id).collect::<Vec<_>>()).await?;
        let items: Vec<_> = users.into_iter().map(|MemberRow{id,name,created_at}|{
            let status=access.status(id);
            let mut item=json!({
                "status":status,
                "group_ids":memberships.remove(&id).unwrap_or_default(),
                "id":id,"name":name,"role_ids":grants.get(&id).cloned().unwrap_or_default(),
                "suspended":access.suspended.contains(&id),"can_export":export && !admins.contains(&id),"can_suspend":admins.contains(&actor) && !admins.contains(&id)
            });
            if timestamps {item["created_at"]=json!(created_at);}
            if let Some(avatar)=avatars.get(&id) {item["avatar_id"]=json!(avatar);}
            if reset_password && accounts.contains_key(&id) && !access.protected.contains(&id) {item["can_reset_password"]=json!(true);}
            if view_devices && id != actor && !admins.contains(&id) {item["can_view_devices"]=json!(true);}
            #[cfg(feature="activitylog")]
            if let Some(logins)=&logins {item["last_login"]=json!(logins.get(&id));}
            if organization.is_some(){item["assignments"]=json!(assignments.remove(&id).unwrap_or_default());}
            if let Some(account)=accounts.remove(&id){item["email"]=account["email"].clone();for &field in &fields {item[field]=account[field].clone();}}
            item
        }).collect();
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"items":items,"organization":organization,"groups":groups,"roles":role_items(&roles),"manage_accounts":manage_accounts,"initial_roles":initial_roles,"member_fields":fields,"initial_identifiers":identifiers,"has_created_at":timestamps})).with_meta(meta),
        )
    })
}

fn role_code(row: &openrust::database::Row) -> Result<String, HttpError> {
    let id = row.try_get::<i64>("id")?;
    Ok(if row.try_get::<String>("name")? == "administrator" {
        "administrator".to_owned()
    } else {
        row.try_get::<Option<String>>("code")?
            .unwrap_or_else(|| format!("role-{id}"))
    })
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let search = match request.query(Some("search"))? {
            None => String::new(),
            Some(v) => v
                .as_str()
                .map(str::trim)
                .filter(|s| s.chars().count() <= 100)
                .ok_or_else(|| openrust::abort(422))?
                .to_lowercase(),
        };
        let mut query = Db::table("admin_roles")?;
        if let Some(kind) = request.query(Some("kind"))? {
            let op = match kind.as_str() {
                Some("builtin") => "=",
                Some("custom") => "<>",
                _ => return Err(openrust::abort(422).into()),
            };
            query = query.r#where("name", op, "administrator");
        }
        let allowed: BTreeSet<_> = abilities(request).await?.into_iter().collect();
        let registered = App::make::<Registry>().await?.names();
        let mut protected = BTreeSet::new();
        let mut permissions: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        for row in Db::table("admin_role_permissions")?
            .order_by_column("ability", "asc")
            .get_rows()
            .await?
        {
            let ability = row.try_get::<String>("ability")?;
            if !allowed.contains(&ability) {
                protected.insert(row.try_get::<i64>("role_id")?);
            }
            if registered.contains(&ability) {
                permissions
                    .entry(row.try_get("role_id")?)
                    .or_default()
                    .push(ability);
            }
        }
        let mut members = BTreeMap::new();
        for row in Db::table("admin_role_users")?
            .select(["role_id"])
            .select_raw("COUNT(*) AS total", vec![])
            .group_by(["role_id"])
            .get_rows()
            .await?
        {
            members.insert(row.try_get::<i64>("role_id")?, row.try_get::<i64>("total")?);
        }
        let scoped = Db::table("admin_data_scopes")?
            .group_by(["role_id"])
            .pluck::<i64>("role_id")
            .await?
            .into_iter()
            .collect::<BTreeSet<_>>();
        let mut roles = Vec::new();
        for row in query.order_by_column("id", "asc").get_rows().await? {
            let id = row.try_get::<i64>("id")?;
            let name = row.try_get::<String>("name")?;
            let code = role_code(&row)?;
            if !search.is_empty()
                && !name.to_lowercase().contains(&search)
                && !code.contains(&search)
            {
                continue;
            }
            let editable = name != "administrator" && !protected.contains(&id);
            roles.push(json!({"id":id,"name":name,"code":code,"description":row.try_get::<String>("description")?,"members":members.get(&id).copied().unwrap_or_default(),"scoped":scoped.contains(&id),"editable":editable,"abilities":permissions.remove(&id).unwrap_or_default()}));
        }
        Response::json(StatusCode::OK, ApiResult::success(roles))
    })
}

// 修改、分配和删除共用角色锁，防止检查后替换权限。
async fn editable(
    tx: &mut Transaction,
    role: i64,
    allowed: &[String],
) -> Result<(openrust::database::Row, Vec<String>), HttpError> {
    let row = tx
        .table("admin_roles")
        .r#where("id", "=", role)
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    if row.try_get::<String>("name")? == "administrator" {
        return Err(openrust::abort(403).into());
    }
    let current = tx
        .table("admin_role_permissions")
        .r#where("role_id", "=", role)
        .order_by_column("ability", "asc")
        .lock_for_update()
        .pluck::<String>("ability")
        .await?;
    if current.iter().any(|name| !allowed.contains(name)) {
        return Err(openrust::abort(403).into());
    }
    Ok((row, current))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleSnapshot {
    name: String,
    code: String,
    description: Option<String>,
    abilities: BTreeSet<String>,
}

impl RoleSnapshot {
    fn check(self, row: &openrust::database::Row, current: Vec<String>) -> Result<(), HttpError> {
        if self.name != row.try_get::<String>("name")?
            || self.code != role_code(row)?
            || self.description.unwrap_or_default() != row.try_get::<String>("description")?
            || self.abilities != current.into_iter().collect()
        {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    }
}

// 复制时锁定源角色。能力和数据范围都在库内复制，绝不复制成员或接受客户端替换授权。
fn copy_role(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = id(request, "role")?;
        let mut body = request.json_field(None).await?.unwrap_or_default();
        let values = details(&mut body, None)?;
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct CopyInput {
            name: String,
            original: RoleSnapshot,
        }
        let input: CopyInput = serde_json::from_value(body).map_err(|_| openrust::abort(422))?;
        let name = input.name.trim();
        if name.is_empty()
            || name.chars().count() > 100
            || name.eq_ignore_ascii_case("administrator")
        {
            return Err(openrust::abort(422).into());
        }
        let allowed = abilities(request).await?;
        let actor = actor_id(request).await?;
        let mut tx = begin_access_change().await?;
        let (row, current) = editable(&mut tx, role, &allowed).await?;
        input.original.check(&row, current)?;
        let scoped = tx
            .table("admin_data_scopes")
            .r#where("role_id", "=", role)
            .lock_for_update()
            .first_row()
            .await?
            .is_some();
        if scoped && !administrator(&mut tx, actor).await? {
            return Err(openrust::abort(403).into());
        }
        let target = tx
            .table("admin_roles")
            .insert_get_id(values.set("name", name.to_owned()), "id")
            .await
            .map_err(conflict)?;
        for (table, columns) in [
            ("admin_role_permissions", &["ability"][..]),
            ("admin_data_scopes", &["resource", "operation", "mode"][..]),
            (
                "admin_scope_departments",
                &["resource", "operation", "department_id"][..],
            ),
        ] {
            let source = Db::table(table)?
                .select(columns.iter().copied())
                .select_raw("?", vec![target.into()])
                .r#where("role_id", "=", role);
            tx.table(table)
                .insert_using(columns.iter().copied().chain(["role_id"]), source)
                .await?;
        }
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("copy_role", vec![target]));
        Response::json(
            StatusCode::CREATED,
            ApiResult::success(json!({"id":target})),
        )
    })
}

fn details(body: &mut serde_json::Value, role: Option<i64>) -> Result<Values, HttpError> {
    let fields = body.as_object_mut().ok_or_else(|| openrust::abort(422))?;
    let mut values = Values::new();
    if let Some(raw) = fields.remove("code") {
        let code = match raw {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(s) => s.trim().to_ascii_lowercase(),
            _ => return Err(openrust::abort(422).into()),
        };
        if code.is_empty() || role.is_some_and(|id| code == format!("role-{id}")) {
            values = values.set("code", openrust::database::Value::Null);
        } else if code == "administrator"
            || code.starts_with("role-")
            || !crate::dictionary::valid_code(&code)
        {
            return Err(openrust::abort(422).into());
        } else {
            values = values.set("code", code);
        }
    }
    if let Some(raw) = fields.remove("description") {
        let text = match raw {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(s) => s.trim().to_owned(),
            _ => return Err(openrust::abort(422).into()),
        };
        if text.chars().count() > 500 {
            return Err(openrust::abort(422).into());
        }
        values = values.set("description", text);
    }
    Ok(values)
}

fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = request
            .route("role")
            .map(|_| id(request, "role"))
            .transpose()?;
        let mut body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let values = details(&mut body, role)?;
        let original: Option<RoleSnapshot> = body
            .as_object_mut()
            .and_then(|m| m.remove("original"))
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| openrust::abort(422))?;
        if role.is_none() && original.is_some() {
            return Err(openrust::abort(422).into());
        }
        let rules = RuleSet::parse([
            ("name", "required|string|max:100"),
            ("abilities", "required|array|max:500"),
            ("abilities.*", "required|string|max:150|distinct"),
        ])?;
        let input = Validator::make(Data::new(body)?, rules)?
            .validate()
            .await?
            .into_value();
        let name = input["name"].as_str().unwrap_or_default().trim();
        if name.is_empty() || name.eq_ignore_ascii_case("administrator") {
            return Err(openrust::abort(422).into());
        }
        let requested = serde_json::from_value::<BTreeSet<String>>(input["abilities"].clone())
            .map_err(|_| openrust::abort(422))?;
        let allowed = abilities(request).await?;
        if requested.iter().any(|key| !allowed.contains(key)) {
            return Err(openrust::abort(403).into());
        }
        let mut tx = begin_access_change().await?;
        if let Some(role) = role {
            let (row, current) = editable(&mut tx, role, &allowed).await?;
            if let Some(old) = original {
                old.check(&row, current)?;
            }
        }
        let mut conflicts = tx.table("admin_roles").r#where("name", "=", name);
        if let Some(role) = role {
            conflicts = conflicts.r#where("id", "!=", role);
        }
        if conflicts.exists().await? {
            return Err(openrust::abort(409).into());
        }
        let values = values.set("name", name.to_owned());
        let id = if let Some(role) = role {
            tx.table("admin_roles")
                .r#where("id", "=", role)
                .update(values)
                .await
                .map_err(conflict)?;
            tx.table("admin_role_permissions")
                .r#where("role_id", "=", role)
                .delete()
                .await?;
            role
        } else {
            tx.table("admin_roles")
                .insert_get_id(values, "id")
                .await
                .map_err(conflict)?
        };
        let rows: Vec<_> = requested
            .into_iter()
            .map(|ability| {
                BTreeMap::from([
                    ("role_id".to_owned(), id.into()),
                    (
                        "ability".to_owned(),
                        openrust::database::Value::from(ability),
                    ),
                ])
            })
            .collect();
        tx.table("admin_role_permissions")
            .insert(rows.as_slice())
            .await?;
        tx.commit().await?;
        Response::json(
            if role.is_some() {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            },
            ApiResult::success(json!({"id":id})),
        )
    })
}

fn assign(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = id(request, "role")?;
        let user = id(request, "user")?;
        let actor = openrust::auth::user_id(request)
            .await?
            .ok_or_else(openrust::auth::unauthenticated)?
            .0;
        if actor == user {
            return Err(openrust::abort(403).into());
        }
        let allowed = abilities(request).await?;
        let mut tx = begin_access_change().await?;
        editable(&mut tx, role, &allowed).await?;
        if tx
            .table("users")
            .select(["id"])
            .r#where("id", "=", user)
            .lock_for_update()
            .first_row()
            .await?
            .is_none()
        {
            return Err(openrust::abort(404).into());
        }
        let links = tx.table("admin_role_users");
        if request.method() == "DELETE" {
            links
                .r#where("role_id", "=", role)
                .r#where("user_id", "=", user)
                .delete()
                .await?;
        } else {
            links
                .insert_or_ignore(&[BTreeMap::from([
                    ("role_id".into(), role.into()),
                    ("user_id".into(), user.into()),
                ])])
                .await?;
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}

fn destroy(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = id(request, "role")?;
        let allowed = abilities(request).await?;
        let mut tx = begin_access_change().await?;
        editable(&mut tx, role, &allowed).await?;
        for table in [
            "admin_role_users",
            "admin_data_scopes",
            "admin_scope_departments",
        ] {
            if tx
                .table(table)
                .r#where("role_id", "=", role)
                .lock_for_update()
                .first_row()
                .await?
                .is_some()
            {
                return Err(openrust::abort(409).into());
            }
        }
        tx.table("admin_role_permissions")
            .r#where("role_id", "=", role)
            .delete()
            .await?;
        tx.table("admin_roles")
            .r#where("id", "=", role)
            .delete()
            .await?;
        tx.commit().await?;
        Ok(Response::no_content())
    })
}
