use std::{collections::HashSet, mem};

use crate::{
    database::{
        CursorValueKind, DatabaseError, DatabaseResult, FromRow, Row, Value,
        events::with_query_caller,
    },
    pagination::{
        Cursor, CursorOptions, CursorPaginator, Links, OffsetPage, PageOptions, Paginate,
        PaginationError, Paginator, SimplePaginator, lookahead, page_offset, page_size,
    },
};

use super::{
    Builder, Column, ColumnOperation, ComputedColumn, Conditions, Order, OrderClause, SourceKind,
    chunks::{named_projection, projection_matches},
    pluck_alias,
};

pub(in crate::database) struct CursorPage {
    pub rows: Vec<Row>,
    pub size: u64,
    pub cursor: Option<Cursor>,
    pub keys: Vec<CursorKey>,
    pub hidden_order_columns: Vec<String>,
    pub typed: bool,
}

pub(in crate::database) enum CursorSelection {
    Exact(Option<Cursor>),
    Text(Option<String>),
}

struct CursorWindow<'a> {
    query: Builder<'a>,
    cursor: Option<Cursor>,
    keys: Vec<CursorKey>,
    hidden_order_columns: Vec<String>,
    typed: bool,
}

impl<'connection> Builder<'connection> {
    #[track_caller]
    pub fn paginate<T: FromRow + Send + 'static>(&self, per_page: u64) -> Paginate<Paginator<T>> {
        let snapshot = self.scalar_snapshot();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                let mut view;
                let (mut query, transaction) = snapshot?;
                if let Some((tx, name)) = transaction {
                    view = tx;
                    query.executor = super::Executor::Transaction(&mut view, name);
                }
                let (query, total) = query.numbered_page(&page).await?;
                let items = match query {
                    Some(query) => query.into_query().select_as::<T>().await?,
                    None => Vec::new(),
                };
                Ok(Paginator::from_query(
                    items,
                    total,
                    page.number,
                    page.size,
                    links,
                ))
            }))
        })
    }

    /// 执行返回框架 `Row` 的分页，并应用结果回调。
    #[track_caller]
    pub fn paginate_rows(
        self,
        per_page: u64,
    ) -> impl Future<Output = DatabaseResult<Paginator<Row>>> {
        self.paginate_with(PageOptions {
            per_page: Some(per_page),
            ..PageOptions::default()
        })
    }

    pub(in crate::database) async fn numbered_page(
        mut self,
        page: &OffsetPage,
    ) -> DatabaseResult<(Option<Self>, u64)> {
        let total = self.pagination_count(&[Column::from("*")]).await?;
        let query = page
            .offset()
            .filter(|offset| *offset < total)
            .map(|offset| self.offset(offset).limit(page.limit()));
        Ok((query, total))
    }

    #[track_caller]
    pub fn paginate_with(
        self,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<Paginator<Row>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let name = options.page_name;
            let (items, total, page, size) = self.length_aware_page_rows(options, None).await?;
            Ok(Paginator::from_query(
                items,
                total,
                page,
                size,
                Links::current(name),
            ))
        })
    }

    pub(in crate::database) async fn length_aware_page_rows(
        mut self,
        options: PageOptions<'_>,
        model_key: Option<&str>,
    ) -> DatabaseResult<(Vec<Row>, u64, u64, u64)> {
        let page = options.resolve_page();
        let size_and_offset = |size| {
            let size = page_size(size)?;
            Ok::<_, PaginationError>((size, page_offset(page, size)?))
        };
        let fixed = options
            .per_page_using
            .is_none()
            .then(|| size_and_offset(options.per_page))
            .transpose()?;
        self = self.select_page_columns(options.columns);
        let supplied_total = options.resolve_total()?;
        let total = match supplied_total {
            Some(total) => total,
            None => self.pagination_count(&[Column::from("*")]).await?,
        };
        let (size, offset) = match fixed {
            Some(fixed) => fixed,
            None => size_and_offset(options.resolve_per_page(total)?)?,
        };
        let items = if total == 0 {
            Vec::new()
        } else {
            self.limit(size)
                .offset(offset)
                .offset_page_rows(model_key)
                .await?
        };
        Ok((items, total, page, size))
    }

    #[track_caller]
    pub fn simple_paginate<T: FromRow + Send + 'static>(
        &self,
        per_page: u64,
    ) -> Paginate<SimplePaginator<T>> {
        let snapshot = self
            .typed_snapshot()
            .map(|(query, tx)| (query, tx.map(super::Transaction::query_view)));
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                let (query, tx) = snapshot?;
                let items = match query.lookahead_page(&page) {
                    Some(query) => query.into_read_query(tx.as_ref()).select_as::<T>().await?,
                    None => Vec::new(),
                };
                Ok(SimplePaginator::from_query(
                    items,
                    page.number,
                    page.size,
                    links,
                ))
            }))
        })
    }

    pub(in crate::database) fn lookahead_page(self, page: &OffsetPage) -> Option<Self> {
        page.offset()
            .map(|offset| self.offset(offset).limit(lookahead(page.size)))
    }

    /// 执行返回框架 `Row` 的简易分页，并应用结果回调。
    #[track_caller]
    pub fn simple_paginate_rows(
        self,
        per_page: u64,
    ) -> impl Future<Output = DatabaseResult<SimplePaginator<Row>>> {
        self.simple_paginate_with(PageOptions {
            per_page: Some(per_page),
            ..PageOptions::default()
        })
    }

    #[track_caller]
    pub fn simple_paginate_with(
        self,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<SimplePaginator<Row>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let page_name = options.page_name;
            let (items, page, size) = self.simple_page_rows(options, None).await?;
            Ok(SimplePaginator::from_query(
                items,
                page,
                size,
                Links::current(page_name),
            ))
        })
    }

    pub(in crate::database) async fn simple_page_rows(
        self,
        options: PageOptions<'_>,
        model_key: Option<&str>,
    ) -> DatabaseResult<(Vec<Row>, u64, u64)> {
        let page = options.resolve_page();
        let size = page_size(options.per_page)?;
        let offset = page_offset(page, size)?;
        let items = self
            .select_page_columns(options.columns)
            .limit(size + 1)
            .offset(offset)
            .offset_page_rows(model_key)
            .await?;
        Ok((items, page, size))
    }

    pub(in crate::database) async fn offset_page_rows(
        mut self,
        model_key: Option<&str>,
    ) -> DatabaseResult<Vec<Row>> {
        if let Some(key) = model_key {
            self.prepare_execution()?;
            self.add_default_page_order(key);
        }
        self.get_rows().await
    }

    #[track_caller]
    pub fn cursor_paginate<T: FromRow + Send + 'static>(
        &self,
        per_page: u64,
    ) -> Paginate<CursorPaginator<T>> {
        let snapshot = self
            .typed_snapshot()
            .map(|(query, tx)| (query, tx.map(super::Transaction::query_view)));
        let caller = std::panic::Location::caller();
        Paginate::new("cursor", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let size = per_page.max(1);
                let (query, tx) = snapshot?;
                let CursorWindow {
                    query,
                    cursor,
                    mut keys,
                    ..
                } = query.cursor_window(size, &["*"], CursorSelection::Text(requested), None)?;
                query
                    .resolve_cursor_positions(&mut keys, tx.as_ref())
                    .await?;
                let query = query.into_read_query(tx.as_ref());
                let decode = query.row_mapper::<T>();
                let rows = query.select().await?;
                // 预读行也须具有有效排序键，但不解码成应用模型。
                let items = rows
                    .into_iter()
                    .map(|row| {
                        let values = cursor_keys(&row, &keys)?;
                        Ok((row, values))
                    })
                    .collect::<DatabaseResult<Vec<_>>>()?;
                CursorPaginator::from_ordered(items, size, links, cursor, |(_, values), next| {
                    Cursor::from_keys(
                        keys.iter()
                            .zip(values)
                            .map(|(key, (value, kind))| (key.token.as_str(), value, *kind)),
                        next,
                    )
                })?
                .try_map(|(row, _)| decode(&row))
            }))
        })
    }

    /// 执行返回框架 `Row` 的游标分页，并应用结果回调。
    #[track_caller]
    pub fn cursor_paginate_rows(
        self,
        per_page: u64,
    ) -> impl Future<Output = DatabaseResult<CursorPaginator<Row>>> {
        self.cursor_paginate_with(CursorOptions {
            per_page: Some(per_page),
            ..CursorOptions::default()
        })
    }

    #[track_caller]
    pub fn cursor_paginate_with(
        self,
        options: CursorOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<CursorPaginator<Row>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let cursor_name = options.cursor_name;
            let CursorPage {
                rows,
                size,
                cursor,
                keys,
                ..
            } = self.cursor_page_rows(options, None).await?;

            // Validate returned cursor columns even when the page has no next link.
            validate_cursor_keys(rows.iter(), size, &keys, Row::get)?;
            Ok(CursorPaginator::from_ordered(
                rows,
                size,
                Links::current(cursor_name),
                cursor,
                |row, next| make_cursor(|name| row.get(name), |_| None, &keys, next),
            )?)
        })
    }

    pub(in crate::database) async fn cursor_page_rows(
        self,
        options: CursorOptions<'_>,
        model_key: Option<&str>,
    ) -> DatabaseResult<CursorPage> {
        let size = page_size(options.per_page)?;
        let cursor = options
            .cursor
            .cloned()
            .or_else(|| CursorPaginator::resolve_current_cursor(options.cursor_name, None));
        self.cursor_window_rows(
            size,
            options.columns,
            CursorSelection::Exact(cursor),
            model_key,
        )
        .await
    }

    pub(in crate::database) async fn cursor_window_rows(
        self,
        size: u64,
        columns: &[&str],
        selection: CursorSelection,
        model_key: Option<&str>,
    ) -> DatabaseResult<CursorPage> {
        let CursorWindow {
            query,
            cursor,
            keys,
            hidden_order_columns,
            typed,
        } = self.cursor_window(size, columns, selection, model_key)?;
        let rows = query.get_rows().await?;
        if rows.iter().any(|row| {
            let canonical_columns = keys.iter().map(|key| &key.output).filter(|_| typed);
            hidden_order_columns
                .iter()
                .chain(canonical_columns)
                .any(|output| {
                    row.column_names()
                        .into_iter()
                        .filter(|name| name == output)
                        .take(2)
                        .count()
                        > 1
                })
        }) {
            return Err(PaginationError::MissingCursorOrder.into());
        }
        Ok(CursorPage {
            rows,
            size,
            cursor,
            keys,
            hidden_order_columns,
            typed,
        })
    }

    fn cursor_window(
        mut self,
        size: u64,
        columns: &[&str],
        selection: CursorSelection,
        model_key: Option<&str>,
    ) -> DatabaseResult<CursorWindow<'connection>> {
        self.prepare_execution()?;
        let mut canonical = matches!(&selection, CursorSelection::Text(_));
        if !self.unions.is_empty()
            || self.group_limit.is_some()
            || (!canonical && (!self.groups.is_empty() || !self.havings.is_empty()))
        {
            return Err(PaginationError::MissingCursorOrder.into());
        }
        self = self.select_page_columns(columns);
        let hidden_order_columns = if let Some(key) = model_key {
            self.add_default_page_order(key);
            self.project_joined_cursor_orders()
        } else {
            Vec::new()
        };
        let mut order = self.cursor_order(canonical, &hidden_order_columns)?;
        let names: Vec<_> = order.iter().map(|order| order.key.token.as_str()).collect();
        let mysql = self.grammar()?.is_mysql();
        let position = match selection {
            CursorSelection::Exact(Some(cursor)) => {
                let keys = match cursor.keys(&names, mysql) {
                    Ok(keys) => keys,
                    Err(error) => {
                        // 显式游标也可以来自链式分页，其键使用原始排序列名。
                        let canonical_order = self
                            .cursor_order(true, &hidden_order_columns)
                            .map_err(|_| error)?;
                        let canonical_names: Vec<_> = canonical_order
                            .iter()
                            .map(|order| order.key.token.as_str())
                            .collect();
                        let keys = cursor.keys(&canonical_names, mysql)?;
                        order = canonical_order;
                        canonical = true;
                        keys
                    }
                };
                Some((cursor, keys))
            }
            CursorSelection::Exact(None) => None,
            CursorSelection::Text(text) => text
                .and_then(|text| Cursor::from_encoded(&text).ok())
                .and_then(|cursor| {
                    let keys = cursor.keys_for_order(&names, mysql).ok()?;
                    Some((cursor, keys))
                }),
        };
        let backwards = position
            .as_ref()
            .is_some_and(|(cursor, _)| cursor.points_to_previous_items());
        let row_compare = !mysql && !self.grammar()?.is_sql_server();
        let cursor = if let Some((cursor, keys)) = position {
            let conditions = if self.groups.is_empty() {
                &mut self.predicates
            } else {
                &mut self.havings
            };
            *conditions = mem::take(conditions) & seek(&order, &keys, backwards, row_compare)?;
            Some(cursor)
        } else {
            None
        };
        if backwards {
            for order in &mut self.orders {
                if let OrderClause::Column { direction, .. } = order {
                    *direction = if direction.eq_ignore_ascii_case("asc") {
                        "desc"
                    } else {
                        "asc"
                    }
                    .into();
                }
            }
        }
        Ok(CursorWindow {
            query: self.limit(lookahead(size)).offset(0),
            cursor,
            keys: order.into_iter().map(|order| order.key).collect(),
            hidden_order_columns,
            typed: canonical,
        })
    }

    fn project_joined_cursor_orders(&mut self) -> Vec<String> {
        let mut used: HashSet<_> = self
            .columns
            .iter()
            .filter_map(Column::pluck_output)
            .map(str::to_owned)
            .collect();
        let source = self.relation_qualifier();
        let projects_all = self.columns.is_empty() || self.columns.iter().any(|column| {
            matches!(column, Column::Identifier(name) if name == "*" || name.ends_with(".*"))
        });
        let mut projections = Vec::new();
        let mut aliases = Vec::new();
        for order in &self.orders {
            let OrderClause::Column {
                column: Column::Identifier(column),
                ..
            } = order
            else {
                continue;
            };
            let Some((qualifier, _)) = column.rsplit_once('.') else {
                if !projects_all
                    && self.joins.is_empty()
                    && self.groups.is_empty()
                    && used.insert(column.clone())
                {
                    projections.push(Column::Identifier(column.clone()));
                    aliases.push(column.clone());
                }
                continue;
            };
            if self.joins.is_empty() {
                continue;
            }
            let already_aliased = self.columns.iter().any(|selected| {
                matches!(selected, Column::Identifier(name) if name.split_once(" as ").is_some_and(|(name, _)| name == column))
            });
            if qualifier == source || already_aliased {
                continue;
            }
            let alias = (used.len()..)
                .map(|index| format!("orm_cursor_order_{index}"))
                .find(|candidate| used.insert(candidate.clone()))
                .expect("可选择一个未使用的游标投影别名");
            projections.push(Column::Identifier(format!("{column} as {alias}")));
            aliases.push(alias);
        }
        if !projections.is_empty() && self.columns.is_empty() {
            self.columns.push(Column::Identifier("*".into()));
        }
        self.columns.extend(projections);
        aliases
    }

    pub(super) fn add_default_page_order(&mut self, column: &str) {
        if self.orders.is_empty() && self.union_orders.is_empty() {
            let qualified = self.qualify_source_column(column);
            self.active_orders()
                .push(Order::column(qualified.into(), "asc", false).0);
        }
    }

    pub(super) fn qualify_source_column(&self, column: &str) -> String {
        match &self.source {
            SourceKind::Table(table) => {
                let qualifier =
                    pluck_alias(table).unwrap_or_else(|| table.rsplit('.').next().unwrap_or(table));
                format!("{qualifier}.{column}")
            }
            SourceKind::Query(_, alias) => format!("{alias}.{column}"),
            SourceKind::Raw(_) | SourceKind::Failed(_) => column.to_owned(),
        }
    }

    pub(in crate::database) fn select_page_columns(self, columns: &[&str]) -> Self {
        if self.columns.is_empty() && columns != ["*"] && !columns.is_empty() {
            self.select(columns.iter().copied())
        } else {
            self
        }
    }

    /// 获取分页总数，忽略当前页的排序与行数限制。
    #[track_caller]
    pub fn get_count_for_pagination(
        &mut self,
        column: impl Into<Column>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        self.get_count_for_pagination_columns([column.into()])
    }

    /// 以列列表或显式绑定表达式获取分页总数。
    #[track_caller]
    pub fn get_count_for_pagination_columns(
        &mut self,
        columns: impl IntoIterator<Item = impl Into<Column>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        let mut columns: Vec<Column> = columns.into_iter().map(Into::into).collect();
        for column in &mut columns {
            if let Column::Identifier(name) = column
                && let Some(offset) = name.to_ascii_lowercase().find(" as ")
            {
                name.truncate(offset);
            }
        }
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_count(&columns).await
        })
    }

    async fn pagination_count(&mut self, columns: &[Column]) -> DatabaseResult<u64> {
        if columns.is_empty() {
            return Err(DatabaseError::InvalidQuery("分页计数列不能为空"));
        }
        self.executor.bind()?;
        let mut count = self.snapshot();
        count.apply_before_query_callbacks()?;
        let grouped = !count.groups.is_empty() || !count.havings.is_empty();
        let keep_inner_pagination = !count.unions.is_empty() && !grouped;
        if !keep_inner_pagination {
            count.orders.clear();
            count.limit = None;
            count.offset = None;
            count.clear_binding_changes(6);
        }
        count.union_orders.clear();
        count.union_limit = None;
        count.union_offset = None;
        count.clear_binding_changes(8);
        count.lock = None;
        if grouped
            && !count.joins.is_empty()
            && count.columns.is_empty()
            && !matches!(count.source, super::subqueries::SourceKind::Raw(_))
        {
            count.columns = vec![Column::Identifier(format!(
                "{}.*",
                count.relation_qualifier()
            ))];
        }
        let (sql, bindings) = if !grouped && !keep_inner_pagination {
            count.compile(Some(("count", columns)))?
        } else {
            let (inner, inner_bindings) = count.compile_select(None, None)?;
            let mut sql = String::from("select ");
            let mut bindings = Vec::new();
            count.compile_aggregate(
                "count",
                columns,
                if keep_inner_pagination {
                    &count.distinct
                } else {
                    &super::Distinct::None
                },
                &mut sql,
                &mut bindings,
            )?;
            sql.push_str(&format!(" from ({inner}) as aggregate_table"));
            bindings.extend(inner_bindings);
            (count.apply_select_timeout(sql)?, bindings)
        };
        let rows = self
            .execute_select(&sql, &bindings, count.use_write)
            .await?;
        let rows = if grouped {
            rows
        } else {
            count.apply_after_query_callbacks(rows)?
        };
        super::count_value(super::aggregate_value(rows)?.unwrap_or(Value::Null))
            .ok_or(DatabaseError::InvalidQuery("pagination count"))
    }

    fn cursor_order(&self, canonical: bool, hidden: &[String]) -> DatabaseResult<Vec<CursorOrder>> {
        if self.orders.is_empty() || self.orders.len() > 32 {
            return Err(PaginationError::MissingCursorOrder.into());
        }
        let mut outputs = HashSet::new();
        self.orders
            .iter()
            .map(|order| {
                let OrderClause::Column {
                    column: Column::Identifier(name),
                    direction,
                    nullable,
                } = order
                else {
                    return Err(PaginationError::MissingCursorOrder.into());
                };
                if canonical && *nullable {
                    return Err(PaginationError::NullableCursorOrder.into());
                }
                let ascending = if direction.eq_ignore_ascii_case("asc") {
                    true
                } else if direction.eq_ignore_ascii_case("desc") {
                    false
                } else {
                    return Err(PaginationError::MissingCursorOrder.into());
                };
                self.grammar()?.column(name)?;
                let (compared, token, output) = if canonical {
                    let (compared, output) = canonical_cursor_column(&self.columns, name, hidden)?;
                    (compared, name.as_str(), output)
                } else {
                    let (sql_column, output) = selected_cursor_column(&self.columns, name);
                    self.grammar()?.column(sql_column)?;
                    (Column::from(sql_column), output, output)
                };
                if !outputs.insert(output) {
                    return Err(PaginationError::MissingCursorOrder.into());
                }
                Ok(CursorOrder {
                    compared,
                    key: CursorKey {
                        token: token.to_owned(),
                        output: output.to_owned(),
                        position: None,
                    },
                    ascending,
                })
            })
            .collect()
    }

    async fn resolve_cursor_positions(
        &self,
        keys: &mut [CursorKey],
        tx: Option<&super::Transaction>,
    ) -> DatabaseResult<()> {
        if self.joins.is_empty() || !keys.iter().any(|key| key.token.contains('.')) {
            return Ok(());
        }
        let projection = self.page_projection(false, tx).await?;
        for key in keys.iter_mut().filter(|key| key.token.contains('.')) {
            key.position = Some(
                projection
                    .iter()
                    .position(|source| projection_matches(source, &key.token, &key.output))
                    .ok_or(PaginationError::MissingCursorOrder)?,
            );
        }
        Ok(())
    }
}

