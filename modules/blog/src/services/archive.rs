use super::links::valid_slug;
use crate::{ArticleResource, repositories::archive};
use openrust::{http::HttpError, support::facades::Config};
use openrust_admin::transfer;
use serde_json::{Value, json};

pub(crate) async fn backup(author: i64, article: i64) -> Result<Value, HttpError> {
    let draft = transfer::export_owned::<ArticleResource>(author, article).await?;
    let slug = archive::original(author, article)
        .await?
        .unwrap_or_else(|| format!("article-{article}"));
    Ok(json!({"version":1,"author":author,"slug":slug,"draft":draft}))
}

pub(crate) async fn import(author: i64, source: i64, mut data: Value) -> Result<i64, HttpError> {
    let invalid = || openrust::abort(422);
    if data.as_object().is_none_or(|object| object.len() != 4)
        || data["version"] != 1
        || data["author"].as_i64() != Some(source)
    {
        return Err(invalid().into());
    }
    let draft = data["draft"].take();
    let slug = data["slug"]
        .as_str()
        .filter(|s| valid_slug(s) && !s.bytes().any(|b| b.is_ascii_uppercase()))
        .ok_or_else(invalid)?;
    if Config::get("blog.aliases")?.is_some_and(|v| v.get(slug).is_some()) {
        return Err(openrust::abort(409).into());
    }
    let mut tx = archive::begin().await?;
    // 来源短名的唯一约束与正文、媒体引用、子表和第一版修订共享事务。重复提交整笔回滚。
    let result: Result<i64, HttpError> = tx
        .scope(async |tx| {
            Ok(async {
                let id = transfer::import_owned::<ArticleResource>(tx, author, draft).await?;
                if archive::bind(id, author, slug).await? != 1 {
                    return Err(openrust::abort(409).into());
                }
                Ok(id)
            }
            .await)
        })
        .await?;
    match result {
        Ok(id) => {
            tx.commit().await?;
            Ok(id)
        }
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    }
}
