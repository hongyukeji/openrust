use super::catalog;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    href: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unplaced: bool,
    resource: String,
    label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    subgroups: Vec<String>,
    #[serde(default, skip_serializing_if = "Options::empty")]
    options: Options,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    personal: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    personal_tasks: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dashboard_order: Option<u16>,
}

#[derive(Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    labels: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ability: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    disabled: bool,
}

impl Options {
    fn empty(&self) -> bool {
        *self == Self::default()
    }

    fn check(&self, resource: &str, names: &BTreeSet<String>) -> Result<(), HttpError> {
        const LOCALES: [&str; 18] = [
            "en", "zh-Hans", "zh-Hant", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar", "hi",
            "id", "vi", "th", "tr", "nl",
        ];
        const ICONS: [&str; 12] = [
            "articles",
            "media",
            "menus",
            "settings",
            "todos",
            "tags",
            "roles",
            "audit",
            "organization",
            "notifications",
            "briefing",
            "history",
        ];
        if self.labels.iter().any(|(locale, name)| {
            !LOCALES.contains(&locale.as_str())
                || name.trim().is_empty()
                || name.trim() != name
                || name.chars().count() > 100
        }) || self
            .icon
            .as_deref()
            .is_some_and(|icon| !ICONS.contains(&icon))
            || self
                .ability
                .as_ref()
                .is_some_and(|name| !names.contains(name))
        {
            return Err(
                openrust::abort_with(422, "请核对菜单语言、名称、图标和已登记的权限").into(),
            );
        }
        if resource == "menus" && (self.hidden || self.disabled || self.ability.is_some()) {
            return Err(openrust::abort_with(422, "菜单设置入口必须可用").into());
        }
        Ok(())
    }

    fn store(&self) -> Result<Value, HttpError> {
        if self.empty() {
            return Ok(Value::Null);
        }
        Ok(Value::Text(
            serde_json::to_string(self).map_err(|_| openrust::abort(500))?,
        ))
    }
}

// 跳转目标只来自宿主配置。数据库存放菜单位置和显示选项，不接受编辑者指定任意 URL。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    label: String,
    ability: Option<String>,
    route: Option<String>,
    url: Option<String>,
}

impl Link {
    fn destination(&self) -> Option<String> {
        let href = match (&self.route, &self.url) {
            (Some(name), None) => openrust::support::facades::Url::route(name, &[], false).ok()?,
            (None, Some(url)) => url.clone(),
            _ => return None,
        };
        if href
            .bytes()
            .any(|b| b.is_ascii_control() || matches!(b, b'\\' | b' '))
        {
            return None;
        }
        if self.route.is_some() {
            return (href.starts_with('/') && !href.starts_with("//")).then_some(href);
        }
        let uri = href.parse::<openrust::http::Uri>().ok()?;
        let host = uri.host()?;
        // 仅允许显式 HTTPS 域名，禁止用户信息、端口和浏览器会重新解释的主机名。
        (href.starts_with("https://")
            && !host.is_empty()
            && uri.authority()?.as_str() == host
            && host.split('.').all(|part| {
                !part.is_empty()
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }))
        .then_some(href)
    }
}

async fn destinations(
    request: &mut Request,
    allowed: &mut BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, HttpError> {
    let mut links = BTreeMap::new();
    let Some(config) = Config::get("admin.menu_links")? else {
        return Ok(links);
    };
    let gate = openrust::support::facades::Gate::for_request(request).await?;
    for (key, value) in config
        .as_object()
        .ok_or_else(|| openrust::abort_with(500, "后台菜单链接配置必须是对象"))?
    {
        if key.is_empty()
            || key.len() > 95
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            continue;
        }
        let Ok(link) = serde_json::from_value::<Link>(value.clone()) else {
            continue;
        };
        if link.label.trim().is_empty() || link.label.chars().count() > 100 {
            continue;
        }
        if let Some(ref ability) = link.ability
            && !gate.allows(ability, &[]).await?
        {
            continue;
        }
        if let Some(href) = link.destination() {
            let resource = format!("link:{key}");
            allowed.insert(resource.clone(), link.label);
            links.insert(resource, href);
        }
    }
    Ok(links)
}

// 写入按宿主上限校验，读取保留更深的已有路径，允许管理员调低上限后重新编排。
pub(crate) const MAX_DEPTH: usize = 32;

fn menu_depth() -> Result<usize, HttpError> {
    let Some(value) = Config::get("admin.menu_depth")? else {
        return Ok(4);
    };
    value
        .as_u64()
        .and_then(|value| usize::try_from(value).ok())
        .filter(|depth| (2..=MAX_DEPTH).contains(depth))
        .ok_or_else(|| openrust::abort_with(500, "admin.menu_depth 应为 2 到 32 的整数").into())
}

