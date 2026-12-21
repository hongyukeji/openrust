//! 通过宿主的 AI Manager 核对具名文本提供者。页面读取不会生成模型请求。
use crate::{Block, Page};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::Config,
};
use openrust_ai::Ai;

pub struct AiProviders;

impl Page for AiProviders {
    const PATH: &'static str = "ai-providers";
    const LABEL: &'static str = "AI 提供者";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let manager = Ai::manager().map_err(super::operations::unavailable)?;
            let default = manager.get_default_instance().ok();
            let config = Config::get("ai.providers")?.unwrap_or_default();
            let providers = config
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, profile)| {
                    let driver = profile["driver"].as_str().unwrap_or("未配置");
                    let configured_model = profile["models"]["text"]["default"].as_str();
                    let value = match manager
                        .text_provider(Some(name))
                        .and_then(|provider| provider.default_text_model().map(str::to_owned))
                    {
                        Ok(model) => format!("{driver} · {model}"),
                        Err(_) if configured_model.is_some() => {
                            format!("{driver} · 无法加载具名文本模型")
                        }
                        Err(_) => format!("{driver} · 未配置可用文本模型"),
                    };
                    let value = if default.as_deref() == Some(name) {
                        format!("{value} · 默认")
                    } else {
                        value
                    };
                    (name.clone(), value)
                })
                .collect::<Vec<_>>();
            Ok(if providers.is_empty() {
                vec![Block::Text {
                    title: "AI 提供者".into(),
                    body: "未登记具名 AI 提供者".into(),
                }]
            } else {
                vec![Block::Details {
                    title: "文本模型".into(),
                    items: providers,
                }]
            })
        })
    }
}
