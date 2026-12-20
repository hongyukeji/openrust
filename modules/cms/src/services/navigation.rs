//! 一次读取导航，一次批量核对公开目标。停用节点及不可见链接的整条分支都不输出。
use crate::repositories::navigation;
use openrust::http::HttpError;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) async fn check_target(actor: &Value, input: &Value) -> Result<(), HttpError> {
    if let Some(target) = input.get("entry_id").filter(|v| !v.is_null()) {
        let id = target.as_i64().or_else(|| target.as_str()?.parse().ok());
        let owner = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
        if !navigation::available(owner, id.unwrap_or_default()).await? {
            return Err(super::invalid("navigation", "entry_id", "unavailable"));
        }
    }
    Ok(())
}

struct Item {
    parent: i64,
    owner: i64,
    title: String,
    target: Option<i64>,
    slug: Option<String>,
}

#[derive(Default)]
struct Menu {
    items: BTreeMap<i64, Item>,
    children: BTreeMap<i64, Vec<i64>>,
}

impl Menu {
    fn render(self) -> Vec<Value> {
        // 从有实际目标的节点向上标记有效分组。每条边只走一次，不递归执行模板。
        let mut live = BTreeSet::new();
        for (&id, item) in &self.items {
            if item.target.is_none() {
                continue;
            }
            let mut cursor = id;
            while let Some(node) = self.items.get(&cursor) {
                if node.owner != item.owner || !live.insert(cursor) {
                    break;
                }
                cursor = node.parent;
            }
        }
        let mut result = Vec::new();
        let mut stack = Vec::new();
        if let Some(roots) = self.children.get(&0) {
            stack.extend(roots.iter().rev().copied());
        }
        while let Some(id) = stack.pop() {
            if id == 0 {
                result.push(json!({"end":true}));
                continue;
            }
            if !live.contains(&id) {
                continue;
            }
            let item = &self.items[&id];
            let children = self
                .children
                .get(&id)
                .into_iter()
                .flatten()
                .filter(|child| live.contains(*child) && self.items[*child].owner == item.owner);
            let start = stack.len();
            stack.push(0);
            stack.extend(children.rev().copied());
            let branch = stack.len() > start + 1;
            if !branch {
                stack.pop();
            }
            result.push(json!({"end":false,"branch":branch,"title":item.title,"slug":item.slug,"entry":item.target}));
        }
        result
    }
}

pub(crate) async fn menus() -> Result<(Vec<Value>, Vec<Value>), HttpError> {
    let rows = navigation::nodes().await?;
    if rows.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut targets = BTreeMap::new();
    for row in navigation::targets().await? {
        let slug = row.try_get::<Option<String>>("page_slug")?;
        if slug.as_deref().is_none_or(super::site::valid) {
            targets.insert(
                (row.try_get::<i64>("owner_id")?, row.try_get::<i64>("id")?),
                slug,
            );
        }
    }
    let mut header = Menu::default();
    let mut footer = Menu::default();
    for row in rows {
        let menu = match row.try_get::<String>("area")?.as_str() {
            "header" => &mut header,
            "footer" => &mut footer,
            _ => continue,
        };
        let owner = row.try_get::<i64>("owner_id")?;
        let target = row.try_get::<Option<i64>>("entry_id")?;
        let slug = match target {
            Some(id) => match targets.get(&(owner, id)) {
                Some(slug) => slug.clone(),
                None => continue,
            },
            None => None,
        };
        let id = row.try_get::<i64>("id")?;
        let parent = row.try_get::<i64>("parent_id")?;
        menu.items.insert(
            id,
            Item {
                parent,
                owner,
                title: row.try_get("title")?,
                target,
                slug,
            },
        );
        menu.children.entry(parent).or_default().push(id);
    }
    Ok((header.render(), footer.render()))
}