#[derive(PartialEq)]
struct Placement<'a> {
    href: Option<&'a str>,
    unplaced: bool,
    resource: &'a str,
    label: &'a str,
    group: Option<&'a str>,
    subgroups: &'a [String],
    options: &'a Options,
}

impl Item {
    fn placement(&self) -> Placement<'_> {
        Placement {
            href: self.href.as_deref(),
            unplaced: self.unplaced,
            resource: &self.resource,
            label: &self.label,
            group: self.group.as_deref(),
            subgroups: &self.subgroups,
            options: &self.options,
        }
    }

    fn path(&self) -> impl Iterator<Item = &String> {
        self.group.iter().chain(&self.subgroups)
    }

    fn validate_path(&self, depth: usize) -> Result<(), HttpError> {
        let mut seen = BTreeSet::new();
        if (!self.subgroups.is_empty() && self.group.is_none())
            || self.subgroups.len() >= depth
            || self.path().any(|name| {
                name.trim().is_empty()
                    || name.trim() != name
                    || name.chars().count() > 100
                    || !seen.insert(name)
            })
        {
            return Err(openrust::abort_with(
                422,
                "菜单目录超过允许层级或名称为空、重复、带有首尾空格",
            )
            .into());
        }
        Ok(())
    }
}

// 按目录编号回溯。资源和父目录的写入顺序无关，子目录可在不同路径下同名。
fn paths(rows: &[openrust::database::Row]) -> Result<BTreeMap<i64, Vec<String>>, HttpError> {
    let mut parents = BTreeMap::new();
    for row in rows {
        if row.try_get::<Option<String>>("resource")?.is_none() {
            parents.insert(
                row.try_get::<i64>("id")?,
                (
                    row.try_get::<Option<i64>>("parent_id")?,
                    row.try_get::<String>("name")?,
                ),
            );
        }
    }
    let mut result = BTreeMap::new();
    for id in parents.keys() {
        let mut current = Some(*id);
        let mut path = Vec::new();
        while let Some(key) = current {
            if path.len() >= MAX_DEPTH {
                return Err(openrust::abort_with(409, "菜单目录存在循环或层级超限").into());
            }
            let (parent, name) = parents
                .get(&key)
                .ok_or_else(|| openrust::abort_with(409, "菜单上级目录不存在"))?;
            path.push(name.clone());
            current = *parent;
        }
        path.reverse();
        result.insert(*id, path);
    }
    Ok(result)
}

fn project(
    registry: &crate::panel::Registry,
    mut remaining: BTreeMap<String, String>,
    destinations: &BTreeMap<String, String>,
    rows: &[openrust::database::Row],
) -> Result<Vec<Item>, HttpError> {
    let folders = paths(rows)?;
    let mut items = Vec::new();
    for row in rows {
        if let Some(resource) = row.try_get::<Option<String>>("resource")?
            && remaining.remove(&resource).is_some()
        {
            let path = match row.try_get::<Option<i64>>("parent_id")? {
                None => &[][..],
                Some(id) => folders
                    .get(&id)
                    .ok_or_else(|| openrust::abort_with(409, "菜单目录不存在"))?
                    .as_slice(),
            };
            items.push(Item {
                href: destinations.get(&resource).cloned(),
                unplaced: false,
                dashboard_order: registry.menu_defaults(&resource).1,
                resource,
                label: row.try_get::<String>("name")?,
                group: path.first().cloned(),
                options: row
                    .try_get::<Option<String>>("options")?
                    .map(|raw| serde_json::from_str(&raw))
                    .transpose()
                    .map_err(|_| openrust::abort_with(409, "菜单显示选项无法读取"))?
                    .unwrap_or_default(),
                subgroups: path.iter().skip(1).cloned().collect(),
                personal: false,
                personal_tasks: false,
            });
        }
    }
    items.extend(remaining.into_iter().map(|(resource, label)| {
        let (group, dashboard_order) = registry.menu_defaults(&resource);
        Item {
            href: destinations.get(&resource).cloned(),
            unplaced: destinations.contains_key(&resource),
            resource,
            label,
            group: group.map(str::to_owned),
            subgroups: Vec::new(),
            options: Options::default(),
            dashboard_order,
            personal: false,
            personal_tasks: false,
        }
    }));
    Ok(items)
}

