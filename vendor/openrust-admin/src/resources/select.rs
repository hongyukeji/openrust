//! 选择器只接受注册的关联和整数编号。候选、详情与事务复查复用同一范围。
use super::{
    FieldAccess, Operation, Resource, actor, bad_record, children::error, pagination, scoped,
    translated,
};
use openrust::{
    database::{
        Connection,
        query::{Builder, Values},
    },
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    support::facades::Gate,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// 使用媒体库已验证的类型和私有文件，不接收外部路径或公开 URL。
#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Avatar,
    File,
}

#[derive(Clone, Copy)]
pub enum Link {
    /// 单项用可空编号，多项用无重复的编号数组。引用与媒体库共享删除保护。
    Media { kind: MediaKind, max: usize },
    /// 可空外键，字段名与父表列名相同。
    BelongsTo,
    /// 只保存两个整数键的中间表。
    BelongsToMany {
        table: &'static str,
        parent: &'static str,
        related: &'static str,
        max: usize,
    },
}

pub struct RelationSelect {
    pub name: &'static str,
    pub label: &'static str,
    pub link: Link,
    display: &'static str,
    tree: Option<super::Tree>,
    pub(crate) filterable: bool,
    pub(crate) filter_only: bool,
    pub(crate) thumbnail: bool,
    permission: &'static str,
    scope: fn(&Value) -> Result<Builder<'static>, HttpError>,
    valid: fn(&str) -> bool,
    pub(crate) dependency: Option<(&'static str, &'static str)>,
    valid_key: fn(&str) -> bool,
}

impl RelationSelect {
    pub const fn new<T: Resource>(
        name: &'static str,
        label: &'static str,
        display: &'static str,
        link: Link,
    ) -> Self {
        if let Link::Media { kind, max } = link {
            return Self::media(name, label, kind, max);
        }
        Self {
            name,
            label,
            link,
            display,
            tree: T::TREE,
            filterable: false,
            filter_only: false,
            thumbnail: false,
            permission: T::ABILITY,
            dependency: None,
            valid_key: |key| {
                key != "id"
                    && Some(key) != T::OWNER_COLUMN
                    && Some(key) != T::VERSION_COLUMN
                    && !T::PROTECTED_FIELDS.contains(&key)
                    && T::grid()
                        .iter()
                        .any(|f| f.name == key && f.kind == super::FieldType::Integer)
                    && !T::BELONGS_TO.iter().any(|r| r.field == key)
            },
            scope: |user| scoped::<T>(user, Operation::Index).map(T::selectable),
            valid: |field| {
                T::grid()
                    .iter()
                    .any(|f| f.name == field && f.kind == super::FieldType::Text)
                    && T::TREE
                        .is_none_or(|tree| tree.valid::<T>(&T::grid(), &T::form(), &T::detail()))
                    && !T::PROTECTED_FIELDS.contains(&field)
                    && !T::BELONGS_TO.iter().any(|r| r.field == field)
            },
        }
    }
    /// 从本人媒体库关联图片、头像或文件。最多 100 项，头像只允许单选。
    pub const fn media(
        name: &'static str,
        label: &'static str,
        kind: MediaKind,
        max: usize,
    ) -> Self {
        Self {
            name,
            label,
            link: Link::Media { kind, max },
            display: "name",
            tree: None,
            filterable: false,
            filter_only: false,
            thumbnail: false,
            permission: "admin.media",
            dependency: None,
            valid_key: |_| false,
            scope: match kind {
                MediaKind::File => |actor| crate::media::owned(actor, false),
                MediaKind::Image | MediaKind::Avatar => |actor| crate::media::owned(actor, true),
            },
            valid: |field| field == "name",
        }
    }

    /// 在列表中预览单张图片或头像。读取权限和归属与详情相同。
    pub const fn thumbnail(mut self) -> Self {
        self.thumbnail = true;
        self
    }

    pub(crate) fn ability(&self) -> String {
        if matches!(self.link, Link::Media { .. }) {
            "admin.media.view".into()
        } else {
            format!("{}.view_any", self.permission)
        }
    }

    /// 允许按一个可见目标精确筛选。只读用户也能在授权范围内查询筛选候选。
    pub const fn filterable(mut self) -> Self {
        self.filterable = true;
        self
    }

    /// 只查询多对多关系。关联的增删由所属业务动作负责，普通资源表单无权改动。
    pub const fn filter_only(mut self) -> Self {
        self.filter_only = true;
        self.filterable()
    }

