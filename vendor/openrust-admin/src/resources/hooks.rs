//! 可见插槽按资源默认、业务追加和宿主替换顺序装配。回调只收到当前账号。
use super::{Registry, Resource, ResourceSlot};
use crate::Block;
use openrust::routing::RoutingError;
use serde_json::Value;
use std::{collections::BTreeMap, panic::Location};

type Render = fn(&Value) -> Vec<Block>;

/// 同一资源同一插槽下，名称唯一。宿主可显式替换 default 或一个已注册的业务钩子。
pub struct ResourceHook {
    path: &'static str,
    slot: ResourceSlot,
    name: &'static str,
    priority: i16,
    replaces: Option<&'static str>,
    render: Render,
    origin: &'static Location<'static>,
}

impl ResourceHook {
    #[track_caller]
    pub const fn new<R: Resource>(slot: ResourceSlot, name: &'static str, render: Render) -> Self {
        Self {
            path: R::PATH,
            slot,
            name,
            priority: 0,
            replaces: None,
            render,
            origin: Location::caller(),
        }
    }

    pub const fn priority(mut self, value: i16) -> Self {
        self.priority = value;
        self
    }

    pub const fn replace(mut self, name: &'static str) -> Self {
        self.replaces = Some(name);
        self
    }

    fn error(&self, message: &str) -> RoutingError {
        RoutingError::ExtensionRegistration {
            source: format!(
                "后台插槽 {}.{:?} 的钩子 {} ({}) {message}",
                self.path, self.slot, self.name, self.origin
            )
            .into(),
        }
    }
}

crate::__inventory::collect!(ResourceHook);

#[macro_export]
macro_rules! register_resource_hook {
    ($hook:expr) => {
        $crate::__inventory::submit! { $hook }
    };
}

#[derive(Default)]
struct Slot {
    replace_default: bool,
    callbacks: Vec<Render>,
}
#[derive(Default)]
pub(super) struct Hooks(BTreeMap<(&'static str, ResourceSlot), Slot>);

impl Hooks {
    pub(super) fn build(registry: &Registry) -> Result<Self, RoutingError> {
        let mut groups = BTreeMap::<_, BTreeMap<_, &ResourceHook>>::new();
        for hook in crate::__inventory::iter::<ResourceHook> {
            if !registry.has_resource(hook.path) {
                return Err(hook.error("未找到注册的资源"));
            }
            if hook.name.trim() != hook.name || hook.name.is_empty() || hook.name == "default" {
                return Err(hook.error("需要非空标识，default 由资源保留"));
            }
            let group = groups.entry((hook.path, hook.slot)).or_default();
            if let Some(first) = group.insert(hook.name, hook) {
                return Err(hook.error(&format!("与 {} 的标识重复", first.origin)));
            }
        }
        let mut slots = Self::default();
        for (key, group) in groups {
            let mut replaced = BTreeMap::<_, &ResourceHook>::new();
            for hook in group.values() {
                let Some(name) = hook.replaces else { continue };
                if name != "default" {
                    let target = group
                        .get(name)
                        .ok_or_else(|| hook.error(&format!("找不到替换目标 {name}")))?;
                    // 替换仅能指向第一、二阶段，禁止替换链和循环。
                    if target.replaces.is_some() {
                        return Err(hook.error(&format!("不能再次替换 {name} ({})", target.origin)));
                    }
                }
                if let Some(first) = replaced.insert(name, hook) {
                    return Err(hook.error(&format!(
                        "与 {} ({}) 重复替换 {name}",
                        first.name, first.origin
                    )));
                }
            }
            let mut hooks: Vec<_> = group
                .values()
                .filter(|h| !replaced.contains_key(h.name))
                .collect();
            hooks.sort_by_key(|h| (h.replaces.is_some(), h.priority, h.name));
            slots.0.insert(
                key,
                Slot {
                    replace_default: replaced.contains_key("default"),
                    callbacks: hooks.into_iter().map(|h| h.render).collect(),
                },
            );
        }
        Ok(slots)
    }
}

impl Registry {
    pub(super) fn blocks<R: Resource>(&self, slot: ResourceSlot, actor: &Value) -> Vec<Block> {
        let Some(plan) = self
            .hooks
            .get()
            .and_then(|hooks| hooks.0.get(&(R::PATH, slot)))
        else {
            return R::blocks(slot, actor);
        };
        let mut blocks = if plan.replace_default {
            Vec::new()
        } else {
            R::blocks(slot, actor)
        };
        for render in &plan.callbacks {
            blocks.extend(render(actor));
        }
        blocks
    }
}