struct CursorOrder {
    compared: Column,
    key: CursorKey,
    ascending: bool,
}

pub(in crate::database) struct CursorKey {
    token: String,
    pub output: String,
    position: Option<usize>,
}

fn canonical_cursor_column<'a>(
    columns: &'a [Column],
    order: &'a str,
    hidden: &[String],
) -> Result<(Column, &'a str), PaginationError> {
    let Some((_, output)) = order.rsplit_once('.') else {
        let compared = columns
            .iter()
            .find_map(|column| cursor_alias_operand(column, order));
        return Ok((compared.unwrap_or_else(|| Column::from(order)), order));
    };
    for selected in columns {
        if let Column::Identifier(column) = selected
            && let Some(alias) = pluck_alias(column)
            && &column[..column.len() - alias.len() - 4] == order
            && hidden.iter().any(|name| name == alias)
        {
            return Ok((Column::from(order), alias));
        }
    }
    for selected in columns
        .iter()
        .filter(|column| column.pluck_output() == Some(output))
    {
        let (source, _) = named_projection(selected).ok_or(PaginationError::MissingCursorOrder)?;
        if source != output && source != order {
            return Err(PaginationError::MissingCursorOrder);
        }
    }
    Ok((Column::from(order), output))
}

fn cursor_alias_operand(column: &Column, order: &str) -> Option<Column> {
    match column {
        Column::Identifier(name) if pluck_alias(name) == Some(order) => {
            Some(Column::from(&name[..name.len() - order.len() - 4]))
        }
        Column::Computed(ComputedColumn(operation)) => match operation.as_ref() {
            ColumnOperation::Alias { name, operand } if name == order => Some(operand.clone()),
            _ => None,
        },
        Column::Raw(expression) if pluck_alias(&expression.sql) == Some(order) => {
            let mut operand = expression.clone();
            operand.sql.truncate(operand.sql.len() - order.len() - 4);
            Some(Column::grouped(operand))
        }
        _ => None,
    }
}