    /// 依据前面已登记的单选关联限制候选。目标列必须是目标列表中公开的整数列。
    pub const fn depends_on(mut self, source: &'static str, key: &'static str) -> Self {
        self.dependency = Some((source, key));
        self
    }

    pub(crate) fn hierarchical(&self) -> bool {
        self.tree.is_some() && self.dependency.is_none()
    }

    pub(crate) fn max(&self) -> usize {
        match self.link {
            Link::BelongsTo => 1,
            Link::Media { max, .. } | Link::BelongsToMany { max, .. } => max,
        }
    }
    pub(crate) fn many(&self) -> bool {
        matches!(
            self.link,
            Link::BelongsToMany { .. } | Link::Media { max: 2.., .. }
        )
    }
    fn parse(&self, input: &Value) -> Result<BTreeSet<i64>, HttpError> {
        let values: &[Value] = match self.many() {
            false if input.is_null() => &[],
            false => std::slice::from_ref(input),
            true => input
                .as_array()
                .filter(|v| v.len() <= self.max())
                .ok_or_else(|| error(self.name))?,
        };
        let mut ids = BTreeSet::new();
        for value in values {
            if !value.as_i64().is_some_and(|id| id > 0 && ids.insert(id)) {
                return Err(error(self.name));
            }
        }
        Ok(ids)
    }

