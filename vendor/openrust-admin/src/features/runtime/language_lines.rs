//! 仅编辑宿主预置的公开纯文本。发布时锁定整行，仅读写目标语言。
use super::operations::unavailable;
use crate::{Block, Field, FieldType, Page, ToolForm};
use openrust::{
    database::{Value as Column, query::Values},
    http::{HttpError, HttpFuture, Request},
    localization::{Lang, Localizer, TranslationResource, canonical_locale},
    support::facades::{Db, Facade},
};
use openrust_localization_database::DatabaseLoader;
use serde_json::Value;
use std::marker::PhantomData;

/// 一个小型应用语言组。键与语言均为机器值、显示名对。
pub trait EditableMessages: Send + Sync + 'static {
    const GROUP: &'static str;
    const KEYS: &'static [(&'static str, &'static str)];
    const LOCALES: &'static [(&'static str, &'static str)];
}

/// 后台覆盖编辑和前台按请求读取共用相同的词条范围。
pub struct LanguageLines<C>(PhantomData<C>);

impl<C: EditableMessages> LanguageLines<C> {
    /// 每个请求按组选取一次快照。复用应用文件和回退语言，不替换进程级译器。
    pub async fn load(locale: &str) -> Result<Localizer, HttpError> {
        if C::GROUP == "*"
            || !C::LOCALES.iter().any(|&(v, _)| v == locale)
            || canonical_locale(locale).as_deref().ok() != Some(locale)
        {
            return Err(openrust::abort(422).into());
        }
        let current = Lang::get_facade_root().map_err(unavailable)?;
        let files = current.get_loader();
        let fallback = current.get_fallback();
        let lang = Localizer::new((*files).clone(), locale.into(), fallback.clone())
            .map_err(unavailable)?;
        let source = DatabaseLoader::new(Db::connection(None)?)
            .use_write_connection()
            .with_fallback(files);
        let resource = |locale| TranslationResource {
            locale,
            group: C::GROUP,
            namespace: None,
        };
        let mut resources = vec![resource(locale)];
        if locale != fallback {
            resources.push(resource(&fallback));
        }
        lang.load_from(&source, &resources)
            .await
            .map_err(unavailable)?;
        Ok(lang)
    }
}

impl<C: EditableMessages> Page for LanguageLines<C> {
    const PATH: &'static str = "language-lines";
    const LABEL: &'static str = "应用译文";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("key", "应用词条")
                .options(C::KEYS)
                .writable("required|string|max:255"),
            Field::new("locale", "编辑语言")
                .options(C::LOCALES)
                .writable("required|string|max:64"),
            Field::new("operation", "操作")
                .options(&[("publish", "发布覆盖"), ("restore", "恢复默认")])
                .writable("required|string|in:publish,restore"),
            Field::new("previous", "当前数据库译文（无覆盖时留空）")
                .writable("nullable|string|max:2000"),
            Field::new("text", "校对后译文（恢复时留空）")
                .kind(FieldType::Textarea)
                .writable("nullable|string|max:2000"),
        ],
        handle: change::<C>,
    });
    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let mut blocks = Vec::new();
            let rows = Db::connection(None)?
                .table("language_lines")
                .use_write_connection()
                .r#where("group", "=", C::GROUP)
                .where_in("key", C::KEYS.iter().map(|v| Column::from(v.0)).collect())
                .limit(C::KEYS.len() as u64 + 1)
                .get_rows()
                .await?;
            let mut lines = std::collections::BTreeMap::new();
            for row in rows {
                let key = row.try_get::<String>("key")?;
                if row.try_get::<String>("group")? != C::GROUP
                    || lines.insert(key, decode(row.try_get("text")?)?).is_some()
                {
                    return Err(openrust::abort(409).into());
                }
            }
            for &(locale, title) in C::LOCALES {
                let lang = Self::load(locale).await?;
                let mut items = Vec::new();
                for &(key, label) in C::KEYS {
                    let full = format!("{}.{key}", C::GROUP);
                    let line = lines.get(key).ok_or_else(|| {
                        openrust::abort_with(409, "请先为每个可编辑词条预置一条语言记录")
                    })?;
                    let status = if line[locale].is_string() {
                        "数据库覆盖"
                    } else if lang
                        .has_for_locale(&full, Some(locale))
                        .map_err(unavailable)?
                    {
                        "文件"
                    } else {
                        "缺失，使用回退"
                    };
                    let text = lang
                        .string(&full, &Default::default(), Some(locale))
                        .map_err(unavailable)?;
                    items.push((format!("{label} · {status}"), text));
                }
                blocks.push(Block::Details {
                    title: title.into(),
                    items,
                });
            }
            Ok(blocks)
        })
    }
}

fn decode(column: Column) -> Result<Value, HttpError> {
    let value = match column {
        Column::Json(value) => value,
        Column::Text(raw) => serde_json::from_str(&raw).map_err(unavailable)?,
        _ => return Err(openrust::abort(409).into()),
    };
    if !value.is_object() {
        return Err(openrust::abort(409).into());
    }
    Ok(value)
}

fn change<C: EditableMessages>(
    _: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let &(key, label) = C::KEYS
            .iter()
            .find(|v| input["key"] == v.0)
            .ok_or_else(|| openrust::abort(422))?;
        let &(locale, _) = C::LOCALES
            .iter()
            .find(|v| input["locale"] == v.0)
            .ok_or_else(|| openrust::abort(422))?;
        let text = match (input["operation"].as_str(), input["text"].as_str()) {
            (Some("publish"), Some(text)) if !text.trim().is_empty() => Some(text),
            (Some("restore"), None | Some("")) => None,
            _ => return Err(openrust::abort(422).into()),
        };
        let mut tx = Db::begin_transaction().await?;
        let rows = tx
            .table("language_lines")
            .r#where("group", "=", C::GROUP)
            .r#where("key", "=", key)
            .lock_for_update()
            .limit(2)
            .get_rows()
            .await?;
        let [row] = rows.as_slice() else {
            return Err(openrust::abort(409).into());
        };
        if row.try_get::<String>("group")? != C::GROUP
            || row.try_get::<String>("key")? != key
            || C::GROUP == "*"
            || canonical_locale(locale).as_deref().ok() != Some(locale)
        {
            return Err(openrust::abort(409).into());
        }
        let mut line = decode(row.try_get("text")?)?;
        if (!line[locale].is_null() && !line[locale].is_string())
            || line[locale].as_str().unwrap_or_default()
                != input["previous"].as_str().unwrap_or_default()
        {
            return Err(openrust::abort_with(409, "当前译文已变化，请刷新后核对").into());
        }
        if let Some(text) = text {
            line[locale] = text.into();
        } else {
            line.as_object_mut()
                .expect("decode 保证为对象")
                .remove(locale);
        }
        let values = Values::new().set("text", Column::Json(line));
        tx.table("language_lines")
            .r#where("id", "=", row.try_get::<i64>("id")?)
            .update(values)
            .await?;
        tx.commit().await?;
        Ok(vec![Block::Text {
            title: format!("{label} · {locale}"),
            body: text.unwrap_or("已恢复默认").into(),
        }])
    })
}
