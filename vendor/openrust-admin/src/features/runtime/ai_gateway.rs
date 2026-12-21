//! 从网关现有存储展示路由、限制和最近请求结果。
use crate::{Block, Page};
use openrust::http::{HttpError, HttpFuture, Request};

pub struct AiGatewayStatus;

impl Page for AiGatewayStatus {
    const PATH: &'static str = "ai-gateway";
    const LABEL: &'static str = "AI 网关";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let Some(status) = openrust_ai_gateway::operations::operational_status().await? else {
                return Ok(vec![Block::Text {
                    title: Self::LABEL.into(),
                    body: "AI 网关未启用".into(),
                }]);
            };
            let state = |active| {
                if active {
                    "已启用".into()
                } else {
                    "未启用".into()
                }
            };
            let mut blocks = vec![
                Block::Details {
                    title: "用量与限制".into(),
                    items: vec![
                        ("用量记录".into(), state(status.attempts.is_some())),
                        ("输出配额".into(), state(status.output_quota)),
                        ("预算".into(), state(status.budgets)),
                        ("计费".into(), state(status.billing)),
                    ],
                },
                Block::Details {
                    title: "模型路由".into(),
                    items: status
                        .models
                        .into_iter()
                        .map(|route| {
                            (
                                route.model,
                                route
                                    .targets
                                    .into_iter()
                                    .map(|(provider, model)| format!("{provider} / {model}"))
                                    .collect::<Vec<_>>()
                                    .join(" → "),
                            )
                        })
                        .collect(),
                },
            ];
            if !status.limits.is_empty() {
                blocks.push(Block::Details {
                    title: "分组上限".into(),
                    items: status
                        .limits
                        .into_iter()
                        .map(|rule| {
                            let mut limits = Vec::new();
                            if let Some(tokens) = rule.daily_output_tokens {
                                limits.push(format!("每日 {tokens} 输出 Token"));
                            }
                            if let Some(tokens) = rule.request_output_tokens {
                                limits.push(format!("单次 {tokens} 输出 Token"));
                            }
                            if let Some((currency, amount)) = rule.daily_budget {
                                limits.push(format!("每日预算 {amount} {currency}"));
                            }
                            (rule.group, limits.join(" · "))
                        })
                        .collect(),
                });
            }
            if let Some(attempts) = status.attempts {
                blocks.push(Block::Timeline {
                    title: "最近请求".into(),
                    items: attempts
                        .into_iter()
                        .map(|row| {
                            let tokens =
                                |n: Option<i64>| n.map_or_else(|| "未知".into(), |n| n.to_string());
                            let result = row.status.map_or_else(
                                || row.outcome.clone(),
                                |n| format!("{} · HTTP {n}", row.outcome),
                            );
                            (
                                format!("{} · {}", row.model, result),
                                format!(
                                    "{} · 请求 {} · 输入 {} · 输出 {}",
                                    row.provider,
                                    row.request_id,
                                    tokens(row.input_tokens),
                                    tokens(row.output_tokens)
                                ),
                            )
                        })
                        .collect(),
                });
            }
            Ok(blocks)
        })
    }
}