    async fn related(
        &self,
        user: &Value,
        ids: &BTreeSet<i64>,
        lock: Option<&openrust::database::Transaction>,
    ) -> Result<Vec<Value>, HttpError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = (self.scope)(user)?
            .group_predicates()
            .select(["id", self.display])
            .where_in("id", bindings(ids))
            .order_by("id");
        if let Some(tx) = lock {
            if !tx.belongs_to(&query.get_connection()?) {
                return Err(super::invalid("connection"));
            }
            query = query.lock_for_update();
        }
        let mut result = Vec::new();
        for row in query.get_rows().await? {
            result.push(json!({"id":row.try_get::<i64>("id")?,"label":row.try_get::<String>(self.display)?}));
        }
        Ok(result)
    }

    async fn authorize(
        &self,
        tx: &openrust::database::Transaction,
        user: &Value,
        ids: &BTreeSet<i64>,
    ) -> Result<(), HttpError> {
        if self.related(user, ids, Some(tx)).await?.len() != ids.len() {
            return Err(error(self.name));
        }
        Ok(())
    }

    fn file_slot<R: Resource>(&self, id: i64) -> Result<String, HttpError> {
        let key = slot(R::PATH, self.name, id);
        if !matches!(
            self.link,
            Link::Media {
                kind: MediaKind::File,
                max: 1..=100
            }
        ) || id <= 0
            || key.len() > 100
            || self.name.contains(':')
            || R::PATH.contains(':')
        {
            return Err(error(self.name));
        }
        Ok(key)
    }

    /// 在新建业务记录的事务内关联本人的私有文件。调用方先授权业务写入和媒体选择。
    pub async fn attach_files<R: Resource>(
        &self,
        tx: &openrust::database::Transaction,
        record: i64,
        owner: i64,
        input: &Value,
    ) -> Result<(), HttpError> {
        self.file_slot::<R>(record)?;
        let ids = self.parse(input)?;
        self.authorize(tx, &json!(owner), &ids).await?;
        if !self
            .existing::<R>(tx.get_connection(), record)
            .await?
            .is_empty()
        {
            return Err(openrust::abort(409).into());
        }
        save(
            tx.get_connection(),
            record,
            vec![Pivot {
                target: Destination::Media {
                    path: R::PATH,
                    field: self.name,
                },
                add: ids.into_iter().collect(),
                remove: vec![],
            }],
        )
        .await
    }

    /// 调用方传入已授权阅读的记录编号和作者编号。按页取附件名称，不暴露磁盘路径。
    pub async fn linked_files<R: Resource>(
        &self,
        records: &[(i64, i64)],
    ) -> Result<BTreeMap<i64, BTreeMap<i64, String>>, HttpError> {
        let mut result = BTreeMap::<i64, BTreeMap<i64, String>>::new();
        if records.is_empty() {
            return Ok(result);
        }
        if records.len() > 100 {
            return Err(error(self.name));
        }
        let mut slots = BTreeMap::new();
        for &(id, owner) in records {
            slots.insert(self.file_slot::<R>(id)?, (id, owner));
        }
        let rows = openrust::support::facades::Db::table(MEDIA_REFS)?
            .use_write_connection()
            .join_columns(
                "admin_media",
                "admin_media.id",
                "=",
                "admin_media_references.media_id",
            )
            .select([
                "settings_group",
                "media_id",
                "admin_media.user_id",
                "admin_media.name",
            ])
            .where_in(
                "settings_group",
                slots.keys().cloned().map(Into::into).collect(),
            )
            .limit((records.len() * self.max() + 1) as u64)
            .get_rows()
            .await?;
        for row in rows {
            let key = row.try_get::<String>("settings_group")?;
            let &(id, owner) = slots.get(&key).ok_or_else(bad_record)?;
            let files = result.entry(id).or_default();
            if row.try_get::<i64>("user_id")? != owner || files.len() >= self.max() {
                return Err(bad_record());
            }
            files.insert(row.try_get("media_id")?, row.try_get("name")?);
        }
        Ok(result)
    }

    /// 仅供直接以当前记录为发布依据的资源。调用方须先检查记录及其父级的实时阅读权限。
    pub async fn download_linked<R: Resource>(
        &self,
        record: i64,
        owner: i64,
        media: i64,
    ) -> Result<Response, HttpError> {
        let key = self.file_slot::<R>(record)?;
        let row = self.referenced_row(key, owner, media).await?;
        crate::media::attachment(&row).await
    }

    /// 保存回调读取本资源的媒体引用，供修订快照使用。只返回编号，不生成下载地址。
    pub async fn media_ids<R: Resource>(
        change: &super::Change,
        field: &str,
    ) -> Result<BTreeSet<i64>, HttpError> {
        let link = R::SELECTS
            .iter()
            .find(|s| s.name == field && matches!(s.link, Link::Media { .. }))
            .ok_or_else(|| error("media"))?;
        let query = scoped::<R>(&change.actor, change.operation)?.r#where("id", "=", change.id);
        let db = query.get_connection()?;
        if !query.exists().await? {
            return Err(bad_record());
        }
        link.existing::<R>(&db, change.id).await
    }

    /// 在资源写事务内冻结本人的文件编号和原文件名，不产生对外地址。
    pub async fn media_snapshot<R: Resource>(
        change: &super::Change,
        field: &str,
    ) -> Result<BTreeMap<i64, String>, HttpError> {
        let ids = Self::media_ids::<R>(change, field).await?;
        let (link, _) = Self::publication::<R>(field, change.id)?;
        if ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let rows = (link.scope)(&change.actor)?
            .where_in("id", bindings(&ids))
            .order_by("id")
            .select(["id", "name"])
            .lock_for_update()
            .get_rows()
            .await?;
        if rows.len() != ids.len() {
            return Err(error(field));
        }
        rows.into_iter()
            .map(|row| Ok((row.try_get::<i64>("id")?, row.try_get::<String>("name")?)))
            .collect()
    }

    fn publication<R: Resource>(
        field: &str,
        record: i64,
    ) -> Result<(&'static Self, String), HttpError> {
        let link = R::SELECTS
            .iter()
            .find(|s| s.name == field && matches!(s.link, Link::Media { .. }))
            .ok_or_else(|| error("media"))?;
        // 独立于可变草稿和设置图片。@ 前缀不会被品牌图片入口读取。
        let key = format!("@p:{}:{}:{record}", R::PATH, link.name);
        if record <= 0 || key.len() > 100 {
            return Err(error("media"));
        }
        Ok((link, key))
    }

    /// 在持有发布记录锁的事务内替换线上引用。撤稿传空集合，不影响草稿引用。
    pub async fn sync_publication<R: Resource>(
        field: &str,
        record: i64,
        owner: i64,
        files: &BTreeMap<i64, String>,
    ) -> Result<(), HttpError> {
        use openrust::support::facades::Db;
        let (link, key) = Self::publication::<R>(field, record)?;
        if !files.is_empty() {
            let Link::Media { max, .. } = link.link else {
                return Err(error("media"));
            };
            if files.len() > max {
                return Err(error("media"));
            }
            let rows = (link.scope)(&json!(owner))?
                .where_in(
                    "id",
                    files.keys().copied().map(Into::into).collect::<Vec<_>>(),
                )
                .select(["id", "name"])
                .order_by("id")
                .lock_for_update()
                .get_rows()
                .await?;
            if rows.len() != files.len() {
                return Err(bad_record());
            }
            for row in rows {
                if files.get(&row.try_get::<i64>("id")?) != Some(&row.try_get::<String>("name")?) {
                    return Err(bad_record());
                }
            }
        }
        Db::table(MEDIA_REFS)?
            .r#where("settings_group", "=", key.as_str())
            .delete()
            .await?;
        if !files.is_empty() {
            let refs = files
                .keys()
                .map(|id| {
                    Values::new()
                        .set("settings_group", key.as_str())
                        .set("field_name", id.to_string())
                        .set("media_id", *id)
                })
                .collect::<Vec<_>>();
            Db::table(MEDIA_REFS)?.insert_values(&refs).await?;
        }
        Ok(())
    }

    /// 调用方先验证当前发布版本与可见范围。这里只返回属于发布人且仍有线上引用的文件。
    pub async fn download_published<R: Resource>(
        field: &str,
        record: i64,
        owner: i64,
        media: i64,
    ) -> Result<Response, HttpError> {
        let row = Self::published_row::<R>(field, record, owner, media, false).await?;
        crate::media::attachment(&row).await
    }

    /// 只对图像字段生成受限尺寸的 PNG，避免通过图库端点下载原始文件。
    pub async fn published_image<R: Resource>(
        field: &str,
        record: i64,
        owner: i64,
        media: i64,
    ) -> Result<Response, HttpError> {
        let row = Self::published_row::<R>(field, record, owner, media, true).await?;
        crate::media::published_image(&row).await
    }

    async fn published_row<R: Resource>(
        field: &str,
        record: i64,
        owner: i64,
        media: i64,
        image: bool,
    ) -> Result<openrust::database::Row, HttpError> {
        let (link, key) = Self::publication::<R>(field, record)?;
        if image
            != matches!(
                link.link,
                Link::Media {
                    kind: MediaKind::Image | MediaKind::Avatar,
                    ..
                }
            )
        {
            return Err(HttpError::NotFound);
        }
        link.referenced_row(key, owner, media).await
    }

    async fn referenced_row(
        &self,
        key: String,
        owner: i64,
        media: i64,
    ) -> Result<openrust::database::Row, HttpError> {
        let mut refs = openrust::support::facades::Db::table(MEDIA_REFS)?
            .r#where("settings_group", "=", key)
            .select(["media_id"]);
        (self.scope)(&json!(owner))?
            .use_write_pdo()
            .r#where("id", "=", media)
            .where_in_sub("id", &mut refs)?
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)
    }

    async fn existing<R: Resource>(
        &self,
        db: &Connection,
        parent_id: i64,
    ) -> Result<BTreeSet<i64>, HttpError> {
        let (query, related) = match self.link {
            Link::BelongsTo => return Ok(BTreeSet::new()),
            Link::BelongsToMany {
                table,
                parent,
                related,
                ..
            } => (db.table(table).r#where(parent, "=", parent_id), related),
            Link::Media { .. } => (
                db.table(MEDIA_REFS).r#where(
                    "settings_group",
                    "=",
                    slot(R::PATH, self.name, parent_id),
                ),
                "media_id",
            ),
        };
        let rows = query
            .select([related])
            .limit(self.max() as u64 + 1)
            .get_rows()
            .await?;
        if rows.len() > self.max() {
            return Err(openrust::abort_with(409, "关联数量超过编辑上限").into());
        }
        let mut ids = BTreeSet::new();
        for row in rows {
            ids.insert(row.try_get::<i64>(related)?);
        }
        Ok(ids)
    }
}

