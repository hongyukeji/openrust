# Eloquent Serialization

## Serializing Models and Collections

Use `to_array()` for a JSON-compatible map and `to_json()` for a JSON string. Both include loaded relationships. Relationship names use snake case in the result. Unloaded relationships stay out of the result. Use `attributes_to_array()` to include only attributes. A collection produces an array of its serialized models.

## Hiding Attributes From JSON

Declare `hidden` or `visible` in `ModelMetadata`. A nonempty `visible` list limits the output to the listed names. Hidden names are excluded. Use `make_visible`, `make_hidden`, `set_visible` or `set_hidden` to change one model. For a relationship, use its original name in these lists.

In a declarative model, `#[serde(skip)]` hides a Rust field. Use `#[model(hidden = ["two_factor_secret", "two_factor_recovery_codes"])]` to hide database attributes that extensions load into the model without declaring Rust fields for them. Use physical column names in the `hidden` list. `fortify:install` adds its two-factor columns to this list and preserves existing entries.

## Appending Values to JSON

Declare accessor names in `ModelMetadata::appends` or call `append` on a model. Appended names follow the same visibility rules. This example assumes the model defines a `summary` accessor.

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub fn public_json(record: &mut impl Model) -> DatabaseResult<String> {
    record.make_hidden(&["label"]).append(&["summary"]);
    record.to_json()
}
```

## Date Serialization

Date casts serialize to UTC RFC 3339 strings with microseconds by default. Override `serialize_date` to change model output. `ModelMetadata::date_format` controls database storage. A custom cast can implement `serialize` to project its converted value.

Use `AttributeCast::DateWithFormat("%Y/%m/%d")` or `DateTimeWithFormat("%H:%M %:z")` for an individual attribute. These formats use Chrono syntax and the model connection's application time zone. The format applies to serialized output and leaves attribute reads and database storage formats independent.

## Returning Models from Routes

A route can return a model, collection, or database result directly. The router uses the model's serialization rules. A newly created model returns 201. An existing model or a collection returns 200, and `find_or_fail` maps a missing model to 404.

```rust
use openrust::{database::eloquent::Model, routing::RoutingError, support::facades::Route};

pub fn register_model_routes<M: Model<Key = i64>>() -> Result<(), RoutingError> {
    Route::get("/records", M::all)?;
    Route::get("/records/1", || M::find_or_fail(1_i64))?;
    Ok(())
}
```

## Conditional Visibility

Use `make_visible_if` and `make_hidden_if` with a boolean or a predicate that receives the current model. A false condition leaves visibility as it was.

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub fn conditional_json(record: &mut impl Model, may_read: bool) -> DatabaseResult<String> {
    record.make_visible_if(may_read, &["label"]);
    record.make_hidden_if(!may_read, &["label"]);
    record.to_json()
}
```

## Collection Visibility and Appends

On an Eloquent collection, visibility and append methods apply to each model. `merge_hidden` and `merge_visible` extend the corresponding lists. `set_appends` replaces the append list, and `without_appends` clears it, including model defaults. Appended fields still follow each model’s visibility rules.

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model},
};

pub fn public_json<M: Model>(records: &mut Collection<M>) -> DatabaseResult<String> {
    records.merge_hidden(&["internal_note"]).without_appends().to_json()
}
```
