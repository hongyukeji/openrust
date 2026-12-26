# Database Pagination

## Basic Usage

`paginate` counts the matching rows and returns a `Paginator`. `simple_paginate` fetches one extra row to detect a following page and returns a `SimplePaginator`. Query Builder takes a `FromRow` output type. Eloquent infers the model type and defaults to primary-key order. Set an explicit order on Query Builder for stable pages.

Both return a `Paginate<P>` that executes when awaited. Call `page_name` to select a query parameter and `page` to supply an explicit page number. Passing `None` to `page` uses the first matching parameter in the request. An omitted or invalid page starts at 1. A page size of zero is treated as one.

```rust
use openrust::{database::{DatabaseResult, Db}, pagination::Paginator};

async fn subscriber_page(page: Option<u64>) -> DatabaseResult<Paginator<String>> {
    Db::table("subscribers")?
        .select(["email"])
        .order_by_column("id", "asc")
        .paginate::<String>(15)
        .page_name("subscribers")
        .page(page)
        .await
}
```

For a Query Builder page of dynamic `Row` values, use `paginate_rows`, `simple_paginate_rows`, or `cursor_paginate_rows`. These methods run the query's row callbacks and support a builder that borrows a transaction. The typed methods use the native query decoder.

Use `paginate_with` or `simple_paginate_with` with `PageOptions` to change the page name, select columns or supply an explicit page number. HTTP uses the current request’s query string. Outside HTTP, the default page is 1.

When a `before_query` callback groups the query, numbered pagination reports the number of resulting groups as its total.

Eloquent uses the model's primary key as the default order when the query has no ordering after `before_query` callbacks. This applies to numbered, simple, and cursor pagination.

Declare a model’s default page size with `ModelMetadata::per_page(size)`. Eloquent and relationship queries use the selected model’s setting when `per_page` is omitted. An explicit page size takes precedence. Query Builder defaults to 15. For length-aware pagination, set `PageOptions::total` to a precomputed count to skip the count query. A zero total returns an empty page without fetching rows. If the total comes from a cache or another service, resolve it before building the options.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::Model},
    pagination::{Paginator, PageOptions},
};

async fn page_with_cached_total<M: Model>(total: u64) -> DatabaseResult<Paginator<M>> {
    M::query()?.paginate_with(PageOptions {
        total: Some(total),
        ..Default::default()
    }).await
}
```

Length-aware pagination also accepts callbacks in `PageOptions`. Use `total_using` to supply a total or return `Ok(None)` to count rows. An explicit numeric `total` wins. Once the total is known, `per_page_using` receives it and can choose the size or return `Ok(None)` to keep the explicit or model default size. A callback error stops pagination before row retrieval.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::Model},
    pagination::{Paginator, PageOptions},
};

async fn adaptive_page<M: Model>() -> DatabaseResult<Paginator<M>> {
    M::query()?.paginate_with(PageOptions {
        per_page_using: Some(&|total| Ok((total > 100).then_some(50))),
        ..Default::default()
    }).await
}
```

## Cursor Pagination

`cursor_paginate` compares the values of ordered columns and fetches one extra row. Pass the returned `next_cursor` or `prev_cursor` in the request. Use `.cursor_name("after")` to change the query parameter and `.cursor(token)` to supply owned or borrowed cursor text. `None` reads the request. URL-safe Base64 input accepts optional padding. The token must contain every sort key. Malformed text or a missing sort key starts on the first page. Inertia scroll metadata keeps the accepted cursor text for the current page.

The chainable paginator stores the ordering name in the cursor. For example, with `articles as published`, the default Eloquent order uses the `published.id` key. Pass the returned token back to the same query to continue pagination.

The cursor paginator uses the ordering after `before_query` callbacks to calculate the page boundary and read the page.

In Query Builder, order by selected, non-null scalar values with a unique final tie-breaker. A qualified order such as `posts.id` keeps that name in the cursor. If a selected value has an alias, order by the alias. The page compares the underlying column or expression, including bound values in a `select_raw` projection with `AS`. When a join returns same-named columns through wildcards, a qualified order identifies the source column. If you select same-named columns explicitly, give them distinct output names. Grouped cursor queries apply the page boundary in `HAVING` and keep the existing group filters. Use offset pagination for unions, per-group limits and raw order clauses.

Chainable cursor pagination rejects an ordered model field declared as `Option<T>` before running the query. For string column names and expressions, validation uses the returned values, including the lookahead row. For a custom type that converts to a query `Column`, convert it to `Column` before passing it to `order_by`, or provide a conversion directly to `Order`.

