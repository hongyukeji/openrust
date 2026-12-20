use crate::{admin::Entries, repositories::site};
use openrust::{
    http::{HttpError, Response},
    support::facades::Lang,
};
use openrust_admin::{Block, Change, RelationSelect};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(crate) enum Asset {
    Download,
    Gallery,
}
use Asset::{Download, Gallery};

type Files = BTreeMap<i64, String>;

impl Asset {
    fn field(self) -> &'static str {
        match self {
            Download => "download_ids",
            Gallery => "gallery_ids",
        }
    }

    fn active(self, layout: Option<&str>) -> bool {
        matches!(
            (self, layout),
            (Download, Some("download")) | (Gallery, Some("product"))
        )
    }

    pub(super) async fn snapshot(
        self,
        change: &Change,
        layout: Option<&str>,
        private: &std::collections::BTreeSet<i64>,
    ) -> Result<Files, HttpError> {
        let field = self.field();
        let files = RelationSelect::media_snapshot::<Entries>(change, field).await?;
        if self.active(layout) == files.is_empty() {
            return Err(super::invalid(
                "entries",
                field,
                match self {
                    Download => "downloads",
                    Gallery => "gallery",
                },
            ));
        }
        if files.keys().any(|id| private.contains(id)) {
            return Err(super::invalid("entries", field, "private"));
        }
        Ok(files)
    }

    pub(super) fn files(self, snapshot: &Value) -> Result<Files, HttpError> {
        if !self.active(snapshot["page_layout"].as_str()) {
            return Ok(Files::new());
        }
        let key = match self {
            Download => "downloads",
            Gallery => "gallery",
        };
        let files: Files =
            serde_json::from_value(snapshot[key].clone()).map_err(|_| openrust::abort(409))?;
        if files.is_empty() {
            return Err(openrust::abort(409).into());
        }
        Ok(files)
    }

    pub(super) fn preview(
        self,
        snapshot: &Value,
        mut items: Vec<(String, String)>,
    ) -> Result<Option<Block>, HttpError> {
        let files = self.files(snapshot)?;
        items.extend(files.into_iter().map(|(id, name)| (format!("#{id}"), name)));
        let title = match self {
            Download => "cms::admin.entries.fields.download_ids",
            Gallery => "cms::admin.entries.catalog.product",
        };
        Ok(Some(Block::Details {
            title: Lang::get(title, &Default::default(), None)?,
            items,
        }))
    }

    pub(crate) async fn serve(
        self,
        entry: i64,
        revision: i64,
        file: i64,
    ) -> Result<Response, HttpError> {
        // 先核对当前可见修订和快照，再由媒体库验证原主和线上引用。
        let row = site::article(entry).await?.ok_or(HttpError::NotFound)?;
        if row.try_get::<i64>("revision")? != revision
            || !self
                .files(&super::publication::parse(&row)?)?
                .contains_key(&file)
        {
            return Err(HttpError::NotFound);
        }
        let owner = row.try_get::<i64>("editor_id")?;
        match self {
            Download => {
                RelationSelect::download_published::<Entries>(self.field(), entry, owner, file)
                    .await
            }
            Gallery => {
                RelationSelect::published_image::<Entries>(self.field(), entry, owner, file).await
            }
        }
    }
}

// 换版允许更换内容类型。撤稿和换版必须同时释放不再发布的两类引用。
pub(super) async fn sync(entry: i64, owner: i64, snapshot: &Value) -> Result<(), HttpError> {
    for kind in [Download, Gallery] {
        RelationSelect::sync_publication::<Entries>(
            kind.field(),
            entry,
            owner,
            &kind.files(snapshot)?,
        )
        .await?;
    }
    Ok(())
}