pub fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        // 资源消费者默认读取资源。菜单编辑器显式展开可单独编排的页面。
        let mut remaining = match request
            .query(Some("pages"))?
            .as_ref()
            .and_then(|v| v.as_str())
        {
            None | Some("0") => crate::panel::visible(request).await?,
            Some("1") => catalog::entries(request).await?,
            _ => return Err(openrust::abort(422).into()),
        };
        let links = destinations(request, &mut remaining).await?;
        let rows = Db::table("admin_menus")?
            .order_by_column("position", "asc")
            .order_by_column("id", "asc")
            .get_rows()
            .await?;
        let registry = App::make::<crate::panel::Registry>().await?;
        let mut items = project(&registry, remaining, &links, &rows)?;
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
        // 管理者须能找回已停用的入口。额外能力只缩小菜单范围，目标请求仍独立授权。
        if items.iter().any(|i| i.unplaced || !i.options.empty()) {
            let gate = openrust::support::facades::Gate::for_request(request).await?;
            if !gate.allows("admin.menus.manage", &[]).await? {
                let mut filtered = Vec::new();
                for item in items {
                    if item.unplaced || item.options.disabled || item.options.hidden {
                        continue;
                    }
                    if let Some(key) = &item.options.ability
                        && !gate.allows(key, &[]).await?
                    {
                        continue;
                    }
                    filtered.push(item);
                }
                items = filtered;
            }
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(items).with_field("menu_depth", menu_depth()?),
        )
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
        let mut allowed = if items.iter().any(|i| {
            i.resource.starts_with('@')
                || matches!(
                    i.resource.as_str(),
                    "team-tasks"
                        | "announcements"
                        | "message-templates"
                        | "send-message"
                        | "deliveries"
                        | "transfers"
                )
        }) {
            catalog::entries(request).await?
        } else {
            crate::panel::visible(request).await?
        };
        let links = destinations(request, &mut allowed).await?;
        let registry = App::make::<crate::panel::Registry>().await?;
        let depth = menu_depth()?;
        let names = registry.names();
        let mut seen = BTreeSet::new();
        for item in &items {
            if !allowed.contains_key(&item.resource) {
                return Err(openrust::abort(403).into());
            }
            if item.href.as_ref() != links.get(&item.resource)
                || (item.unplaced && item.href.is_none())
            {
                return Err(openrust::abort_with(422, "菜单目标必须与宿主登记的链接一致").into());
            }
            item.validate_path(depth)?;
            item.options.check(&item.resource, &names)?;
            if !seen.insert(item.resource.as_str()) || item.label.trim().is_empty() {
                return Err(openrust::abort(422).into());
            }
        }
        let original = body
            .get("original")
            .map(|v| serde_json::from_value::<Vec<Item>>(v.clone()))
            .transpose()
            .map_err(|_| openrust::abort(422))?;
        if original.is_none() && items.iter().any(|item| item.href.is_some()) {
            return Err(openrust::abort_with(422, "编辑链接需要原菜单快照").into());
        }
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
            let current = project(&registry, allowed, &links, &existing)?;
            let visible = current
                .iter()
                .filter(|item| seen.contains(item.resource.as_str()));
            if !visible
                .map(Item::placement)
                .eq(before.iter().map(Item::placement))
            {
                return Err(openrust::abort_with(409, "菜单已变化，请重新载入后核对").into());
            }
        }
        let folders = paths(&existing)?;
        let mut groups: BTreeMap<Vec<String>, i64> = folders
            .iter()
            .map(|(id, path)| (path.clone(), *id))
            .collect();
        if groups.len() != folders.len() {
            return Err(openrust::abort_with(409, "同一路径存在重复菜单目录").into());
        }
        let mut replaced = Vec::new();
        let mut used = BTreeSet::new();
        for row in existing {
            let id = row.try_get::<i64>("id")?;
            match row.try_get::<Option<String>>("resource")? {
                None => {}
                Some(resource) if seen.contains(resource.as_str()) => {
                    replaced.push(id);
                }
                _ => {
                    if let Some(parent) = row.try_get::<Option<i64>>("parent_id")? {
                        let path = folders
                            .get(&parent)
                            .ok_or_else(|| openrust::abort_with(409, "菜单目录不存在"))?;
                        for depth in 1..=path.len() {
                            used.insert(groups[&path[..depth]]);
                        }
                    }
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
        for (index, item) in items.iter().filter(|item| !item.unplaced).enumerate() {
            let mut parent_id = Value::Null;
            let mut path = Vec::new();
            for group in item.path() {
                path.push(group.clone());
                let parent = if let Some(id) = groups.get(&path) {
                    *id
                } else {
                    let id = tx
                        .table("admin_menus")
                        .insert_get_id(
                            Values::new()
                                .set("name", group.clone())
                                .set("parent_id", parent_id),
                            "id",
                        )
                        .await?;
                    groups.insert(path.clone(), id);
                    id
                };
                used.insert(parent);
                parent_id = parent.into();
            }
            rows.push(BTreeMap::from([
                ("resource".into(), item.resource.clone().into()),
                ("name".into(), item.label.trim().into()),
                ("options".into(), item.options.store()?),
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