The extra row also needs a non-null value for every sort key. PostgreSQL and MySQL cursors retain native calendar and decimal types. PostgreSQL also retains native UUIDs. SQLite cursors use the stored scalar values. The cursor reader accepts a tagged ULID value.

`next_cursor()`, `previous_cursor()`, `next_page_url()`, and `previous_page_url()` return `Option<String>`. Use `next_cursor_value()` or `previous_cursor_value()` when a `CursorOptions` call needs a borrowed `Cursor`. That API matches the exact result column names and supports ungrouped queries. A cursor that exceeds the encoding limit has no text or URL. Serializing that page reports the encoding error.

All three paginator types implement `Clone` when their items do. A clone has its own link options, so it can use a different path or query string.

## Manually Creating a Paginator {#manually-creating-a-paginator}

When the records are already in memory, call `Paginator::new(items, total, per_page, page)` with the current slice and the total before slicing. For `SimplePaginator::new`, include one extra item when another page exists. For `CursorPaginator::new`, also supply a callback that extracts each boundary item's named sort keys. For a previous-page cursor, supply items in reverse fetch order so the paginator can restore display order.

`openrust::pagination::current_page()` reads the first `page` value in the current request. Missing or invalid values resolve to 1, and large values are capped at `u32::MAX`. Use `into_items()` to take ownership of the page records.

If your application previously used `Paginator` for a simple page, import `SimplePaginator`. The previous five-argument `LengthAwarePaginator::new` is now `Paginator::with_options`. For in-place link updates, use `set_path`, `append_query`, `append_request_query`, or `set_on_each_side`.

```rust
use openrust::{
    database::Value,
    pagination::{Cursor, CursorPaginator, PaginationResult, PaginatorOptions},
};

fn manual_cursor_page(
    ordered: Vec<i64>,
    current: Option<&Cursor>,
) -> PaginationResult<CursorPaginator<String>> {
    let page = CursorPaginator::new(
        ordered,
        2,
        current,
        PaginatorOptions {
            cursor_name: Some("position"),
            ..Default::default()
        },
        |id| [("id", Value::Integer(*id))],
    )?;
    let page = page.with_query_string();
    Ok(page.through(|id| id.to_string()))
}
```

## Paginator Instance Methods {#paginator-instance-methods}

Use `count()`, `on_first_page()` and `on_last_page()` for page state. `through` consumes the paginator, transforms the items and preserves the pagination metadata even when the item type changes. The cursor keeps the original sort keys for navigation.

Use `with_path` to change the URL base and `with_query_string` to keep the query captured when the paginator was created. Both return the updated paginator. Use `set_page_name` or `set_cursor_name` to change the position parameter and `fragment` for an anchor. `get_options()` exposes the effective link settings.

When a response has multiple paginators, give each one a distinct query parameter. For example, use `articles` and `comments` in their respective `PageOptions.page_name` fields. When generated links keep the request query, each paginator replaces its own parameter and retains the other page and filters. Use `appends` to add specific filters and `fragment` to link to the corresponding results section.

## Paginating Related Models {#paginating-related-models}

Call `paginate`, `simple_paginate`, or `cursor_paginate` on a `HasMany` or `MorphMany` descriptor with the parent model and page size. The `With` variants accept the same options as Eloquent queries. The related query retains the parent key, the morph type where applicable, configured filters, and model scopes. A parent without a key yields an empty page.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Model, relations::HasMany}},
    pagination::{Paginator, PageOptions},
};

async fn related_comments<P: Model, R: Model>(
    article: &P,
    comments: &HasMany<P, R>,
) -> DatabaseResult<Paginator<R>> {
    comments.paginate_with(article, PageOptions {
        per_page: Some(15),
        page_name: "comments",
        ..Default::default()
    }).await
}
```

The same three methods are available on `HasOne`, `MorphOne`, `BelongsTo` and `MorphTo`. A one-of-many relation keeps its existing selection. These pages contain persisted records. An absent inverse reference produces an empty page with the requested pagination metadata. `MorphTo` uses the registered target selected by the morph type and returns a page of `MorphTarget` values.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Model, relations::{MorphTarget, MorphTo}}},
    pagination::{CursorOptions, CursorPaginator},
};

async fn subject_page<P: Model>(
    child: &P,
    relation: &MorphTo<P>,
) -> DatabaseResult<CursorPaginator<MorphTarget>> {
    relation.cursor_paginate_with(child, CursorOptions {
        per_page: Some(15),
        cursor_name: "subjects",
        ..Default::default()
    }).await
}
```