const MEDIA_REFS: &str = "admin_media_references";

// group 为一个资源、一条记录的一个字段，field_name 为媒体编号。两列沿用现有唯一索引。
fn slot(path: &str, field: &str, id: i64) -> String {
    format!("@r:{path}:{field}:{id}")
}

fn bindings(ids: &BTreeSet<i64>) -> Vec<openrust::database::Value> {
    ids.iter().copied().map(Into::into).collect()
}

pub(super) fn valid<R: Resource>(valid: impl Fn(&str) -> bool) -> bool {
    let mut names = BTreeSet::new();
    R::SELECTS.iter().all(|s| {
        R::VERSION_COLUMN.is_some()
            && s.dependency.is_none_or(|(source, key)| {
                matches!(s.link, Link::BelongsTo)
                    && !s.filterable
                    && valid(key)
                    && (s.valid_key)(key)
                    && names.contains(source)
                    && R::SELECTS.iter().any(|p| {
                        p.name == source
                            && p.dependency.is_none()
                            && matches!(p.link, Link::BelongsTo)
                    })
            })
            && (!s.filter_only || matches!(s.link, Link::BelongsToMany { .. }))
            && (!s.filterable || s.filter_only || R::TREE.is_none())
            && (!s.thumbnail
                || (R::TREE.is_none()
                    && matches!(
                        s.link,
                        Link::Media {
                            kind: MediaKind::Image | MediaKind::Avatar,
                            max: 1
                        }
                    )))
            && valid(s.name)
            && names.insert(s.name)
            && !matches!(
                s.name,
                "id" | "ids" | "versions" | "__proto__" | "constructor" | "prototype"
            )
            && Some(s.name) != R::OWNER_COLUMN
            && Some(s.name) != R::VERSION_COLUMN
            && !R::FIELDS.iter().any(|f| f.name == s.name)
            && !R::HAS_MANY.iter().any(|r| r.name == s.name)
            && (s.valid)(s.display)
            && valid(s.display)
            && (1..=100).contains(&s.max())
            && match s.link {
                Link::Media { kind, max } => {
                    !s.filterable
                        && s.permission == "admin.media"
                        && s.display == "name"
                        && (!matches!(kind, MediaKind::Avatar) || max == 1)
                        && R::PATH.len() + s.name.len() <= 76
                        && !R::PATH
                            .bytes()
                            .chain(s.name.bytes())
                            .any(|b| b.is_ascii_uppercase())
                }
                Link::BelongsTo => true,
                Link::BelongsToMany {
                    table,
                    parent,
                    related,
                    ..
                } => valid(table) && valid(parent) && valid(related) && parent != related,
            }
    })
}

