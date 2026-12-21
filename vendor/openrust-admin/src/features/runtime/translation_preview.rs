//! 仅预览操作者指定的纯文本，独立授权，不读取或发布应用词条。
use super::operations::unavailable;
use crate::{Block, Field, FieldType, Page, ToolForm};
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_translate::Translate;

pub struct TranslationPreview;

impl Page for TranslationPreview {
    const PATH: &'static str = "translation-preview";
    const LABEL: &'static str = "机器翻译预览";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("text", "公开原文（将发送到默认翻译服务）")
                .kind(FieldType::Textarea)
                .writable("required|string|max:2000"),
            Field::new("target", "目标语言（如 zh-Hans）").writable("required|string|max:64"),
        ],
        handle: preview,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            Ok(vec![Block::Text {
                title: "提交前请确认".into(),
                body: "请勿提交隐私或密钥。提交可能产生服务费，译文仅供校对，不会自动发布。".into(),
            }])
        })
    }
}

fn preview(
    _: &mut Request,
    input: serde_json::Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let text = input["text"].as_str().ok_or_else(|| openrust::abort(422))?;
        let target = input["target"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?;
        let request = openrust_translate::TranslationRequest::new(text, target)
            .map_err(|_| openrust::abort(422))?;
        let translated = Translate::translate_request(request)
            .await
            .map_err(unavailable)?;
        Ok(vec![Block::Text {
            title: "待校对译文".into(),
            body: translated.into_text(),
        }])
    })
}
