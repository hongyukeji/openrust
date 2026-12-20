use crate::{admin::Entries, repositories::site};
use openrust::{
    http::{HttpError, Response},
    support::facades::Lang,
};
use openrust_admin::{Block, RelationSelect};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn files(snapshot: &Value) -> Result<BTreeMap<i64, String>, HttpError> {
    if snapshot["page_layout"] != "download" {
        return Ok(BTreeMap::new());
    }
    let files: BTreeMap<i64, String> =
        serde_json::from_value(snapshot["downloads"].clone()).map_err(|_| openrust::abort(409))?;
    if files.is_empty() {
        return Err(openrust::abort(409).into());
    }
    Ok(files)
}

pub(super) fn preview(snapshot: &Value) -> Result<Option<Block>, HttpError> {
    let files = files(snapshot)?;
    if files.is_empty() {
        return Ok(None);
    }
    Ok(Some(Block::Details {
        title: Lang::get(
            "cms::admin.entries.fields.download_ids",
            &Default::default(),
            None,
        )?,
        items: files
            .into_iter()
            .map(|(id, name)| (format!("#{id}"), name))
            .collect(),
    }))
}

pub(super) async fn sync(
    entry: i64,
    owner: i64,
    files: &BTreeMap<i64, String>,
) -> Result<(), HttpError> {
    RelationSelect::sync_publication::<Entries>("download_ids", entry, owner, files).await
}

pub(crate) async fn download(entry: i64, revision: i64, file: i64) -> Result<Response, HttpError> {
    // 必须同时满足当前可见修订、原始快照白名单、文件归属及仍有效的线上引用。
    let row = site::article(entry).await?.ok_or(HttpError::NotFound)?;
    if row.try_get::<i64>("revision")? != revision
        || !files(&super::publication::parse(&row)?)?.contains_key(&file)
    {
        return Err(HttpError::NotFound);
    }
    RelationSelect::download_published::<Entries>(
        "download_ids",
        entry,
        row.try_get::<i64>("editor_id")?,
        file,
    )
    .await
}
