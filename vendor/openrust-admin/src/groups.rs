//! 用户分组仅为业务分类，不参与角色授权或后台准入。
use crate::role_api::{conflict, id, user_page};
use openrust::{
    database::query::Values,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Db, Gate},
};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

pub(super) const MANAGE: &str = "admin.users.manage";
pub(super) const GROUPS: &str = "admin_user_groups";
pub(super) const MEMBERS: &str = "admin_group_members";

pub(super) fn active_memberships() -> Result<openrust::database::query::Builder<'static>, HttpError>
{
    Ok(Db::table(MEMBERS)?
        .join_columns(
            GROUPS,
            "admin_group_members.group_id",
            "=",
            "admin_user_groups.id",
        )
        .r#where("admin_user_groups.enabled", "=", 1_i64))
}

pub(super) fn routes(r: &mut Router) {
    let base = "/roles/groups";
    let item = "/roles/groups/{record}";
    let members = "/roles/groups/{record}/members";
    r.get(base, index)
        .name("admin.api.groups.index")
        .can(MANAGE, &[]);
    r.post(base, save)
        .name("admin.api.groups.create")
        .can(MANAGE, &[]);
    r.put(item, save)
        .name("admin.api.groups.update")
        .can(MANAGE, &[]);
    r.delete(item, change)
        .name("admin.api.groups.delete")
        .can(MANAGE, &[]);
    r.get(members, users::<false>)
        .name("admin.api.groups.members")
        .can(MANAGE, &[]);
    r.get("/roles/groups/{record}/candidates", users::<true>)
        .name("admin.api.groups.candidates")
        .can(MANAGE, &[]);
    r.put(members, change)
        .name("admin.api.groups.attach")
        .can(MANAGE, &[]);
    r.delete(members, change)
        .name("admin.api.groups.detach")
        .can(MANAGE, &[]);
    r.post("/roles/groups/{record}/transfer/{destination}", transfer)
        .name("admin.api.groups.transfer")
        .can(MANAGE, &[]);
}

fn transfer(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let source = id(request, "record")?;
        let destination = id(request, "destination")?;
        if source == destination {
            return Err(openrust::abort(422).into());
        }
        let ids = crate::panel::bulk_ids(request).await?;
        let mut tx = crate::role_api::begin_access_change().await?;
        // 双向迁移按同一顺序锁定两组，复用增减成员、停用和删除的锁。
        for key in [source.min(destination), source.max(destination)] {
            let group = tx
                .table(GROUPS)
                .r#where("id", "=", key)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?;
            if key == destination && group.try_get::<i64>("enabled")? == 0 {
                return Err(openrust::abort(409).into());
            }
        }
        let moved = tx
            .table(MEMBERS)
            .r#where("group_id", "=", source)
            .where_in("user_id", ids.iter().copied().map(Into::into).collect())
            .update(Values::new().set("group_id", destination))
            .await
            .map_err(conflict)?;
        if moved != ids.len() as u64 {
            return Err(openrust::abort(409).into());
        }
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo(
                "transfer",
                ids.into_iter().collect(),
            ));
        Ok(Response::no_content())
    })
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut groups = Db::table(GROUPS)?;
        let params = request.query(None)?.unwrap_or_default();
        if let Some(search) = params.get("search") {
            let term = search
                .as_str()
                .map(str::trim)
                .filter(|v| !v.is_empty() && v.chars().count() <= 100)
                .ok_or_else(|| openrust::abort(422))?;
            // 分组标识常含下划线，按字面值匹配，不让它变成单字符通配符。
            let term = term
                .replace('!', "!!")
                .replace('_', "!_")
                .replace('%', "!%")
                .replace('[', "![");
            let pattern = format!("%{term}%");
            groups = groups.where_raw(
                "(LOWER(name) LIKE LOWER(?) ESCAPE '!' OR LOWER(code) LIKE LOWER(?) ESCAPE '!')",
                vec![pattern.clone().into(), pattern.into()],
            );
        }
        if let Some(enabled) = params.get("enabled") {
            let flag = match enabled.as_str() {
                Some("1") => 1_i64,
                Some("0") => 0_i64,
                _ => return Err(openrust::abort(422).into()),
            };
            groups = groups.r#where("enabled", "=", flag);
        }
        if let Some(member) = request.query(Some("member_id"))? {
            let user = member
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|id| *id > 0)
                .ok_or_else(|| openrust::abort(422))?;
            let mut memberships = Db::table(MEMBERS)?
                .select(["group_id"])
                .r#where("user_id", "=", user);
            groups = groups.where_in_sub("id", &mut memberships)?;
        }
        // 不带分页参数时兼容已有选项列表；分页时仅汇总当前页的成员数。
        let mut meta = None;
        if params.get("page").is_some() || params.get("per_page").is_some() {
            let (page, per_page, offset) = crate::panel::pagination(&params)?;
            let total = groups.clone_query().count_column("*").await?;
            meta = Some(openrust::http::PageMeta {
                page,
                per_page,
                total,
                total_pages: total.div_ceil(per_page),
            });
            groups = groups.offset(offset).limit(per_page);
        }
        let rows = groups.order_by_desc("id").get_rows().await?;
        let mut counts = BTreeMap::new();
        let mut members = Db::table(MEMBERS)?;
        if meta.is_some() {
            let ids = rows
                .iter()
                .map(|row| row.try_get::<i64>("id").map(Into::into))
                .collect::<Result<Vec<_>, _>>()?;
            members = members.where_in("group_id", ids);
        }
        for row in members
            .select(["group_id"])
            .select_raw("COUNT(*) AS members", vec![])
            .group_by(["group_id"])
            .get_rows()
            .await?
        {
            counts.insert(
                row.try_get::<i64>("group_id")?,
                row.try_get::<i64>("members")?,
            );
        }
        let mut items = vec![];
        for row in rows {
            let key = row.try_get::<i64>("id")?;
            items.push(json!({"id":key,"name":row.try_get::<String>("name")?,"code":row.try_get::<String>("code")?,"description":row.try_get::<String>("description")?,"enabled":row.try_get::<i64>("enabled")?!=0,"members":counts.get(&key).copied().unwrap_or_default()}));
        }
        let result = ApiResult::success(items);
        Response::json(
            StatusCode::OK,
            if let Some(meta) = meta {
                result.with_meta(meta)
            } else {
                result
            },
        )
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    code: String,
    description: Option<String>,
    enabled: bool,
}
fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut body = request.json_field(None).await?.unwrap_or_default();
        let original: Option<Group> = if request.method() == "PUT" {
            body.as_object_mut()
                .and_then(|v| v.remove("original"))
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| openrust::abort(422))?
        } else {
            None
        };
        let data: Group = serde_json::from_value(body).map_err(|_| openrust::abort(422))?;
        let name = data.name.trim();
        // 空说明经宿主输入中间件归一为 null，数据库统一保存空字符串。
        let description = data.description.unwrap_or_default();
        let code = data.code.trim().to_ascii_lowercase();
        if name.is_empty()
            || name.chars().count() > 100
            || description.chars().count() > 500
            || !(1..=64).contains(&code.len())
            || !code
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(openrust::abort(422).into());
        }
        let values = Values::new()
            .set("name", name.to_owned())
            .set("code", code)
            .set("description", description)
            .set("enabled", i64::from(data.enabled));
        let mut tx = crate::role_api::begin_access_change().await?;
        let (status, key) = if request.method() == "POST" {
            (
                StatusCode::CREATED,
                tx.table(GROUPS)
                    .insert_get_id(values, "id")
                    .await
                    .map_err(conflict)?,
            )
        } else {
            let key = id(request, "record")?;
            let current = tx
                .table(GROUPS)
                .r#where("id", "=", key)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?;
            if let Some(old) = original
                && (old.name != current.try_get::<String>("name")?
                    || old.code != current.try_get::<String>("code")?
                    || old.description.unwrap_or_default()
                        != current.try_get::<String>("description")?
                    || old.enabled != (current.try_get::<i64>("enabled")? != 0))
            {
                return Err(openrust::abort(409).into());
            }
            tx.table(GROUPS)
                .r#where("id", "=", key)
                .update(values)
                .await
                .map_err(conflict)?;
            (StatusCode::OK, key)
        };
        tx.commit().await?;
        Response::json(status, ApiResult::success(json!({"id":key})))
    })
}