`HasManyThrough` and `HasOneThrough` also accept these pagination methods. The query applies the intermediate join and excludes soft-deleted intermediate models by default. Call `with_trashed_parents()` to include them. The default projection contains only columns from the related model. Qualify custom sort columns when the joined tables share the same column name.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Model, relations::HasManyThrough}},
    pagination::{CursorOptions, CursorPaginator},
};

async fn through_page<P: Model, I: Model, R: Model>(
    parent: &P,
    relation: &HasManyThrough<P, I, R>,
) -> DatabaseResult<CursorPaginator<R>> {
    relation.cursor_paginate_with(parent, CursorOptions {
        per_page: Some(15),
        cursor_name: "reactions",
        ..Default::default()
    }).await
}
```

`BelongsToMany` and `MorphToMany` support the same paginator methods. Each model on the current page carries its Pivot, including any custom model or accessor. Cursor pagination selects columns used by `order_by_pivot` for cursor generation. Use `with_pivot` to expose additional columns on the Pivot. The ordered columns together must uniquely identify each row.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{Model, relations::BelongsToMany}},
    pagination::CursorPaginator,
};

async fn pivot_page<P: Model, R: Model>(
    parent: &P,
    relation: BelongsToMany<P, R>,
) -> DatabaseResult<CursorPaginator<R>> {
    relation
        .with_pivot(["label"])
        .order_by_pivot("weight", "asc")
        .order_by_pivot("label_id", "asc")
        .cursor_paginate(parent, 15)
        .await
}
```

### Collection Keys on Eloquent Pages {#collection-keys-on-eloquent-pages}

Eloquent calls `Model::new_collection` after hydrating the current page and loading its relations. Numbered and simple pages preserve customized keys in JSON and expose `get_by_key`. Cursor pages reindex to a list. `items()` always supports ordered iteration.

```rust
use openrust::{
    database::eloquent::Model,
    pagination::Paginator,
};

fn find_on_page<'a, M: Model>(
    page: &'a Paginator<M>,
    key: &str,
) -> Option<&'a M> {
    page.get_by_key(key)
}
```

### Loading Polymorphic Relations on the Current Page {#loading-polymorphic-relations-on-the-current-page}

Use `load_morph` or `load_morph_count` on an Eloquent paginator to load a nested relation or its count for one registered morph target. The methods update only the current page and return the same paginator for chaining.

```rust
use openrust::{
    database::{
        DatabaseResult,
        eloquent::{Model, relations::{ExistenceRelation, MorphTo}},
    },
    pagination::Paginator,
};

async fn load_page_subjects<M: Model, T: Model>(
    page: &mut Paginator<M>,
    subject: &MorphTo<M>,
    comments: &impl ExistenceRelation<Parent = T>,
) -> DatabaseResult<()> {
    page.load_morph("subject", subject, "article", "comments", comments)
        .await?
        .load_morph_count("subject", subject, "article", "comments", comments)
        .await?;
    Ok(())
}
```

## Displaying Pagination Results {#displaying-pagination-results}

Use the paginator’s `links()` to create a Blade view. The default Tailwind view shows the result range and numbered links for `paginate`. Both `simple_paginate` and `cursor_paginate` show previous and next links. Navigation is empty when all results fit on one page. `on_each_side` adjusts the numbered window.

```rust
use openrust::{
    contracts::view::View as _,
    pagination::Paginator,
    view::ViewResult,
};

fn pagination_navigation<T>(page: &Paginator<T>) -> ViewResult<String> {
    page.links()?.render()
}
```

Use `links_with("articles.navigation", data)` for a custom view, or override the default at `resources/views/vendor/pagination/tailwind.blade.html` or `simple-tailwind.blade.html` in the same directory. Custom views receive `paginator` metadata and, for length-aware pagination, the numbered `elements`. Add `previous` and `next` to `lang/{locale}/pagination.json` to localize navigation and JSON link labels.

## Customizing the Pagination View {#customizing-the-pagination-view}

Set `Paginator::default_view("articles.navigation")` for numbered pagination and `Paginator::default_simple_view("articles.simple-navigation")` for simple and cursor pagination in your application service provider’s `boot` hook. The view defaults apply to the current application. A named view passed to `links_with` takes precedence.

