//! 当前进程的能力目录及已下线能力的授权清理。目录本身始终由代码提供。
use crate::{
    panel::{Registry, abilities},
    role_api::{actor_id, administrator, begin_access_change, id},
};
use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Db},
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn routes(router: &mut Router) {
    router
        .get("/permissions", index)
        .name("admin.api.permissions.index")
        .can("admin.roles.manage", &[]);
    router
        .post("/roles/{role}/permissions/sync", sync)
        .name("admin.api.permissions.sync")
        .can("admin.roles.manage", &[]);
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let registry = App::make::<Registry>().await?;
        let allowed = abilities(request).await?;
        let labels = registry.permission_labels(&allowed)?;
        let mut stale = Vec::new();
        let actor = actor_id(request).await?;
        let mut tx = Db::begin_transaction().await?;
        if administrator(&mut tx, actor).await? {
            // 未获授的已登记能力也不能被误判为下线。
            let names = registry.names();
            let mut grants = BTreeMap::<i64, BTreeSet<String>>::new();
            for row in tx.table("admin_role_permissions").get_rows().await? {
                grants
                    .entry(row.try_get("role_id")?)
                    .or_default()
                    .insert(row.try_get("ability")?);
            }
            for row in tx
                .table("admin_roles")
                .r#where("name", "<>", "administrator")
                .order_by_column("id", "asc")
                .get_rows()
                .await?
            {
                let role = row.try_get::<i64>("id")?;
                let Some(keys) = grants.get(&role) else {
                    continue;
                };
                let missing = keys.difference(&names).collect::<Vec<_>>();
                if !missing.is_empty() && keys.intersection(&names).all(|key| allowed.contains(key))
                {
                    stale.push(json!({"role":role,"name":row.try_get::<String>("name")?,"original":keys,"inactive":missing}));
                }
            }
        }
        tx.commit().await?;
        Ok(Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"abilities":allowed,"permission_labels":labels,"stale":stale}),
            ),
        )?
        .with_header("cache-control", "private, no-store"))
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Sync {
    name: String,
    original: BTreeSet<String>,
    inactive: BTreeSet<String>,
}

fn sync(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let role = id(request, "role")?;
        let actor = actor_id(request).await?;
        let input: Sync =
            serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                .map_err(|_| openrust::abort(422))?;
        if input.inactive.is_empty() || !input.inactive.is_subset(&input.original) {
            return Err(openrust::abort(422).into());
        }
        let allowed = abilities(request).await?;
        let names = App::make::<Registry>().await?.names();
        let mut tx = begin_access_change().await?;
        if !administrator(&mut tx, actor).await? {
            return Err(openrust::abort(403).into());
        }
        let row = tx
            .table("admin_roles")
            .r#where("id", "=", role)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let name = row.try_get::<String>("name")?;
        if name == "administrator" {
            return Err(openrust::abort(403).into());
        }
        let keys = tx
            .table("admin_role_permissions")
            .r#where("role_id", "=", role)
            .order_by_column("ability", "asc")
            .lock_for_update()
            .pluck::<String>("ability")
            .await?
            .into_iter()
            .collect::<BTreeSet<_>>();
        if keys.intersection(&names).any(|key| !allowed.contains(key)) {
            return Err(openrust::abort(403).into());
        }
        // 另一实例可能仍启用该模块。对照本节点注册表重新计算，任何差异都要求重新预览。
        if name != input.name
            || keys != input.original
            || !keys.difference(&names).eq(input.inactive.iter())
        {
            return Err(openrust::abort(409).into());
        }
        let removed = tx
            .table("admin_role_permissions")
            .r#where("role_id", "=", role)
            .where_in(
                "ability",
                input.inactive.into_iter().map(Into::into).collect(),
            )
            .delete()
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("remove_inactive", vec![role]));
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"removed":removed})),
        )
    })
}