fn selected_cursor_column<'a>(columns: &'a [Column], order: &'a str) -> (&'a str, &'a str) {
    for column in columns {
        let Column::Identifier(column) = column else {
            continue;
        };
        if let Some((source, alias)) = column.split_once(" as ")
            && (alias == order || source == order)
        {
            return (source, alias);
        }
    }
    (order, order.rsplit('.').next().unwrap_or(order))
}

fn seek(
    order: &[CursorOrder],
    keys: &[Value],
    backwards: bool,
    row_compare: bool,
) -> DatabaseResult<Conditions> {
    let mut after = Conditions::default();
    let mut prefix = order.len();
    // 同向的尾部排序列可共用一次索引范围比较，表达式仍沿用逐列比较。
    if row_compare {
        let suffix = order
            .iter()
            .rev()
            .take_while(|item| {
                item.ascending == order[order.len() - 1].ascending
                    && matches!(item.compared, Column::Identifier(_))
            })
            .count();
        if suffix > 1 {
            prefix -= suffix;
            let columns = order[prefix..]
                .iter()
                .filter_map(|item| match &item.compared {
                    Column::Identifier(name) => Some(name.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let operator = if order[prefix].ascending != backwards {
                ">"
            } else {
                "<"
            };
            after.row_values(false, &columns, operator, keys[prefix..].to_vec())?;
        }
    }
    for (order, key) in order[..prefix].iter().zip(keys).rev() {
        let operator = if order.ascending != backwards {
            ">"
        } else {
            "<"
        };
        let past = Conditions::compare_expression(order.compared.clone(), operator, key.clone());
        after = if after.is_empty() {
            past
        } else {
            let equal = Conditions::compare_expression(order.compared.clone(), "=", key.clone());
            let branch = past | (equal & after);
            if row_compare && matches!(order.compared, Column::Identifier(_)) {
                let bound = if order.ascending != backwards {
                    ">="
                } else {
                    "<="
                };
                Conditions::compare_expression(order.compared.clone(), bound, key.clone()) & branch
            } else {
                branch
            }
        };
    }
    Ok(after)
}

fn valid_key(value: &Value) -> bool {
    match value {
        Value::Bool(_) | Value::Integer(_) | Value::Unsigned(_) | Value::Text(_) => true,
        Value::Real(value) => value.is_finite(),
        _ => false,
    }
}

fn cursor_keys(
    row: &Row,
    keys: &[CursorKey],
) -> DatabaseResult<Vec<(Value, Option<CursorValueKind>)>> {
    keys.iter()
        .map(|key| {
            let (value, kind) = row
                .cursor_value(&key.output, key.position)
                .map_err(|_| PaginationError::InvalidCursor)?;
            if !valid_key(&value) {
                return Err(PaginationError::InvalidCursor.into());
            }
            Ok((value, kind))
        })
        .collect()
}

pub(in crate::database) fn validate_cursor_keys<'a, T: 'a>(
    items: impl Iterator<Item = &'a T>,
    size: u64,
    keys: &[CursorKey],
    get: impl Fn(&'a T, &str) -> Option<&'a Value>,
) -> Result<(), PaginationError> {
    for item in items.take(usize::try_from(size).unwrap_or(usize::MAX)) {
        if keys
            .iter()
            .any(|key| !get(item, &key.output).is_some_and(valid_key))
        {
            return Err(PaginationError::InvalidCursor);
        }
    }
    Ok(())
}

pub(in crate::database) fn make_cursor<'a>(
    get: impl Fn(&str) -> Option<&'a Value>,
    kind: impl Fn(&str) -> Option<CursorValueKind>,
    keys: &[CursorKey],
    next: bool,
) -> Result<Cursor, PaginationError> {
    Cursor::from_keys(
        keys.iter().map(|key| {
            (
                key.token.as_str(),
                get(&key.output).expect("validated cursor column"),
                kind(&key.output),
            )
        }),
        next,
    )
}
