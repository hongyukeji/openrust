//! 仅允许宿主指定的布尔特性，作用域来自当前登录模型，不能指定其他成员或全局范围。
use super::operations::unavailable;
use crate::{Block, Field, Page, ToolForm};
use openrust::{
    contracts::auth::Authenticatable,
    database::eloquent::Model,
    http::{HttpError, HttpFuture, Request},
    support::facades::Auth,
};
use openrust_pennant::{Feature, PendingScopedFeatureInteraction, Scope};
use std::marker::PhantomData;

/// 宿主只应列出允许本人试用的功能，不得用作权限或计费开关。
pub trait PersonalFeatures: Model + Authenticatable {
    /// 已定义的 Pennant 特性名和用户可读的影响说明。
    const SWITCHES: &'static [(&'static str, &'static str)];
}

/// 已登录成员试用自己权限范围内的功能。恢复时删除个人取值，下次按宿主规则解析。
pub struct FeatureSwitches<U>(PhantomData<U>);

impl<U: PersonalFeatures> Page for FeatureSwitches<U> {
    const PATH: &'static str = "personal-features";
    const LABEL: &'static str = "个人功能试用";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("feature", "功能")
                .options(U::SWITCHES)
                .writable("required|string|max:255"),
            Field::new("operation", "仅对本人生效")
                .options(&[
                    ("activate", "启用"),
                    ("deactivate", "停用"),
                    ("forget", "恢复应用规则"),
                ])
                .writable("required|string|in:activate,deactivate,forget"),
        ],
        handle: submit::<U>,
    });

    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async move {
            let personal = personal::<U>(request).await?;
            let names = U::SWITCHES
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>();
            let values = personal.values(&names).await.map_err(unavailable)?;
            let mut items = Vec::new();
            for &(name, label) in U::SWITCHES {
                let enabled = values
                    .get(name)
                    .and_then(serde_json::Value::as_bool)
                    .ok_or_else(|| openrust::abort(409))?;
                items.push((
                    label.into(),
                    if enabled { "已启用" } else { "已停用" }.into(),
                ));
            }
            Ok(vec![Block::Details {
                title: "试用只影响当前账号，不改变站点配置和已安装扩展".into(),
                items,
            }])
        })
    }
}

async fn personal<U: PersonalFeatures>(
    request: &mut Request,
) -> Result<PendingScopedFeatureInteraction, HttpError> {
    let user = Auth::user(request)
        .await?
        .ok_or(HttpError::Unauthenticated)?;
    let model = user
        .wrapped_auth_user()
        .unwrap_or(user.as_ref())
        .downcast_ref::<U>()
        .ok_or_else(|| openrust::abort(403))?;
    let scope = Scope::from_model(model).map_err(unavailable)?;
    let store = Feature::store(None).map_err(unavailable)?;
    let defined = store
        .defined_features_for_scope(&scope)
        .map_err(unavailable)?;
    if U::SWITCHES.is_empty()
        || U::SWITCHES
            .iter()
            .any(|(key, _)| !defined.iter().any(|v| v == key))
    {
        return Err(openrust::abort_with(409, "请核对个人试用功能与宿主特性定义").into());
    }
    Ok(store.r#for(scope))
}

fn submit<U: PersonalFeatures>(
    request: &mut Request,
    values: serde_json::Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let &(name, label) = U::SWITCHES
            .iter()
            .find(|(key, _)| values["feature"] == *key)
            .ok_or_else(|| openrust::abort(422))?;
        let personal = personal::<U>(request).await?;
        if !personal
            .value(name)
            .await
            .map_err(unavailable)?
            .is_boolean()
        {
            return Err(openrust::abort_with(409, "此功能不是布尔开关").into());
        }
        let result = match values["operation"].as_str() {
            Some("activate") => {
                personal.activate(name).await.map_err(unavailable)?;
                "已启用"
            }
            Some("deactivate") => {
                personal.deactivate(name).await.map_err(unavailable)?;
                "已停用"
            }
            Some("forget") => {
                personal.forget(&[name]).await.map_err(unavailable)?;
                "已恢复应用规则"
            }
            _ => return Err(openrust::abort(422).into()),
        };
        Ok(vec![Block::Text {
            title: label.into(),
            body: format!("{result}，仅对本人有效"),
        }])
    })
}