Use `Paginator::use_bootstrap_five()`, `use_bootstrap_four()` or `use_bootstrap_three()` to select both templates. `use_bootstrap()` selects Bootstrap 4, and `use_tailwind()` restores the Tailwind defaults. Include the corresponding CSS in your application.

```rust
use openrust::{
    foundation::Application,
    http::HttpFuture,
    pagination::Paginator,
    support::{ProviderResult, ServiceProvider},
};

struct AppServiceProvider;

impl ServiceProvider for AppServiceProvider {
    fn boot(&mut self, _: &Application) -> HttpFuture<'_, ProviderResult> {
        Box::pin(async {
            Paginator::use_bootstrap_five()?;
            Ok(())
        })
    }
}
```

Select `pagination::semantic-ui` explicitly for numbered Semantic UI links. All nine built-in templates are published to `resources/views/vendor/pagination`. Edit a published template to override the built-in version. Add `--force` to replace existing files.

```bash
./artisan vendor:publish --tag=pagination-views
```

## Pagination Windows and JSON {#pagination-windows-and-json}

Use `UrlWindow::make(&page)` to get the opening URLs, sliding window, and closing URLs selected by `on_each_side`. Each segment has ordered `(page, url)` pairs. `link_collection()` gives the flattened numbered links, ellipses, and translated previous and next labels.

```rust
use openrust::pagination::{Paginator, UrlWindow, UrlWindowLinks};

fn numbered_links<T>(page: &Paginator<T>) -> UrlWindowLinks {
    UrlWindow::make(page)
}
```

`to_array()` returns the JSON object. `to_json()` and `to_pretty_json()` encode the same metadata and records. `Paginator::new` and `Paginate<P>` treat a page size of zero as one. The options-based query and dynamic row methods require a positive page size.

## JSON and Links

Paginators serialize when their items implement Serde’s `Serialize`. Use `map` to convert rows or Eloquent models into your response items without discarding page metadata. Call `with_query_string` to retain filters or `appends` to add selected parameters. Links use request-relative paths.

When a path includes a URL fragment, pagination parameters go before it. For example, the link for page two of `/articles#results` is `/articles?page=2#results`. An explicit `fragment(Some("..."))` overrides the fragment in the path.

```rust
use openrust::database::{Db, DatabaseResult};

async fn article_ids(table: &str) -> DatabaseResult<impl serde::Serialize> {
    let page = Db::table(table)?
        .order_by_column("id", "asc")
        .paginate_rows(15)
        .await?;
    let page = page.with_query_string();
    Ok(page.map(|row| match row.get("id") {
        Some(openrust::database::Value::Integer(id)) => Some(id.to_string()),
        Some(openrust::database::Value::Unsigned(id)) => Some(id.to_string()),
        _ => None,
    }))
}
```

## Customizing pagination resolvers {#customizing-pagination-resolvers}

Register `Paginator::current_page_resolver`, `current_path_resolver`, and `query_string_resolver` in your provider's `boot` method. `SimplePaginator` shares these settings. Use `CursorPaginator::current_cursor_resolver` for cursor pagination. Each callback receives the configured parameter name where applicable; return `None` from a cursor resolver to start at the first page.

```rust
Paginator::current_page_resolver(|name| if name == "entries" { 2 } else { 1 })?;
Paginator::current_path_resolver(|| "/articles".to_owned())?;
Paginator::query_string_resolver(|| vec![("category".into(), "rust".into())])?;
```

The page and cursor resolvers apply to manual pagination with options and the `*_with` query, model, and relationship methods in the current application. Explicit page, cursor, and path options take precedence. Call `append_request_query()` on a mutable paginator to run the query resolver when updating links. It replaces values with matching keys and excludes the paginator's position parameter. The callback returns string pairs or `None`. `None` and an empty list both suppress request query parameters. `resolve_query_string` distinguishes the two. Encode nested query values in the application.

`resolve_current_page(name, default)`, `resolve_current_path(default)`, `resolve_query_string(default)`, and `CursorPaginator::resolve_current_cursor(name, default)` expose the same resolution. Outside an application request, missing callbacks return the supplied defaults. With the default request source, invalid or missing pages start at one and invalid cursors start at the beginning. The default path remains relative to the request.

`Paginator::view_factory_resolver` accepts a callback returning `ViewResult<Arc<openrust::view::Factory>>`. `Paginator::view_factory`, `SimplePaginator::view_factory`, and `CursorPaginator::view_factory` return the factory used by pagination views. Callbacks must be `Send + Sync + 'static`. Register them in the active application's scope. Registration returns an error when no application container is available.
