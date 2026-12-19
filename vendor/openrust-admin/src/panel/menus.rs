use crate::panel::visible;
use openrust::{
    contracts::validation::Validator as _,
    database::{Value, query::Values},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{App, Config, Db, Validator},
    validation::{Data, RuleSet},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Item {
    resource: String,
    label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    personal: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    personal_tasks: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dashboard_order: Option<u16>,
}

fn project(
    registry: &crate::panel::Registry,
    mut remaining: BTreeMap<String, String>,
    rows: &[openrust::database::Row],
) -> Result<Vec<Item>, HttpError> {
    let mut groups = BTreeMap::new();
    let mut items = Vec::new();
    for row in rows {
        let label = row.try_get::<String>("name")?;
        match row.try_get::<Option<String>>("resource")? {
            None => {
                groups.insert(row.try_get::<i64>("id")?, label);
            }
            Some(resource) if remaining.remove(&resource).is_some() => {
                let group = row
                    .try_get::<Option<i64>>("parent_id")?
                    .and_then(|id| groups.get(&id).cloned());
                items.push(Item {
                    dashboard_order: registry.menu_defaults(&resource).1,
                    resource,
                    label,
                    group,
                    personal: false,
                    personal_tasks: false,
                });
            }
            _ => {}
        }
    }
    items.extend(remaining.into_iter().map(|(resource, label)| {
        let (group, dashboard_order) = registry.menu_defaults(&resource);
        Item {
            resource,
            label,
            group: group.map(str::to_owned),
            dashboard_order,
            personal: false,
            personal_tasks: false,
        }
    }));
    Ok(items)
}

pub fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let remaining = visible(request).await?;
        let rows = Db::table("admin_menus")?
            .order_by_column("position", "asc")
            .order_by_column("id", "asc")
            .get_rows()
            .await?;
        let registry = App::make::<crate::panel::Registry>().await?;
        let mut items = project(&registry, remaining, &rows)?;
        // 位置由宿主指定，只标记已经获准显示的页面，保存菜单时不采纳客户端的位置声明。
        let configured = Config::get("admin.personal_pages")?.unwrap_or_default();
        let tasks = registry.personal_tasks();
        for item in &mut items {
            item.personal_tasks = tasks && item.resource == "todos";
            item.personal = item.resource == "notifications"
                || item.personal_tasks
                || (crate::panel::valid_path(&item.resource)
                    && configured
                        .as_array()
                        .is_some_and(|keys| keys.iter().any(|key| key == &item.resource)));
        }
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}

pub fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let rules = RuleSet::parse([
            ("items", "required|array|max:500"),
            ("items.*.resource", "required|string|distinct|max:100"),
            ("items.*.label", "required|string|max:100"),
            ("items.*.group", "nullable|string|max:100"),
        ])?;
        Validator::make(Data::new(body.clone())?, rules)?
            .validate()
            .await?;
        let items = serde_json::from_value::<Vec<Item>>(body["items"].clone())
            .map_err(|_| openrust::abort(422))?;
        let allowed = visible(request).await?;
        let mut seen = BTreeSet::new();
        for item in &items {
            if !allowed.contains_key(&item.resource) {
                return Err(openrust::abort(403).into());
            }
            if !seen.insert(item.resource.as_str()) || item.label.trim().is_empty() {
                return Err(openrust::abort(422).into());
            }
        }
        let original = body
            .get("original")
            .map(|v| serde_json::from_value::<Vec<Item>>(v.clone()))
            .transpose()
            .map_err(|_| openrust::abort(422))?;
        if let Some(before) = &original
            && (before.len() != seen.len()
                || before
                    .iter()
                    .map(|item| item.resource.as_str())
                    .collect::<BTreeSet<_>>()
                    != seen)
        {
            return Err(openrust::abort(422).into());
        }
        let mut tx = crate::role_api::begin_access_change().await?;
        // 首次保存时菜单表可能为空；在读取快照前锁住同一个稳定的管理员角色。
        tx.table("admin_roles")
            .select(["id"])
            .r#where("name", "=", "administrator")
            .lock_for_update()
            .first_row()
            .await?;
        // 只调整提交的资源，保留管理者不可见的入口和未启用包的设置。
        let existing = tx
            .table("admin_menus")
            .order_by_column("position", "asc")
            .order_by_column("id", "asc")
            .lock_for_update()
            .get_rows()
            .await?;
        if let Some(before) = original {
            let registry = App::make::<crate::panel::Registry>().await?;
            let current = project(&registry, allowed, &existing)?;
            let visible = current
                .iter()
                .filter(|item| seen.contains(item.resource.as_str()));
            fn placement(item: &Item) -> (&str, &str, Option<&str>) {
                (&item.resource, &item.label, item.group.as_deref())
            }
            if !visible.map(placement).eq(before.iter().map(placement)) {
                return Err(openrust::abort_with(409, "菜单已变化，请重新载入后核对").into());
            }
        }
        let mut groups = BTreeMap::new();
        let mut replaced = Vec::new();
        let mut used = BTreeSet::new();
        for row in existing {
            let id = row.try_get::<i64>("id")?;
            match row.try_get::<Option<String>>("resource")? {
                None => {
                    groups.insert(row.try_get::<String>("name")?, id);
                }
                Some(resource) if seen.contains(resource.as_str()) => {
                    replaced.push(id);
                }
                _ => {
                    used.extend(row.try_get::<Option<i64>>("parent_id")?);
                }
            }
        }
        if !replaced.is_empty() {
            tx.table("admin_menus")
                .where_integer_in_raw("id", replaced)
                .delete()
                .await?;
        }
        let mut rows = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let mut parent_id = Value::Null;
            if let Some(group) = item
                .group
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let parent = if let Some(id) = groups.get(group) {
                    *id
                } else {
                    let id = tx
                        .table("admin_menus")
                        .insert_get_id(Values::new().set("name", group.to_owned()), "id")
                        .await?;
                    groups.insert(group.to_owned(), id);
                    id
                };
                used.insert(parent);
                parent_id = parent.into();
            }
            rows.push(BTreeMap::from([
                ("resource".into(), item.resource.clone().into()),
                ("name".into(), item.label.trim().into()),
                ("position".into(), (index as i64 + 1).into()),
                ("parent_id".into(), parent_id),
            ]));
        }
        for batch in rows.chunks(200) {
            tx.table("admin_menus").insert(batch).await?;
        }
        let unused: Vec<_> = groups
            .into_values()
            .filter(|id| !used.contains(id))
            .collect();
        if !unused.is_empty() {
            tx.table("admin_menus")
                .where_integer_in_raw("id", unused)
                .delete()
                .await?;
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}
