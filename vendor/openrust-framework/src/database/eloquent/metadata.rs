use super::{SearchColumn, UniqueId};

/// Table, connection, keys, and persistence options declared by a model.
#[derive(Clone, Copy)]
pub struct ModelMetadata {
    pub(super) table: &'static str,
    pub(super) connection: Option<&'static str>,
    pub(super) primary_key: &'static str,
    pub(super) per_page: u64,
    pub(super) incrementing: bool,
    pub(super) unique_id: Option<UniqueId>,
    pub(super) unique_ids: Option<&'static [&'static str]>,
    pub(super) fillable: &'static [&'static str],
    pub(super) guarded: &'static [&'static str],
    pub(super) created_at: Option<&'static str>,
    pub(super) updated_at: Option<&'static str>,
    pub(super) deleted_at: Option<&'static str>,
    pub(super) date_format: &'static str,
    pub(super) hidden: &'static [&'static str],
    pub(super) visible: &'static [&'static str],
    pub(super) refreshes: &'static [&'static str],
    pub(super) appends: &'static [&'static str],
    pub(super) search_columns: &'static [SearchColumn],
    pub(super) filterable: &'static [&'static str],
    pub(super) sortable: &'static [&'static str],
}

impl ModelMetadata {
    pub const fn new(table: &'static str) -> Self {
        Self {
            table,
            connection: None,
            primary_key: "id",
            per_page: crate::pagination::DEFAULT_PER_PAGE,
            incrementing: true,
            unique_id: None,
            unique_ids: None,
            fillable: &[],
            guarded: &["*"],
            created_at: Some("created_at"),
            updated_at: Some("updated_at"),
            deleted_at: None,
            date_format: "%Y-%m-%d %H:%M:%S",
            hidden: &[],
            visible: &[],
            refreshes: &[],
            appends: &[],
            search_columns: &[],
            filterable: &[],
            sortable: &[],
        }
    }

    /// 声明数据库模型搜索的文本匹配列、可筛选列和可排序列。
    pub const fn search_fields(
        mut self,
        columns: &'static [SearchColumn],
        filterable: &'static [&'static str],
        sortable: &'static [&'static str],
    ) -> Self {
        self.search_columns = columns;
        self.filterable = filterable;
        self.sortable = sortable;
        self
    }

    pub const fn connection(mut self, name: &'static str) -> Self {
        self.connection = Some(name);
        self
    }

    pub(crate) const fn primary_key_name(&self) -> &'static str {
        self.primary_key
    }

    pub const fn primary_key(mut self, name: &'static str) -> Self {
        self.primary_key = name;
        self
    }

    /// Sets the default size for pages returned by this model's queries.
    pub const fn per_page(mut self, size: u64) -> Self {
        self.per_page = size;
        self
    }

    pub const fn incrementing(mut self, enabled: bool) -> Self {
        self.incrementing = enabled;
        self
    }

    /// Generates unique identifiers for the primary key unless other columns are declared.
    pub const fn unique_id(mut self, strategy: UniqueId) -> Self {
        self.unique_id = Some(strategy);
        self
    }

    /// Replaces the default primary-key column list for unique identifiers.
    pub const fn unique_ids(mut self, columns: &'static [&'static str]) -> Self {
        self.unique_ids = Some(columns);
        self
    }

    pub const fn fillable(mut self, columns: &'static [&'static str]) -> Self {
        self.fillable = columns;
        self
    }

    pub const fn guarded(mut self, columns: &'static [&'static str]) -> Self {
        self.guarded = columns;
        self
    }

    pub const fn timestamps(
        mut self,
        created_at: Option<&'static str>,
        updated_at: Option<&'static str>,
    ) -> Self {
        self.created_at = created_at;
        self.updated_at = updated_at;
        self
    }

    pub(crate) const fn deleted_at_column(&self) -> Option<&'static str> {
        self.deleted_at
    }

    pub const fn soft_deletes(mut self, deleted_at: &'static str) -> Self {
        self.deleted_at = Some(deleted_at);
        self
    }

    pub const fn date_format(mut self, format: &'static str) -> Self {
        self.date_format = format;
        self
    }

    /// Reloads these database-managed columns after an insert or update.
    pub const fn refreshes(mut self, columns: &'static [&'static str]) -> Self {
        self.refreshes = columns;
        self
    }

    pub const fn hidden(mut self, attributes: &'static [&'static str]) -> Self {
        self.hidden = attributes;
        self
    }

    pub const fn visible(mut self, attributes: &'static [&'static str]) -> Self {
        self.visible = attributes;
        self
    }

    pub const fn appends(mut self, attributes: &'static [&'static str]) -> Self {
        self.appends = attributes;
        self
    }
}