fn users<const CANDIDATES: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = id(request, "record")?;
        if !Db::table(GROUPS)?.r#where("id", "=", key).exists().await? {
            return Err(HttpError::NotFound);
        }
        let mut ids = Db::table(MEMBERS)?
            .select(["user_id"])
            .r#where("group_id", "=", key);
        let mut query = Db::table("users")?;
        if let Some(filter) = request.query(Some("assignment"))? {
            if !Gate::allows(request, crate::organization_api::MANAGE, &[]).await? {
                return Err(openrust::abort(403).into());
            }
            query = crate::organization_api::filter_members(
                query,
                &crate::organization_api::catalog().await?,
                &filter,
            )?;
        }
        Ok(user_page(
            request,
            if CANDIDATES {
                query.where_not_in_sub("users.id", &mut ids)?
            } else {
                query.where_in_sub("users.id", &mut ids)?
            },
        )
        .await?
        .with_header("cache-control", "private, no-store"))
    })
}

fn change(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = id(request, "record")?;
        let delete = request.route_name() == Some("admin.api.groups.delete");
        let ids = if delete {
            None
        } else {
            Some(crate::panel::bulk_ids(request).await?)
        };
        let mut tx = crate::role_api::begin_access_change().await?;
        // 增减成员、停用和删除共用分组行锁，整批提交。
        let group = tx
            .table(GROUPS)
            .r#where("id", "=", key)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if let Some(ids) = ids {
            let attach = request.method() == "PUT";
            let values = ids.iter().copied().map(Into::into).collect::<Vec<_>>();
            if attach {
                if group.try_get::<i64>("enabled")? == 0 {
                    return Err(openrust::abort(409).into());
                }
                if tx
                    .table("users")
                    .select(["id"])
                    .where_in("id", values)
                    .order_by_column("id", "asc")
                    .lock_for_update()
                    .get_rows()
                    .await?
                    .len()
                    != ids.len()
                {
                    return Err(HttpError::NotFound);
                }
                let rows: Vec<_> = ids
                    .iter()
                    .map(|user| {
                        BTreeMap::from([
                            ("group_id".to_owned(), key.into()),
                            ("user_id".to_owned(), (*user).into()),
                        ])
                    })
                    .collect();
                tx.table(MEMBERS).insert(&rows).await.map_err(conflict)?;
            } else if tx
                .table(MEMBERS)
                .r#where("group_id", "=", key)
                .where_in("user_id", values)
                .delete()
                .await?
                != ids.len() as u64
            {
                return Err(openrust::abort(409).into());
            }
            #[cfg(feature = "activitylog")]
            request
                .parts_mut()
                .extensions
                .insert(crate::panel::ActionInfo(
                    if attach { "attach" } else { "detach" },
                    ids.into_iter().collect(),
                ));
        } else {
            if tx
                .table(MEMBERS)
                .r#where("group_id", "=", key)
                .lock_for_update()
                .first_row()
                .await?
                .is_some()
            {
                return Err(openrust::abort(409).into());
            }
            tx.table(GROUPS).r#where("id", "=", key).delete().await?;
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}