pub(super) async fn restrict<R: Resource>(
    gate: &openrust::auth::access::Gate,
    access: &mut FieldAccess,
) -> Result<(), HttpError> {
    if R::SELECTS
        .iter()
        .any(|s| matches!(s.link, Link::Media { .. }))
    {
        access.media_upload = gate.allows("admin.media.upload", &[]).await?;
    }
    for s in R::SELECTS {
        if s.filter_only {
            access.readonly.insert(s.name);
        }
        if !gate.allows(&s.ability(), &[]).await? {
            access.hidden.insert(s.name);
            access.readonly.insert(s.name);
        }
    }
    // 上级不可读时不暴露下级候选。下级不能修改时也不能通过改动上级让原关联失效。
    for s in R::SELECTS {
        if let Some((source, _)) = s.dependency {
            if access.hidden.contains(source) {
                access.hidden.insert(s.name);
                access.readonly.insert(s.name);
            }
            if access.readonly.contains(s.name) {
                access.readonly.insert(source);
            }
        }
    }
    Ok(())
}

fn target_id(value: &Value) -> Result<i64, HttpError> {
    value
        .as_str()
        .and_then(|raw| {
            raw.parse::<i64>()
                .ok()
                .filter(|n| *n > 0 && n.to_string() == raw)
        })
        .ok_or_else(|| error("related"))
}

/// 保留目标范围为子查询。未授权对象和不存在的编号都返回空集，分页和导出不展开中间表。
pub(super) fn filter<R: Resource>(
    mut query: Builder<'static>,
    input: &Value,
    user: &Value,
    access: &FieldAccess,
) -> Result<Builder<'static>, HttpError> {
    let filters = input
        .as_object()
        .filter(|map| !map.is_empty())
        .ok_or_else(|| error("related"))?;
    let db = query.get_connection()?;
    for (name, value) in filters {
        let select = R::SELECTS
            .iter()
            .find(|s| s.filterable && s.name == name && !access.hidden.contains(s.name))
            .ok_or_else(|| error("related"))?;
        let id = target_id(value)?;
        let mut visible = (select.scope)(user)?
            .group_predicates()
            .select(["id"])
            .r#where("id", "=", id);
        if visible.get_connection()?.name() != db.name() {
            return Err(super::invalid("connection"));
        }
        query = match select.link {
            Link::Media { .. } => return Err(error("related")),
            Link::BelongsTo => query.where_in_sub(select.name, &mut visible)?,
            Link::BelongsToMany {
                table,
                parent,
                related,
                ..
            } => {
                let mut links = db
                    .table(table)
                    .select([parent])
                    .where_in_sub(related, &mut visible)?;
                query.where_in_sub("id", &mut links)?
            }
        };
    }
    Ok(query)
}

pub(super) fn options<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let s = R::SELECTS
            .iter()
            .find(|s| Some(s.name) == request.route("field"))
            .ok_or_else(bad_record)?;
        let params = request.query(None)?.unwrap_or_else(|| json!({}));
        let filter = match params.get("filter") {
            None => false,
            Some(v) if v == "1" && s.filterable => true,
            _ => return Err(error("filter")),
        };
        let access = FieldAccess::for_request::<R>(request, !filter).await?;
        if access.hidden.contains(s.name) {
            return Err(openrust::abort(403).into());
        }
        if !filter {
            let gate = Gate::for_request(request).await?;
            if access.readonly.contains(s.name)
                || (!gate.allows(&format!("{}.create", R::ABILITY), &[]).await?
                    && !gate.allows(&format!("{}.update", R::ABILITY), &[]).await?)
            {
                return Err(openrust::abort(403).into());
            }
        }
        let user = actor(request).await?;
        let (page, per_page, offset) = pagination(&params)?;
        let mut scope = (s.scope)(&user)?.group_predicates();
        if let Some((source, key)) = s.dependency {
            let value = params
                .get("source")
                .and_then(|v| target_id(v).ok())
                .ok_or_else(|| error("source"))?;
            let parent = R::SELECTS
                .iter()
                .find(|p| p.name == source)
                .ok_or_else(bad_record)?;
            if !(parent.scope)(&user)?
                .group_predicates()
                .r#where("id", "=", value)
                .exists()
                .await?
            {
                return Err(bad_record());
            }
            scope = scope.r#where(key, "=", value);
        } else if params.get("source").is_some() {
            return Err(error("source"));
        }
        let branch = if let Some(value) = params.get("parent") {
            if s.dependency.is_some() {
                return Err(error("parent"));
            }
            let tree = s.tree.ok_or_else(|| error("parent"))?;
            let parent = value
                .as_str()
                .and_then(|raw| {
                    raw.parse::<i64>()
                        .ok()
                        .filter(|n| *n >= 0 && n.to_string() == raw)
                })
                .ok_or_else(|| error("parent"))?;
            if parent > 0
                && !scope
                    .clone_query()
                    .r#where("id", "=", parent)
                    .exists()
                    .await?
            {
                return Err(bad_record());
            }
            Some((tree.parent, parent))
        } else {
            None
        };
        let mut q = scope.clone_query();
        if let Some(value) = params.get("id") {
            q = q.r#where("id", "=", target_id(value)?);
        }
        if let Some((key, parent)) = branch {
            q = q.r#where(key, "=", parent);
        }
        if let Some(value) = params.get("search").filter(|v| !v.is_null()) {
            let term = value
                .as_str()
                .filter(|v| v.len() <= 512)
                .ok_or_else(|| error("search"))?;
            q = q.where_like(s.display, &format!("%{term}%"), false);
        }
        let total = q.clone_query().count_column("*").await?;
        let rows = q
            .select(["id", s.display])
            .order_by(s.display)
            .order_by("id")
            .offset(offset)
            .limit(per_page)
            .get_rows()
            .await?;
        let mut choices = Vec::with_capacity(rows.len());
        for row in rows {
            choices.push((row.try_get::<i64>("id")?, row.try_get::<String>(s.display)?));
        }
        // 每页只查一次可见子项。不能用未授权的子项推断分支。
        let mut branches = BTreeSet::new();
        if let Some((key, _)) = branch
            && !choices.is_empty()
        {
            for row in scope
                .reorder()
                .select([key])
                .distinct()
                .where_in(key, choices.iter().map(|(id, _)| (*id).into()).collect())
                .get_rows()
                .await?
            {
                branches.insert(row.try_get::<i64>(key)?);
            }
        }
        let data = choices
            .into_iter()
            .map(|(id, label)| {
                let mut item = json!({"id":id,"label":label});
                if branch.is_some() {
                    item["has_children"] = json!(branches.contains(&id));
                }
                item
            })
            .collect::<Vec<_>>();
        Response::json(
            StatusCode::OK,
            ApiResult::success(data).with_meta(PageMeta {
                page,
                per_page,
                total,
                total_pages: total.div_ceil(per_page),
            }),
        )
        .map(|v| v.with_header("cache-control", "private, no-store"))
    })
}

pub(super) fn extract<R: Resource>(
    data: &mut Value,
    relations: &mut Value,
) -> Result<(), HttpError> {
    for s in R::SELECTS {
        if let Some(value) = data.as_object_mut().and_then(|o| o.remove(s.name)) {
            if s.filter_only {
                return Err(error(s.name));
            }
            s.parse(&value)?;
            relations[s.name] = value;
        }
    }
    Ok(())
}

/// 事务内只读一次已有成员，后续按差集更新，不重建未更改的中间表记录。
enum Destination {
    Table {
        table: &'static str,
        parent: &'static str,
        related: &'static str,
    },
    Media {
        path: &'static str,
        field: &'static str,
    },
}
pub(super) struct Pivot {
    target: Destination,
    add: Vec<i64>,
    remove: Vec<openrust::database::Value>,
}

/// 主记录已持锁。局部更新只补读遗漏的键，既不补写也不相信客户端给出的旧值。
async fn check_dependencies<R: Resource>(
    tx: &openrust::database::Transaction,
    user: &Value,
    id: Option<i64>,
    input: &Value,
) -> Result<(), HttpError> {
    for s in R::SELECTS {
        let Some((source, column)) = s.dependency else {
            continue;
        };
        if input.get(source).is_none() && input.get(s.name).is_none() {
            continue;
        }
        let mut parent = input.get(source).and_then(Value::as_i64);
        let mut child = input.get(s.name).and_then(Value::as_i64);
        if let Some(id) = id
            && (input.get(source).is_none() || input.get(s.name).is_none())
        {
            let old = scoped::<R>(user, Operation::Update)?
                .group_predicates()
                .r#where("id", "=", id)
                .select([source, s.name])
                .lock_for_update()
                .first_row()
                .await?
                .ok_or_else(bad_record)?;
            if input.get(source).is_none() {
                parent = old.try_get(source)?;
            }
            if input.get(s.name).is_none() {
                child = old.try_get(s.name)?;
            }
        }
        let Some(child) = child else { continue };
        let parent = parent.ok_or_else(|| error(s.name))?;
        let key = R::SELECTS
            .iter()
            .find(|p| p.name == source)
            .ok_or_else(bad_record)?;
        key.authorize(tx, user, &BTreeSet::from([parent])).await?;
        let query = (s.scope)(user)?
            .group_predicates()
            .r#where("id", "=", child)
            .r#where(column, "=", parent);
        if !tx.belongs_to(&query.get_connection()?)
            || query
                .select(["id"])
                .lock_for_update()
                .first_row()
                .await?
                .is_none()
        {
            return Err(error(s.name));
        }
    }
    Ok(())
}

pub(super) async fn prepare<R: Resource>(
    tx: &openrust::database::Transaction,
    user: &Value,
    id: Option<i64>,
    input: &Value,
    mut values: Values,
) -> Result<(Values, Vec<Pivot>), HttpError> {
    check_dependencies::<R>(tx, user, id, input).await?;
    let mut changes = Vec::new();
    for s in R::SELECTS {
        let Some(data) = input.get(s.name) else {
            continue;
        };
        if s.filter_only {
            return Err(error(s.name));
        }
        let ids = s.parse(data)?;
        let target = match s.link {
            Link::BelongsTo => {
                let mut required = ids.clone();
                if let Some(id) = id {
                    let old = scoped::<R>(user, Operation::Update)?
                        .r#where("id", "=", id)
                        .select([s.name])
                        .first_row()
                        .await?
                        .ok_or_else(bad_record)?;
                    required.extend(old.try_get::<Option<i64>>(s.name)?);
                }
                s.authorize(tx, user, &required).await?;
                values = values.set(s.name, ids.first().copied());
                continue;
            }
            Link::Media { .. } => Destination::Media {
                path: R::PATH,
                field: s.name,
            },
            Link::BelongsToMany {
                table,
                parent,
                related,
                ..
            } => Destination::Table {
                table,
                parent,
                related,
            },
        };
        let current = match id {
            Some(id) => s.existing::<R>(tx.get_connection(), id).await?,
            None => BTreeSet::new(),
        };
        s.authorize(tx, user, &ids.union(&current).copied().collect())
            .await?;
        changes.push(Pivot {
            target,
            add: ids.difference(&current).copied().collect(),
            remove: current.difference(&ids).copied().map(Into::into).collect(),
        });
    }
    Ok((values, changes))
}

pub(super) async fn save(
    db: &Connection,
    parent_id: i64,
    changes: Vec<Pivot>,
) -> Result<(), HttpError> {
    for change in changes {
        let (table, parent, related, key) = match change.target {
            Destination::Table {
                table,
                parent,
                related,
            } => (
                table,
                parent,
                related,
                openrust::database::Value::from(parent_id),
            ),
            Destination::Media { path, field } => (
                MEDIA_REFS,
                "settings_group",
                "media_id",
                slot(path, field, parent_id).into(),
            ),
        };
        if !change.remove.is_empty() {
            db.table(table)
                .r#where(parent, "=", key.clone())
                .where_in(related, change.remove)
                .delete()
                .await?;
        }
        if !change.add.is_empty() {
            let added = change
                .add
                .into_iter()
                .map(|id| {
                    let values = Values::new().set(parent, key.clone()).set(related, id);
                    if matches!(change.target, Destination::Media { .. }) {
                        values.set("field_name", id.to_string())
                    } else {
                        values
                    }
                })
                .collect::<Vec<_>>();
            db.table(table).insert_values(&added).await?;
        }
    }
    Ok(())
}

pub(super) async fn detach<R: Resource>(db: &Connection, parent_id: i64) -> Result<(), HttpError> {
    for s in R::SELECTS {
        if s.filter_only {
            continue;
        }
        if matches!(s.link, Link::Media { .. }) {
            db.table(MEDIA_REFS)
                .r#where("settings_group", "=", slot(R::PATH, s.name, parent_id))
                .delete()
                .await?;
        } else if let Link::BelongsToMany { table, parent, .. } = s.link {
            db.table(table)
                .r#where(parent, "=", parent_id)
                .delete()
                .await?;
        }
    }
    Ok(())
}

/// 主表分页最多一百行。每个预览列批量读取引用和可见文件，禁止逐行查库。
pub(super) async fn thumbnails<R: Resource>(
    db: &Connection,
    user: &Value,
    access: &FieldAccess,
    records: &mut [Value],
) -> Result<(), HttpError> {
    if records.is_empty() {
        return Ok(());
    }
    for s in R::SELECTS
        .iter()
        .filter(|s| s.thumbnail && !access.hidden.contains(s.name))
    {
        let mut slots = BTreeMap::new();
        for (index, row) in records.iter().enumerate() {
            let id = row["id"].as_i64().ok_or_else(|| super::invalid("id"))?;
            slots.insert(slot(R::PATH, s.name, id), index);
        }
        let links = db
            .table(MEDIA_REFS)
            .select(["settings_group", "media_id"])
            .where_in(
                "settings_group",
                slots.keys().cloned().map(Into::into).collect(),
            )
            .limit(records.len() as u64 + 1)
            .get_rows()
            .await?;
        let mut pending = BTreeMap::new();
        for row in links {
            let name = row.try_get::<String>("settings_group")?;
            let Some(&index) = slots.get(&name) else {
                continue;
            };
            if pending
                .insert(index, row.try_get::<i64>("media_id")?)
                .is_some()
            {
                return Err(openrust::abort_with(409, "单图字段存在多条引用").into());
            }
        }
        let ids = pending.values().copied().collect();
        let allowed = s
            .related(user, &ids, None)
            .await?
            .iter()
            .filter_map(|item| item["id"].as_i64())
            .collect::<BTreeSet<_>>();
        for (index, id) in pending {
            if allowed.contains(&id) {
                records[index][s.name] = json!(id);
            }
        }
    }
    Ok(())
}

pub(super) async fn load<R: Resource>(
    db: &Connection,
    user: &Value,
    access: &FieldAccess,
    row: &openrust::database::Row,
    data: &mut Value,
) -> Result<Value, HttpError> {
    let mut options = json!({});
    for s in R::SELECTS {
        if s.filter_only || access.hidden.contains(s.name) {
            continue;
        }
        if let Some((source, _)) = s.dependency
            && options.get(source).is_none()
        {
            continue;
        }
        let ids = if !matches!(s.link, Link::BelongsTo) {
            s.existing::<R>(db, row.try_get("id")?).await?
        } else {
            row.try_get::<Option<i64>>(s.name)?.into_iter().collect()
        };
        let labels = s.related(user, &ids, None).await?;
        if labels.len() != ids.len() {
            continue;
        }
        data[s.name] = if s.many() {
            json!(ids)
        } else {
            json!(ids.first())
        };
        options[s.name] = json!(labels);
    }
    Ok(options)
}

pub(super) fn metadata<R: Resource>(access: &FieldAccess) -> Result<Vec<Value>, HttpError> {
    let mut fields = Vec::new();
    for s in R::SELECTS {
        if access.hidden.contains(s.name) {
            continue;
        }
        let label = match R::TRANSLATIONS {
            Some(prefix) => translated(&format!("{prefix}.fields.{}", s.name), s.label)?,
            None => s.label.to_owned(),
        };
        let mut field = json!({"name":s.name,"label":label,"many":s.many(),"tree":s.hierarchical(),"filterable":s.filterable,"max":s.max(),"writable":!access.readonly.contains(s.name)});
        if let Link::Media { kind, .. } = s.link {
            field["media"] = json!(kind);
            if s.thumbnail {
                field["thumbnail"] = json!(true);
            }
            field["upload"] = json!(access.media_upload && !access.readonly.contains(s.name));
        }
        if let Some((source, _)) = s.dependency {
            field["depends_on"] = json!(source);
        }
        fields.push(field);
    }
    Ok(fields)
}
