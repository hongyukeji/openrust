# Validation

Nested maps accept UUID, ULID, IP address, character and boolean keys. After decoding, rules look up entries by canonical key while error paths retain the submitted spelling. Validation reports a collision when different keys decode to the same value. Lists and maps also accept nonzero integer values such as `NonZeroU32`.

Integer map keys use canonical decimal notation: `0`, `1` and signed `-1` are valid, but `01`, `+1` and `-0` are not. Use string keys to preserve leading zeros. In a form, `on` and `true` collide as boolean keys. Nested maps also support `jiff::Timestamp`, civil dates, times, date-times and `jiff::SignedDuration` as keys.

When `counts` has integer keys, the invalid key in `counts[01]` produces an error at `counts.01`. The error path preserves the submitted spelling. Multiple invalid keys can be reported together within the validation error budget.

For example, with `type Counts = BTreeMap<u32, u8>`, submitting `counts[01]=2&counts[3]=300` can report both `counts.01` (invalid key) and `counts.3` (value out of range).

When a form list contains a set, validation errors retain the submitted indices. For example, `groups[9][contacts][5][name]` maps to `groups.9.contacts.5.name` even if the list contains only one group.

A list inside a set also keeps its submitted indices. For a set of lists, an invalid value at `groups[7][3]` is reported as `groups.7.3`, even if deduplication merges that list with another entry.

When a set field uses `#[transform(uppercase)]` or `#[transform(lowercase)]`, validation applies the transformation to nested text values before looking up the retained set member. Map keys keep their original case. For example, `{"regionCode":"eu"}` becomes `{"regionCode":"EU"}` with uppercase conversion.

## Validating a constructed value {#validating-a-constructed-value}

Derive `Validate` to validate an already constructed record in a command, an import job, or a service.

```rust
use openrust::validation::{Validate, ValidationResult};

#[derive(Validate)]
struct ImportedPost {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required)]
    body: String,
}

async fn check(post: &ImportedPost) -> ValidationResult<()> {
    post.validate().await
}
```

Rules run in declaration order. `min_length` and `max_length` count Unicode characters in text. An `Option::None` field is absent, so `required` rejects it. In an application, validation uses the registered validator and its rules, including extensions supplied with `#[validate(rule(expression))]`. Standalone calls use the built-in validator. `#[validate(form = "post")]` names the error bag.

The derive uses Rust field names by default. Serde input renaming also applies to the projected values. Ordinary fields implement `Serialize`. Nested input types use their own struct projection. The record itself needs only `Validate` for this example.

## Manually Creating Validators

Create a validator with `Validator::make` and call `validate().await`. The returned input contains the validated fields. Use dot paths and `*` to select nested elements. Use `nullable` to allow an explicit null and `sometimes` to apply rules only when a key is present.

```rust
use openrust::{
    contracts::validation::Validator as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, RuleSet},
};

fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Data::new(request.input(None).await?.unwrap_or_default())?;
        let rules = RuleSet::parse([
            ("name", "required|string|min:2"),
            ("users.*.email", "required|string"),
        ])?;
        let input = Validator::make(data, rules)?.validate().await?;
        Response::json(StatusCode::OK, input.into_value())
    })
}
```

`email` and `email:rfc` accept warning-only RFC addresses. `strict` rejects RFC parser warnings; `filter` and `filter_unicode` use native-style filtering, with the latter allowing letters and numbers from Unicode in the local part. `spoof` checks the highly restrictive Unicode script profile. `dns` checks mail-domain DNS, including MX rejection records and address-record fallback; it does not verify mailbox existence. Combine modes with commas to require all of them. DNS or spoof alone does not add RFC syntax validation. Unrecognized mode strings fall back to RFC validation.

## Validating typed requests {#validating-typed-requests}

Place `Valid<T>` last in a route handler. The framework authorizes the submission, decodes the input, then runs the rules before calling the handler.

```rust
use openrust::prelude::*;
use serde::Serialize;

#[openrust::input]
#[derive(Serialize)]
#[validate(anyone)]
struct StorePost {
    #[validate(required, max_length(255))]
    title: String,
}

async fn store(Valid(post): Valid<StorePost>) -> Json<StorePost> {
    Json(post)
}
```

The `#[openrust::input]` attribute derives `Deserialize` and `Validate`. You can also derive them explicitly. Validation and error paths use the incoming field names from `#[serde(rename = "...")]` and `#[serde(rename_all = "camelCase")]`. Use `request.parse::<T>().await?` to decode the non-file input without running authorization or declared rules. The Request facade also provides `Request::parse::<T>()`. Use `Valid<T>` when submission requires authorization and rule checks.

In typed requests and queries, a name accepted by `#[serde(alias = "...")]` uses the declared field's rules. Rule references use the declared input name. Errors use the name the client submitted, or the declared input name when the field was omitted.

Use `#[validate(anyone)]` to allow public submissions, or `#[validate(authenticated)]` to require a signed-in user. Implement `ValidatesRequest` yourself for application-specific checks. Its `rules` hook receives the original rules and can add request-dependent constraints with `RuleSet::append_field`. In a handler with a request instance, call `request.validate_input::<T>().await?`.

JSON input uses Serde's types. For URL-encoded forms, a field such as `count=2` can decode into an integer and `published=on` into `true`. A string field still receives text. Unsuccessful validation uses the application's JSON errors or Web redirect.

### Different input and output names {#serde-input-output-names}

Validation uses the deserialization names when Serde declares separate directions. This input accepts `displayName` and the literal key `group.code`. Returning the value as JSON serializes them as `display-name` and `group-code`. The declarations can be on separate attributes.

```rust
#[openrust::input]
#[derive(serde::Serialize)]
#[serde(rename_all(serialize = "kebab-case"))]
#[serde(rename_all(deserialize = "camelCase"))]
#[validate(anyone)]
struct Contact {
    #[validate(required, min_length(3))]
    display_name: String,

    #[serde(rename(serialize = "group-code"))]
    #[serde(rename(deserialize = "group.code"))]
    #[validate(required, min_length(2))]
    group_code: String,
}
```

### Authorizing with a policy {#authorizing-with-a-policy}

Use a policy method to authorize the form before validating input. On a route such as `PUT /posts/{post}`, `route("post")` resolves the model type declared by the policy parameter when it implements `RouteModel`. If the route already uses `.model::<Post>("post")`, the policy uses that binding. The policy and handler share the resolved model, and a missing record returns 404. Policy methods can be synchronous or asynchronous and accept `&User` for signed-in users or `Option<&User>` to decide for guests. Return a boolean, an `Access` decision, or either inside a `Result`. A policy with no route arguments can use `authorize(PostPolicy::create)`.

```rust
use crate::policies::PostPolicy;

#[openrust::input]
#[validate(authorize(PostPolicy::update, route("post")))]
struct UpdatePost {
    #[validate(required, max_length(255))]
    title: String,
}
```

### Custom field decoders {#custom-field-decoders}

Use `#[serde(deserialize_with = "...")]` or `#[serde(with = "...")]` on fields with their own input format. `Valid<T>` uses the same decoder for its JSON and form input. When several fields fail to decode, the response can report each submitted field name. Set `#[validate(invalid = "...")]` to provide its message.

Decoding errors and declared rule failures on other fields can appear in the same response. A field that fails decoding can still report a declared type or format error, or a presence error when its value is missing or null. Custom business rules on a field with the wrong type wait until it decodes.

When one field fails to decode, declared rules can still read successfully decoded fields, including their text transformations. In this example, submitting a malformed device ID with mode `live` returns errors for both the device ID and the missing signature.

Rules on a `Vec` decoded by Serde's default sequence decoder can use successfully decoded fields at their submitted indexes even when another element fails. Collections with a custom decoder or with deduplication keep their raw values for this error handling.

Conditions that compare decoded values can use Serde defaults from fields that decoded successfully. In a request body, `required_if` still requires the referenced field to be present in the submitted input.

```rust
use serde::{Deserialize, Deserializer};

fn decode_hex<'de, D: Deserializer<'de>>(source: D) -> Result<u32, D::Error> {
    let input = String::deserialize(source)?;
    u32::from_str_radix(&input, 16).map_err(serde::de::Error::custom)
}

#[openrust::input]
#[validate(anyone)]
struct UpdateDevice {
    #[validate(min_value(1))]
    count: u32,
    #[serde(alias = "legacyId", deserialize_with = "decode_hex")]
    #[validate(invalid = "Enter a hexadecimal device ID.")]
    device_id: u32,
    #[transform(uppercase)]
    mode: Option<String>,
    #[validate(required_if(mode, "LIVE"))]
    signature: Option<String>,
}
```

Use Serde’s `default` when a field with a custom decoder may be omitted.

For a field typed as `InputNumber`, a custom decoder can call `InputNumber::deserialize(source)` to read the original JSON number. Precognition and field decoding after a sibling error use the same number spelling.

### Adding rules from the request {#adding-rules-from-the-request}

In `ValidatesRequest::rules`, use the decoded form and the current request to append rules. The order form below reads a product implementing `RouteModel` and limits the quantity to the available stock. A later `request.model("product").await?` in the handler uses the same lookup. If authorization fails, this rules hook never runs.

```rust
use openrust::prelude::*;
use openrust::validation::{Rule, RuleSet};

use crate::catalog::Product;

#[openrust::input]
struct StoreOrder {
    #[validate(required, min_value(1))]
    quantity: u32,
}

impl ValidatesRequest for StoreOrder {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        Ok(request.user(None).await?.is_some())
    }

    async fn rules(&self, request: &mut Request, rules: RuleSet) -> Result<RuleSet, HttpError> {
        let product: Product = request.model("product").await?;
        Ok(rules.append_field("quantity", [Rule::max_value(product.stock)])?)
    }
}
```

### Fluent rules {#fluent-input-rules}

Use `Rules` to assemble rules in declaration order. Calling `field` again adds rules after those already declared for that field. Pass an array or iterator of rules, or a tuple to mix rules with builders. `label` sets the field's display name. Use `nullable` to skip ordinary rules for a null value, or `sometimes` to skip all rules when the key is missing.

```rust
use openrust::validation::{Rule, Rules};

let rules = Rules::new()
    .field("name", [Rule::required().message("Enter :attribute.")])
    .field("name", [Rule::max_length(20)])
    .label("name", "project name")
    .field("format", (Rule::required(), Rule::regex(r"/\A[a-z]+\z/")))
    .nullable("description");
let input = serde_json::from_value(serde_json::json!({
    "name": "Example",
    "format": "text",
    "description": null
}))?;
rules.validate(&input).await?;
```

For request-dependent rules, implement `ValidatesRequest::fluent_rules(&self, request: &mut Request, rules: Rules)` and return the extended `Rules`. The current request remains available to look up route parameters and models. The existing `ValidatesRequest::rules` hook continues to accept `RuleSet`.

### Aliases in fluent rules {#fluent-rule-aliases}

Use `alias` when a field validated by `Rules` accepts another input name. When several names are submitted, the primary name takes precedence, followed by aliases in declaration order. Errors use the submitted name. Use Serde aliases for fields that must decode into a typed input before the request’s fluent rules run.

```rust
use openrust::validation::{Rule, Rules};

let rules = Rules::new()
    .field("contact.email", [Rule::required(), Rule::email()])
    .alias("contact.email", "address");
let input = serde_json::from_value(serde_json::json!({
    "contact": {"address": "reader@example.org"}
}))?;
rules.validate(&input).await?;
```

### Nested objects and collections with Rules {#fluent-collection-rules}

Use `nested::<T>` for an object, `each::<T>` for objects in a list, and `each_value` for rules on each entry. The typed item rules and `each_value` run together. Use `keyed` to validate the entries of a map, `nullable_items` to allow null entries, and `item_label` to name an entry in error messages. Errors retain the submitted list index or map key.

```rust
use openrust::validation::{Rule, Rules};

#[openrust::input]
struct LineItem {
    #[validate(required, max_length(12))]
    sku: String,
}

let rules = Rules::new()
    .nested::<LineItem>("primary")
    .each::<LineItem>("items")
    .each_value("tags", [Rule::string(), Rule::max_length(20)])
    .item_label("tags", "tag")
    .each_value("notes", [Rule::string()])
    .keyed("notes")
    .nullable_items("notes");
let input = serde_json::from_value(serde_json::json!({
    "primary": {"sku": "A12"},
    "items": [{"sku": "B17"}],
    "tags": ["new"],
    "notes": {"public": null}
}))?;
rules.validate(&input).await?;
```

### Messages for an invalid object or collection {#fluent-invalid-messages}

Use `invalid` to replace the message for an invalid object or collection shape. Use `item_invalid` when a collection entry must be an object. A label is available through `:attribute`. Rules that explicitly reject a value keep their own messages. To customize a Serde decoding error on a typed input field, declare `#[validate(invalid = "...")]` on that field.

```rust
use openrust::validation::Rules;

#[openrust::input]
struct ShipmentLine {
    #[validate(required)]
    sku: String,
}

let rules = Rules::new()
    .each::<ShipmentLine>("items")
    .label("items", "shipment items")
    .invalid("items", "Send :attribute as a list.")
    .item_label("items", "shipment item")
    .item_invalid("items", "Send each :attribute as an object.");
let input = serde_json::from_value(serde_json::json!({
    "items": [{"sku": "A12"}]
}))?;
rules.validate(&input).await?;
```

### Fields a request may leave out {#fields-a-request-may-leave-out}

Use `Sometimes<T>` for partial updates. If a field is left out, it is `Sometimes::Missing` and its rules are skipped, including `required`. A submitted field is `Sometimes::Present(value)`; its rules run normally.

```rust
use openrust::prelude::*;

#[openrust::input]
#[validate(anyone)]
struct EditProfile {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,

    #[validate(max_length(1000))]
    bio: Sometimes<Option<String>>,
}
```

A submitted null in `Sometimes<Option<T>>` is `Present(None)`. Use `is_missing()` to keep a previous value, `is_null()` to clear a nullable field, and `present()` to read the submitted value. The input and query macros supply the missing-field default. When deriving Serde deserialization yourself, add `#[serde(default)]` to a `Sometimes` field.

### Transforming input fields {#transforming-input-fields}

On a field of an `#[openrust::input]` or `#[openrust::query]` struct, declare `#[transform(lowercase)]` or `#[transform(uppercase)]`. Casing follows Unicode. The transformation applies to strings, including strings in optional values, lists, sets and map values. Map keys retain their original values. Generic fields use the same attribute when the field type supports `TransformText`.

```rust
#[openrust::input]
#[validate(anyone)]
struct RegisterUser {
    #[transform(lowercase)]
    #[validate(required, email, confirmed)]
    email: String,

    #[transform(uppercase)]
    #[validate(required, min_length(2), max_length(2))]
    country: String,
}
```

Typed request decoding applies the transformation before validation, request rules and the handler read the value. It also applies when decoding defaults, using `Request::parse` or reading a `Json<T>` body. A failed Web submission still flashes the original input.

For `confirmed`, submit the companion field under the declared input name followed by `_confirmation`, even when you use an alias for the main field. The validator decodes it as the field's type and applies the same transformation before comparing the values. This also applies to `Rule::confirmed()` added by a typed request's `fluent_rules` hook.

A typed numeric field compares numbers after decoding. A form can confirm a field set to `42` with `042`. In JSON, both values must use a number when the field expects an integer.

### Saving input to a model {#saving-the-input-to-a-model}

Use `#[openrust::input(fills = Post)]` to bind validated fields to a model. Define typed `Column<Post, T>` constants on the model, such as `Post::HEADLINE` and `Post::SUMMARY`. Use `#[fill(column = "headline")]` when the destination name differs from the input field. Use `#[fill(skip)]` for fields used only by validation.

```rust
use openrust::{
    http::{HttpError, Json},
    model::create,
    validation::{Sometimes, Valid},
};
use serde_json::{Value, json};

use crate::models::Post;

#[openrust::input(fills = Post)]
#[validate(anyone)]
struct StorePost {
    #[fill(column = "headline")]
    #[validate(required, max_length(60))]
    title: String,
    summary: Sometimes<Option<String>>,
}

async fn store(Valid(form): Valid<StorePost>) -> Result<Json<Value>, HttpError> {
    create!(Post { ..&form }).await?;
    Ok(Json(json!({ "title": form.title })))
}
```

A fill accepts only the fields declared in the input type. The model still applies its fillable fields, casts and persistence events. Explicit fields in `create!` override the fill. Pass `..&form` to keep using a form whose filled fields implement `Clone`. Use `update_filled(&mut post, form).await?` for an existing record. `Sometimes::Missing` leaves the column out, while `Sometimes::Present(None)` writes NULL to an optional column.

### Keeping the request with validated input {#retaining-the-validated-request}

Use `ValidRequest<T>` as the last argument of an async handler. `into_parts()` returns `(T, Request)` by value. To modify the original request seen by middleware, migrate the former lifetime-based parameter to `BorrowedValidRequest` as shown below.

```rust
async fn store_owned(input: ValidRequest<StorePost>) -> Json<StorePost> {
    let (post, request) = input.into_parts();
    let _client_ip = request.ip();
    Json(post)
}
```

```rust
fn store(
    input: BorrowedValidRequest<'_, StorePost>,
) -> HttpFuture<'_, Result<Json<StorePost>, HttpError>> {
    Box::pin(async move {
        let (post, request) = input.into_parts();
        let _client_ip = request.ip();
        Ok(Json(post))
    })
}
```

Read the input through the wrapper, inspect the request with `request()`, or modify it with `request_mut()`. `into_parts()` returns the typed input and the borrowed request. Use `HttpFuture` to tie the handler's future to that borrow. In a handler using the Request facade, `Request::validate_input::<T>().await?` and `Request::json_as::<T>().await?` delegate to the current request.

### Returning business validation errors {#adding-errors-after-validation}

Use `invalid!` to return field errors after the input has passed validation. It accepts identifiers, quoted paths such as `"items.0.code"`, or string expressions. Pass a list for several messages on one field.

```rust
use openrust::prelude::*;

#[openrust::input]
#[validate(anyone, form = "booking")]
struct Booking {
    #[validate(required)]
    starts_on: String,
}

async fn book(Valid(input): Valid<Booking>) -> Result<&'static str, HttpError> {
    if input.starts_on == "taken" {
        invalid!(starts_on => ["The room is unavailable.", "Choose another day."]);
    }
    Ok("Booked")
}
```

An API client receives 422 and field errors. A browser with a session returns to the form and sees those errors and the old input. Use `#[validate(form = "booking")]` to name the error bag. A nonempty submitted `_form` value selects a specific form instance and applies to declared rules and later business errors. For explicit error placement, set `ValidationException::for_form`.

To collect errors before returning, create an `InvalidInput` from `openrust::validation`, call `add(field, message)` for each problem, then return `Err(errors.into())` when it contains messages. For a specific destination, return `Redirect::to("/cart").with_errors(errors)`. Use `errors.for_form("booking")` to choose an explicit bag for either path.

Automatic HTML redirects for `Valid<T>` failures and `InvalidInput` also flash only the current form's errors.

Chain `with_errors` on the same redirect to keep errors for several forms. A later call for the same form replaces its messages. Errors from a previous request are not flashed again.

When a redirect needs `_form`, it reads the input before flashing any values. A timeout (408) or oversized body (413) stops the redirect without flashing partial data. If every error bag uses `for_form`, the redirect skips this read. Different bags coexist; the last set of messages for the same bag wins.

Use `view("booking.form", ()).with_errors(&errors)` to render messages immediately, without flashing them to the session. Both `View` and `Redirect` accept owned or borrowed errors. An explicit `for_form` takes precedence over `_form`, then the validated form name, then `default`. In MiniJinja, read a named error with `error("email", form="booking")`.

### Enum and ID fields {#enum-and-id-fields}

Derive `Enum` for a fieldless enum and declare its input names with Serde. Rules such as `one_of` compare the decoded variant by its serialized name. Derive `Newtype` for a single-field struct to validate the wrapped value while keeping the distinct Rust type in the handler.

```rust
use openrust::prelude::{Enum, Newtype};

#[derive(serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum Visibility {
    Draft,
    Published,
    TeamOnly,
}

#[derive(serde::Deserialize, Newtype)]
struct CategoryId(i64);

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[validate(one_of("published", "team_only"))]
    visibility: Visibility,
    #[validate(min_value(1))]
    category_id: CategoryId,
}
```

`min_value` and `max_value` compare numeric values. A tuple newtype such as `CategoryId` can be read through `Params<CategoryId>` and passed to the route URL helper. On a newtype over a string, `#[transform(uppercase)]` or `#[transform(lowercase)]` changes the wrapped text.

An unrecognized Serde variant name produces the standard enum validation message for the submitted field. A missing required field uses the required message. The response reports the field and omits the rejected value and Serde’s list of variants. Use `#[validate(invalid = "Choose a visibility.")]` to customize the message for a field that cannot be decoded.

### Nested input objects {#nested-objects}

Nested fields can hold raw JSON as `serde_json::Value` or `serde_json::Map<String, Value>`. When comparing two raw JSON fields, `same` and `different` ignore object key order but preserve array order. For an object, `contains(1)` looks for the number `1` among its values, not the string `"1"` or a key named `"1"`.

List and map values can use `jiff::civil::DateTime`, `jiff::civil::Time`, `jiff::Zoned`, `jiff::SignedDuration`, and `ExactDuration`. Conditional rules compare the first four types, UUIDs, ULIDs, and IP addresses by parsed value. For example, the IPv6 addresses `::1` and `0:0:0:0:0:0:0:1` compare equal. An `ExactDuration` does not match a text condition.

Give each nested object its own `#[openrust::input]` type. The containing input also uses the rules on a nested object, including objects inside lists and maps. Only the outer request type declares submission authorization.

```rust
#[openrust::input]
#[validate(anyone)]
struct StoreOrder {
    shipping: Address,
    billing: Option<Address>,
}

#[openrust::input]
struct Address {
    #[validate(required, max_length(255))]
    city: String,
}
```

Clients can submit JSON objects or use bracketed form names such as `shipping[city]`. Validation errors include their location, for example `shipping.city`, `items.1.label`, or `titles.fr.label`. An omitted optional object does not run its child rules.

Use `Rule::allowed_keys(["en", "fr"])` and `Rule::required_keys(["en"])` for the same checks in a rule builder. They compare submitted keys literally, before key conversion. Array positions are strings such as `"0"` and `"1"`.

### Collection rules {#collection-rules}

Declare `min_items`, `max_items`, and `list` on the collection. Put element rules inside `each(...)`. With `bail`, a failed collection rule also stops validation of its descendants. This lets a size limit prevent per-item database lookups.

```rust
use std::collections::BTreeMap;

use openrust::validation::Rule;

#[openrust::input]
#[validate(anyone)]
struct Assignment {
    #[validate(bail, min_items(1), max_items(20), list, each(rule(Rule::exists_named("tags", Some("id")))))]
    tags: Vec<u64>,
    #[validate(allowed_keys("en", "fr"), required_keys("en"), each(nullable, max_length(120)))]
    titles: BTreeMap<String, Option<String>>,
}
```

`required_keys` checks that a key exists, including when its value is null. Invalid elements are reported at their own paths, such as `tags.2` or `titles.fr`.

For lists and maps, `contains(...)` requires all listed values, `doesnt_contain(...)` rejects any listed value, and `distinct` checks for duplicate elements or map values.

```rust
#[openrust::input]
struct UpdateRoles {
    #[validate(required, contains("member"), doesnt_contain("owner"), distinct)]
    roles: Vec<String>,
}
```

Text comparison is case-sensitive. Comparison arguments use the declared member type, so `contains("1")` matches a decoded integer in a `Vec<u64>`. For raw JSON members, the text `"1"` and the number `1` are distinct.

In a `Vec<String>`, `contains(1)` does not match `"1"`. In a `Vec<Decimal>`, `contains("1.00")` matches `1.0`. The same comparisons apply to `doesnt_contain` and to map values, not map keys.

For typed decimals, `confirmed` treats `1.0` and `1.00` as equal, and `distinct` rejects a list containing both. This comparison does not change the decimal places in the decoded input. Within nested objects, set order does not matter, but list order does.

For a set such as `BTreeSet`, `max_items` counts the submitted items, and `min_items` counts the decoded members. `distinct` rejects repetitions that collapse during decoding or a field transform.

### Custom messages and labels {#custom-messages-and-labels}

Use `label = "..."` for the field name shown in messages, or `.label(...)` on `each(...)` to label each element. Chain `.message(...)` onto an individual rule to override its message. Error keys still use the submitted field path.

```rust
#[openrust::input]
struct UpdateRoles {
    #[validate(
        max_items(10).message("Choose at most :max :attribute."),
        label = "account roles",
        each(max_length(50).message(":Attribute #:position must be at most :max characters."))
            .label("role"),
    )]
    roles: Vec<String>,
}
```

Messages can use the field label with `:attribute`, `:Attribute` or `:ATTRIBUTE`, the rule's parameters such as `:max`, and list positions with `:index` or `:position`. The first element has index 0 and position 1.

Set `invalid = "..."` on a field or `.invalid(...)` on `each(...)` to provide a message when the submitted value cannot be decoded as the declared type.

```rust
#[openrust::input]
#[validate(anyone)]
struct ReserveTickets {
    #[validate(required, label = "ticket quantity", invalid = "Enter a whole :attribute.")]
    quantity: u32,
    #[validate(each(nullable).label("seat").invalid("Seat #:position must be a whole number."))]
    seats: Vec<Option<u32>>,
}
```

The same type-error message is available through `Request::parse` and typed query inputs. A missing required field or a value that fails an ordinary rule still uses that rule's message.

A typed request, explicit parse, or typed query can report multiple type errors in the same input. Paths include list positions, map keys, nested field names and accepted Serde aliases.

When validation recovers a partially decoded map, it uses the decoded key to match each recovered entry. Error paths keep the submitted spelling, including expanded IPv6 addresses. Equivalent keys submitted together still produce a collision error.

For a declared list, the first decoding failure identifies which elements have already been read successfully. Further diagnostics resume at that position and use the original submitted indices.

JSON decoding can also skip an already-read prefix during diagnostic retries. New errors and recovered values are checked against the complete sequence. If a custom Serde visitor rejects the shortened sequence, subsequent reads use the complete sequence.

When a text placeholder lets diagnostics continue past a list field, later occurrences of the same field can try that text first. This gives the decoder more of its retry budget to report errors at the original list positions.

`Request::parse` checks declared fields first and ends diagnostic reads once the error report is full. When validation needs values from successfully decoded sibling fields, it can recover those values for rule evaluation. The request handler receives a value only when the original input decodes successfully.

### Text, choices, and digit counts {#typed-text-rules}

Use the text rules directly on a typed input. The digit rules count ASCII digits. Keep a code as `String` when leading zeros matter. `same` and `different` compare decoded values with the referenced field in the same object. In input declarations, `one_of` and `not_one_of` interpret text choices using the field type. For example, `"02"` matches integer `2` and `"on"` matches `true`. String fields compare exact text, preserving leading zeros and letter case. Programmatic `Rule::one_of` and `Rule::not_one_of` compare the supplied JSON values by type and value.

For a `Decimal` field, `one_of("1.00")` accepts `1.0` and `not_one_of("1.00")` rejects it. Conditional rules such as `required_if` use the same decimal comparison.

For a `jiff::Zoned` field, `one_of` and `not_one_of` compare instants, so different time zones can match. Floating-point choices must be finite at the field’s precision. Wrapping a JSON value in `Option`, `Sometimes`, or `Box` preserves scalar matching: `one_of("1")` accepts JSON `true`.

When comparing typed fields with `same` or `different`, a `Decimal` value of `1.00` equals the integer `1`, but not the string `"1.00"`. Two sets can match even when their members arrive in different orders.

```rust
#[openrust::input]
#[validate(anyone)]
struct UserProfile {
    #[validate(required, alpha_dash, ascii, lowercase, not_one_of("root", "admin"))]
    username: String,
    #[validate(starts_with("+1", "+44"))]
    phone: String,
    #[validate(required, digits(4))]
    pin: String,
    #[validate(same(pin))]
    repeat: String,
}
```

```rust
#[openrust::input]
#[validate(anyone)]
struct JobOptions {
    #[validate(one_of("02", "04"))]
    attempts: u32,
    #[validate(not_one_of("off"))]
    enabled: bool,
}
```

### Numeric limits and decimal places {#typed-numeric-rules}

Numeric rules use decimal comparisons. `gt`, `gte`, `lt` and `lte` name another field in the same object. `decimal(2)` requires two decimal places and `decimal(2, 4)` accepts a range. Send a decimal as text and receive it as a `String` to retain the submitted trailing zeros. `multiple_of` compares exact decimal values. JSON numbers read into `f64` are rounded to a representable value. An integer field retains its integer precision.

```rust
#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: String,
    #[validate(between(0.0, 5.0))]
    minimum_rating: f64,
    #[validate(between(0.0, 5.0), gte(minimum_rating))]
    maximum_rating: f64,
}
```

#### Exact decimal values {#exact-decimal-values}

Use `numeric::Decimal` for exact base-10 arithmetic. `Valid<T>` and `Request::parse` retain the submitted digits and trailing zeros from form text, JSON strings, and JSON number tokens for fields declared as `Decimal`, including values such as `1e400`. `Json<T>` and `Request::json_as` also preserve JSON number lexemes for `Decimal` fields. Decimal values serialize as strings. Use `round(digits)` for half-even rounding.

For a declared Decimal beyond the finite float range, the parsed input view exposes the original number text as a string. The original JSON bytes remain available. When an object key occurs more than once, typed decoding checks the value from the last occurrence.

Use `openrust::validation::InputNumber` with `Json<T>`, `Request::json_as`, or buffered `Request::json` to read a JSON number as submitted. `as_str()` preserves the exact spelling. `as_i64()` and `as_u64()` require integer text in range, and `as_f64()` returns `None` on overflow. Serde JSON writes the original number token.

An `#[openrust::input]` DTO can declare an `InputNumber` field for `Request::parse` or `Valid<T>`. JSON numbers retain their spelling in nested fields and under Serde aliases. A quoted number is a string and fails decoding for an `InputNumber` field.

Parse a string for exact decimal input. Integer conversions use `From`, while `TryFrom<f32>` and `TryFrom<f64>` convert finite binary floating-point values and reject non-finite ones. Use `with_scale` to adjust the scale and `normalized` to remove trailing zeros.

```rust
use openrust::numeric::Decimal;

#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: Decimal,
}
```

Validation rules still apply after decoding. This input accepts nonnegative amounts without requiring two fractional digits.

```rust
#[openrust::input]
#[validate(anyone)]
struct ScientificAmount {
    #[validate(required, min_value(0))]
    amount: Decimal,
}
```

### Dates and timestamps {#typed-temporal-rules}

`%f` and `%.f` accept up to nine fractional-second digits, including trailing zeros. Use `%.3f` to require exactly three digits after the decimal point.

Use `date` for a calendar date in `YYYY-MM-DD` and `datetime` for an RFC 3339 timestamp with seconds and an explicit offset. Rules such as `after` compare timestamps by instant and calendar dates by day. They reference a field in the same object. The today rules use the application clock in UTC. Use `date_format` with strftime patterns for dates and local times supplied in a different format. A `time::civil::Date` or `time::Timestamp` field applies the corresponding format check automatically. The timestamp check uses the submitted text, preserving errors such as leap seconds.

```rust
use openrust::time::{Timestamp, civil::Date};

#[openrust::input]
#[validate(anyone)]
struct Appointment {
    starts_on: Date,
    #[validate(required)]
    starts_at: Timestamp,
    #[validate(required, after(starts_at))]
    ends_at: Timestamp,
    #[validate(date_format("%d/%m/%Y"))]
    booked_on: String,
    #[validate(timezone)]
    timezone: String,
}
```

### URLs, identifiers, and regular expressions {#typed-format-rules}

The `url` rule accepts absolute HTTP and HTTPS URLs. Supply a scheme list to restrict it, such as `url("https")`. Use `uuid` for a hyphenated UUID or `uuid(7)` to require version 7. Regular expressions on input fields use Rust syntax without delimiters. An invalid pattern in a field declaration is a compile error. To add the same rules in code, use `Rule::url_schemes`, `Rule::uuid_version`, `Rule::rust_regex` and `Rule::rust_not_regex`.

The query string accepts raw square brackets, as in `?filter[status]=active&sort[]=name`. Write brackets in a path or fragment as `%5B` and `%5D`. Validation preserves the submitted string.

Typed lists in query strings and forms accept sparse numeric keys. For example, `items[10]=pen&items[2]=paper` decodes as `["paper", "pen"]`. Use canonical nonnegative integer keys such as `0` and `2`. If the value under `10` fails validation, the error uses the submitted path `items.10`. Map fields retain their keys.

When decoding a sparse list fails, additional diagnostics start at the failing item in numeric key order. Earlier successfully decoded items do not consume the remaining diagnostic budget.

Typed JSON lists also accept objects with these keys. For example, `{"items":{"10":"pen","2":"paper"}}` decodes the list in the same order as the form. A typed map still receives the keys `"10"` and `"2"`.

A domain may end with one DNS root dot, as in `https://example.test./`. Leading dots and consecutive dots create empty domain labels and fail validation.

Use `str::Uuid`, `str::Ulid` or a standard library IP address type to receive parsed values and apply the corresponding format rule automatically.

ULID validation checks the submitted text before normalization. The first character must be a digit from `0` to `7`, including for fields typed as `str::Ulid`.

```rust
use std::net::Ipv6Addr;

use openrust::str::{Ulid, Uuid};

#[openrust::input]
#[validate(anyone)]
struct RegisterDevice {
    #[validate(required, uuid(7))]
    device_id: Uuid,
    key: Ulid,
    address: Ipv6Addr,
    #[validate(url("https"))]
    callback: String,
    #[validate(regex(r"\A[A-Z]{3}-[0-9]{4}\z"))]
    code: String,
}
```

### Email addresses in typed inputs {#typed-email-addresses}

Use `#[validate(email)]` to check email syntax in a typed input. It supports internationalized domain names and local parts, rejects comments in an unquoted local part, and checks the UTF-8 local-part and total address length. Use `Rule::email_address()` for the same check in a rule set or `validation::valid_email` to check a string directly. For RFC warning handling or DNS and spoofing options, use the configurable email rules.

```rust
#[openrust::input]
#[validate(anyone)]
struct Subscribe {
    #[validate(required, email)]
    email: String,
}
```

### Database rules in typed inputs {#typed-database-rules}

Use `exists` and `unique` to check a submitted value against a table on the default database connection. If you omit the column, the rule uses the Rust field name, even when clients submit a Serde name or alias. Use `filter` to restrict the rows with query builder conditions. Put a rule in `each(...)` to check every list entry; add `bail` and a size limit for unbounded input.

```rust
use openrust::database::query::Conditions;

fn active() -> Conditions {
    Conditions::default().r#where("active", "=", 1)
}

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[serde(rename = "categoryId", alias = "category")]
    #[validate(required, exists("validation_categories", filter = active()))]
    category_id: u32,
    #[validate(required, unique("validation_posts", "headline", filter = active()))]
    title: String,
    #[validate(bail, max_items(20), each(exists("validation_categories", "category_id")))]
    tags: Vec<u32>,
}
```

#### Query a column declared on a model {#typed-model-columns}

Declare a `Column<Model, ValueType>` on an Eloquent model to use it in `exists` or `unique`. The rule uses the model’s table and connection. The compiler checks the Rust field type, including collection elements and compatible numeric types. This example assumes `Category` already implements `Model`.

```rust
use openrust::database::{eloquent::Column, query::Conditions};

impl Category {
    const ID: Column<Self, i64> = Column::new("id");
    const LABEL: Column<Self, String> = Column::new("label");
}

#[openrust::input]
#[validate(anyone)]
struct ModelLookup {
    #[serde(alias = "selected")]
    #[validate(exists(Category::ID, filter = Conditions::default().r#where("active", "=", 1)))]
    category_id: Option<u32>,
    #[validate(required, unique(Category::LABEL).message("Choose another :attribute."))]
    label: String,
    #[validate(bail, max_items(4), each(exists(Category::ID)))]
    tags: Vec<i32>,
}
```

Use `Rule::exists` and `Rule::unique` with a model column. Use `Rule::exists_in::<T>` and `Rule::unique_in::<T>` for a typed scalar on a named table on the default connection. The existing two-argument `Rule::unique_named(table, column)` and `Rule::exists_named(table, column)` remain available for dynamic rules.

```rust
use openrust::validation::{DatabaseRules, Rule, Rules};

fn category_rules() -> Rules {
    Rules::new()
        .field("model", [Rule::exists(Category::ID).message("No model matches :attribute.")])
        .field("unique", [Rule::unique(Category::LABEL).message(":Attribute is already used here.")])
        .field("default", [Rule::exists_in::<u32>("typed_default_categories", "id")])
}
```

Use `.message(...)` on either builder to override the lookup failure. Input type errors keep their own messages.

Use `.filter(col("active").eq(1))` to restrict the lookup to rows matching a query condition. Multiple filters must all match. An optional condition can be omitted with `None::<Conditions>`.

#### Ignore the row being updated {#unique-ignore-row}

Use `ignore = user` to let a signed-in user keep their current email address. The validator reads the current authentication guard. For a guest it checks all rows. Use `user("external_key")` to compare the same authenticated identifier against another column. The write action still needs its own authorization.

```rust
#[openrust::input]
#[validate(anyone)]
struct UserEmail {
    #[validate(required, unique("validation_exclusion_users", "email", ignore = user))]
    email: String,
}
```

Use `ignore = route("team")` with a typed model column. The validator shares the route model lookup with `Bound<Team>`, including slug bindings, and compares the model’s primary key. A missing model returns the route’s 404. For a named table, state the model as `route::<Team>("team")`.

```rust
#[openrust::input]
#[validate(anyone)]
struct TeamEdit {
    #[validate(required, unique(Team::LABEL, ignore = route("team")))]
    label: String,
}
```

Programmatic rules offer `ignore_user()`, `ignore_route::<Team>("team")` and `ignore_column("external_key")`. Use `ignore(id)` for an explicit identifier. The default column is `id`. Call `ignore_column` to select another column, and pass `None::<i64>` to skip excluding a row.

`ignore_user()` prefers the request guard over the session. Its ID must serialize as a string or number. If the request user has the same model type as the configured session user, the rule uses that model’s identifier column. Otherwise it uses `id`. An explicit `ignore_column()` takes precedence.

#### Filter by a bound route model {#database-route-filters}

A database rule can use the primary key of the model bound to the current route. In `filter`, write `route::<Team>("team")` with the model type and parameter name. Model columns build conditions with `eq` and, for optional columns, `is_null`. Combine conditions with `&`, `|` and `!`. On a named table you can build the same conditions with `database::query::col`.

```rust
#[openrust::input]
#[validate(anyone)]
struct AssignLabels {
    #[validate(
        bail,
        max_items(4),
        each(exists(
            Label::ID,
            filter = Label::TEAM_ID.eq(route::<Team>("team"))
                & Label::ARCHIVED_AT.is_null()
                & (Label::ACTIVE.eq(true) | !Label::HIDDEN.eq(true))
        ))
    )]
    labels: Vec<i64>,
}
```

A missing team returns HTTP 404. The validation rule and handler share the same route binding. For a programmatic rule, use `filter_with_request` to obtain the lookup future from the request and move it into the filter’s future.

```rust
use openrust::{
    database::query::col,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{DatabaseRules, Rule, RuleSet, Rules},
};

fn unique_label_name(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new().field(
            "name",
            [
                Rule::unique(Label::NAME).filter_with_request(|request| {
                    let team = request.model::<Team>("team");
                    Box::pin(async move {
                        let team = team.await?;
                        let id = team.get_key().cloned().ok_or(HttpError::NotFound)?;
                        Ok(col("team_id").eq(id))
                    })
                }),
            ],
        );
        request.validate(RuleSet::try_from(rules)?).await?;
        Response::json(StatusCode::OK, json!({"verified":true}))
    })
}
```

### Presence and acceptance {#typed-presence-rules}

Use `required` for a submitted value that cannot be empty. A required integer can be zero and a required boolean can be false. Use `present` when a client must include the key, `missing` when it must omit the key, and `filled` when an optional key must have a value if supplied. Use `prohibited` to accept only an empty or omitted value. `accepted` and `declined` check checkbox values. An unchecked HTML checkbox is omitted, so give optional boolean fields a Serde default.

```rust
#[openrust::input]
#[validate(anyone)]
struct RegisterTerms {
    #[serde(default)]
    #[validate(accepted)]
    terms: bool,
    #[serde(default)]
    newsletter: bool,
    #[validate(present)]
    memo: Option<String>,
    #[validate(filled)]
    nickname: Option<String>,
}
```

### Referencing another field {#typed-rule-field-references}

Write a Rust field name or a dotted Rust field path in a comparison rule. The input macro checks the Rust name, including any leading underscores, and resolves its Serde name. A quoted string names the serialized path directly. Each object in a list resolves its own references.

```rust
#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct QuantityRange {
    #[serde(rename = "minUnits")]
    _min_units: u64,
    #[validate(gte(_min_units))]
    max_units: u64,
}
```

### Declared conditional rules {#declared-conditional-rules}

Use `Option<T>` for fields that may be absent when the condition does not apply. References use Rust field names, including nested fields and Serde renames. Each object in a list checks its own sibling fields.

```rust
#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct StoreShipment {
    delivery_mode: String,
    #[validate(required_if(delivery_mode, "ship"))]
    address: Option<String>,
    #[validate(prohibited_if(delivery_mode, "ship"))]
    pickup_notes: Option<String>,
}
```

`required_with` and `required_with_all` check whether any or all referenced fields are filled. `required_without` and `required_without_all` check for empty fields. The `present_*` and `missing_*` rules check whether a key was submitted, even when its value is null. `prohibits` requires the referenced fields to be empty when this field is filled.

Text comparisons are case-sensitive. Boolean and numeric comparison values also accept the matching submitted text, such as `"on"` for `true` and `"2"` for `2`. Use `required_if_accepted`, `required_if_declined`, `prohibited_if_accepted`, or `prohibited_if_declined` for a checkbox dependency. `accepted_if` and `declined_if` apply the checkbox rule to the annotated field.

### Conditions on decoded fields {#decoded-conditional-rules}

Refer to the Rust field by name to compare floating-point and date or time fields after decoding. A reading that rounds to `0.3` as `f32` requires `reading_note`. A timestamp of `2025-01-01T12:00:00Z` names the same instant as the offset in this rule and requires `time_note`.

```rust
use openrust::time::Timestamp;

#[openrust::input]
#[validate(anyone)]
struct SensorReading {
    reading: f32,
    observed: Timestamp,
    #[validate(required_if(reading, 0.3))]
    reading_note: Option<String>,
    #[validate(required_if(observed, "2025-01-01T07:00:00-05:00"))]
    time_note: Option<String>,
}
```

A quoted field path uses the serialized field name and raw comparison rules.

### Conditions on typed collections {#aggregate-conditional-rules}

An ordered list compares items in order. A set compares its members regardless of order or repeated values. A map compares its keys and each decoded value. In this example, both `[2, 3]` and `[3, 2, 3]` require `reason`.

```rust
use std::collections::BTreeSet;

#[openrust::input]
#[validate(anyone)]
struct ShipmentGroups {
    groups: BTreeSet<u32>,
    #[validate(required_if(groups, [3, 2]))]
    reason: Option<String>,
}
```

### Conditions on typed structures {#struct-conditional-rules}

A typed structure compares its declared fields by their serialized names and decoded types. Keys in the comparison object that the structure does not declare are ignored. An omitted comparison key represents null. In this example a submitted reading of `0.3000000005` with no offset requires `notes`. A quoted field path still compares the complete object.

A Serde default participates in the typed comparison even when the value was omitted. Here an omitted `revision` decodes as `1`. The request body still treats an omitted field as absent for presence checks.

```rust
use serde_json::json;

#[openrust::input]
struct Reading {
    #[serde(alias = "sample")]
    value: f32,
    offset: Option<i32>,
    #[serde(default = "standard_revision")]
    revision: u32,
}

fn standard_revision() -> u32 {
    1
}

#[openrust::input]
#[validate(anyone)]
struct Calibrate {
    readings: Vec<Reading>,
    #[validate(required_if(readings, json!([{"value":0.3,"revision":1,"source":"lab"}])))]
    notes: Option<String>,
}
```

### Conditions on JSON values {#json-conditional-rules}

For a value derived with `database::Json`, a condition compares the complete JSON value produced by serializing the decoded field. Object and array comparisons preserve member types. Scalar conditions use the usual boolean and numeric conversions. Both `{"locale":"fr"}` and its Serde alias `{"language":"fr"}` require `confirm` in this example.

```rust
use openrust::database;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize, Serialize, database::Json)]
struct Preferences {
    #[serde(alias = "language")]
    locale: String,
}

#[openrust::input]
struct Profile {
    preferences: Preferences,
    #[validate(required_if(preferences, json!({"locale":"fr"})))]
    confirm: Option<String>,
}
```

### Programmatic conditions {#programmatic-conditional-rules}

The conditional constructors ending in `_value` take a field path and one typed comparison value. A nested field refers to its own object. String comparisons preserve case. Arrays and objects are compared as complete values.

```rust
use openrust::validation::{Rule, Rules, ValidationResult};
use serde_json::{Map, Value};

async fn validate_shipment(input: &Map<String, Value>) -> ValidationResult<()> {
    Rules::new()
        .field("address", [Rule::required_if_value("delivery", "ship")])
        .field("signature", [Rule::required_if_value("registered", true)])
        .field("pickup_code", [Rule::prohibited_unless_value("delivery", "pickup")])
        .validate(input)
        .await
}
```

Use `required_if_value` when a rule depends on another input field. The existing `required_if` accepts a Boolean or a callback. A missing dependency skips `required_if_value`. The other typed comparisons with null also match a missing dependency. Convert `i128` and `u128` with `RuleValue::try_from`. It rejects values outside the validator’s exact JSON integer range.

For `i64` and `u64` fields, `required_if` distinguishes the largest integer from the next smaller one in both JSON and form input. It also distinguishes `i64::MIN` from `i64::MIN + 1`. An out-of-range integer produces a 422 error on the submitted field name, not on the dependent field.

Typed `f32` and `f64` fields require finite values. A valid JSON number outside the field’s range, such as `1e39` for `f32` or `1e309` for `f64`, returns 422 on the submitted field. Form values such as `NaN` and `inf` also return 422. Malformed JSON such as `1e+` returns 400.

For a list submitted as `rows`, `Valid<T>` and `Json<T>` report errors using the submitted names and original indexes, such as `rows.0.wire` and `rows.2.wide`. Valid items between them do not renumber the errors.

## Validating incoming requests {#validating-incoming-requests}

Call `request.validate(rules).await?` directly in a handler. It uses the application validator and the current request, returning only validated input. Validation failures use the normal JSON 422 or Web redirect/session error pipeline.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};

fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("title", "required|string|max:255")])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

Use `request.validate_with_bag("post", rules).await?` for a named error bag. The Request facade delegates to the same instance methods. In validation middleware, Precognition applies `Precognition-Validate-Only` and returns a successful preflight before subsequent business logic. Keep ordinary route actions out of preflight execution; use a Form Request or validation middleware for precognitive validation.

## Database Validation Rules {#database-validation-rules}

Use `exists:table,column` to require a matching row and `unique:table,column` to reject an existing value. Omit the column to use the field name and prefix the table with `connection.` to select a named database connection. Both rules use the write connection. For an array, `exists` uses one query to check that all distinct values exist.

In string rules, quote parameter values that contain commas, for example `exists:directory.references,reference,namespace,"team,west"`. A text exclusion ID such as `001` keeps its leading zeros. Array existence checks use scalar string representations to count distinct inputs.

```rust
use openrust::validation::{Rule, RuleSet, ValidationResult};

fn account_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([
        ("account_id", "required|integer|exists:directory.accounts"),
        ("ref", r#"exists:directory.references,reference,namespace,"team,west""#),
    ])?
        .field("email", [
            Rule::unique_named("directory.accounts", Some("email"))
                .without_trashed(None)
                .into(),
        ])
}
```

Fluent rules support query constraints and soft-deleted rows. When updating a row, use `ignore` with a trusted identifier or `ignore_model` with a model already resolved and authorized by the application. Use a database unique constraint to enforce uniqueness across concurrent writes.

`r#where` accepts a column or `DatabaseWhere::callback`, and a scalar or an array of typed bindings. Arrays become `where_in`; `where_not` with an array becomes `where_not_in`, including empty arrays. Pass `Value::Null` for the optional value when supplying a callback or a null constraint: Rust cannot overload method arity or omit ordinary arguments. Callbacks reuse the existing nested query conditions; the explicit null placeholder adds no SQL condition. The named `directory` database connection must be configured before using this example.

```rust
use openrust::{database::Value, validation::{Rule, RuleSet, ValidationResult, rules::DatabaseWhere}};
fn directory_rules() -> ValidationResult<RuleSet> {
    RuleSet::new()
        .field("id", [Rule::exists_named("directory.accounts", Some("account_id"))
            .r#where(DatabaseWhere::callback(|query| query.r#where("tenant", "=", 7).or_where("tenant", "=", 8)), Value::Null)
            .where_null("deleted_at").into()])?
        .field("email", [Rule::unique_named("directory.accounts", Some("email"))
            .r#where("tenant", [7, 8]).where_null("deleted_at").into()])
}
```

## Form Request Validation {#form-request-validation}

### Creating a form request {#creating-form-requests}

```sh
./artisan make:request StoreArticleRequest
./artisan make:request Admin/StoreArticleRequest
```

The command creates `app/http/requests/store_article_request.rs` (or the nested `admin/` module file). The generated type implements `FormRequest`, derives `Default`, and defines `authorize` and `rules`. Authorization denies by default: explicitly implement your authorization before using the form. Rules start empty, ready for your application’s fields.

Declare `pub(crate) mod requests;` in `app/http/mod.rs`, then declare the generated file module in `app/http/requests/mod.rs` (for example, `pub(crate) mod store_article_request;`). Rust requires compiled module declarations; the generator preserves existing module files. Use `ValidatedFormRequest<StoreArticleRequest>` as the typed action argument.

`-f` / `--force` replaces an existing file. Without it, duplicate generation reports the conflict, preserves the file and exits 0, matching the general generator contract; invalid names and write errors exit 1. `./artisan stub:publish` publishes `stubs/request.rs.stub`; edit it to customize future requests. Nested names accept `/` or `\`; `App/Http/Requests/StoreArticleRequest` is also supported.

Use `ValidatedFormRequest<F>` as a typed action parameter. The router creates the form request, prepares the input, authorizes, validates, and calls `passed_validation` before dispatching the action. An authorization denial returns HTTP 403.

```rust
use openrust::{
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, Response, StatusCode},
    routing::RoutingError,
    support::facades::Route,
    validation::{RuleSet, ValidationResult},
};

#[derive(Default)]
struct StoreUser;

impl FormRequest for StoreUser {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("name", "required|string")])
    }
}

async fn store(form: ValidatedFormRequest<StoreUser>) -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, form.validated().all())
}

fn register() -> Result<(), RoutingError> {
    Route::post("/users", store)?;
    Ok(())
}
```

A form request implements `Default` for construction. A transient container binding for the form type can supply constructor dependencies. Use `ControllerDispatcher::with_form_request` for a controller method or `ResourceController::action_with_form_request` for a resource action. A controller using either adapter also receives the original request and its route parameters. Call `validate_resolved` for explicit validation.

## Validating Files {#validating-files}

Use `Data::from_request` for manual multipart validation. Form requests include uploads automatically. Access validated uploads by dotted path with `validated.file`, including indexed paths such as `attachments.0`. The JSON view represents file leaves as null.

### Typed multipart fields {#typed-multipart-fields}

Declare uploaded files as `UploadedFile`, `Option<UploadedFile>`, or `Vec<UploadedFile>`. `Valid<T>` checks the rules and gives the handler the actual files. `Request::parse` decodes the same typed files without running the rules. Uploads come from multipart file parts, including field aliases.

```rust
use openrust::http::UploadedFile;

#[openrust::input]
#[validate(anyone)]
struct UploadProfile {
    #[validate(required, image, max_kilobytes(2048))]
    avatar: UploadedFile,
    #[serde(alias = "document")]
    #[validate(mimes("pdf"), max_kilobytes(10240))]
    resume: Option<UploadedFile>,
    #[validate(file, min_items(1), mimes("image/*"))]
    photos: Vec<UploadedFile>,
}
```

The file rules also check lists and keyed groups. Each member must be a file and pass the rule. An empty group fails. Use `min_items` and `max_items` for the number of files.

| Attribute | Check |
| --- | --- |
| `file` | An uploaded file |
| `image` | Content signature of JPEG, PNG, GIF, BMP, or WebP |
| `mimes("pdf", "video/*")` | Content signature by extension, MIME type, or MIME family |
| `extensions("csv")` | Client filename extension, ignoring case |
| `min_kilobytes(10)` | At least 10 × 1,024 bytes |
| `max_kilobytes(2048)` | At most 2,048 × 1,024 bytes |

Masked filenames and claimed MIME headers do not change the content check. The `image` attribute excludes SVG. CSV and plain text have no supported content signature. Use `extensions("csv")` to check the submitted name, and validate its contents separately.

Programmatic rules return `Rule` directly through `Rule::uploaded_file()` for this check. `Rule::file()` still returns the configurable `File` builder.

```rust
use openrust::validation::{Rule, Rules};

fn attachment_rules() -> Rules {
    Rules::new().field("attachment", [
        Rule::required(),
        Rule::uploaded_file(),
        Rule::mimes(["pdf", "image/*"]),
        Rule::max_kilobytes(5120),
    ])
}
```

An already constructed input can also be validated. Calling `Validate::validate()` checks the files held by the Rust value, including nested fields. It runs the declared rules without invoking request authorization.

```rust
use openrust::validation::{Validate, ValidationError};

async fn validate_profile(profile: &UploadProfile) -> Result<(), ValidationError> {
    profile.validate().await
}
```

### String rules and the file builder

`mimes` and `mimetypes` infer the type from file content. `extensions` checks the client's filename extension. Use both when the content type and filename extension matter. Use `image:allow_svg` or `File::image(true)` to accept SVG. The `size`, `min`, `max` and `between` rules measure files in kilobytes of 1,024 bytes.

Content checks recognize JSON objects and arrays as `application/json`, CSV content as plain text, and empty uploads as `application/x-empty`. Use `extensions:csv` when the client's CSV filename extension matters.

Use `dimensions` to constrain width, height, or aspect ratio. Ratios can be decimals or fractions such as `16/9`. SVG accepted by the image rule bypasses raster dimension checks. Use `encoding:UTF-8` or `File::default().encoding("UTF-8")` to check a file's bytes. Use supported encoding names such as UTF-8, ASCII, UTF-16, UTF-32, SJIS, CP932, or EUC-CN. Choose CP932 or SJIS-win for Windows Shift-JIS extensions.

For single-byte uploads, use `encoding:CP850` or `File::default().encoding("ArmSCII-8")`. CP850 accepts every byte. ArmSCII-8 and the Windows or ISO encodings with undefined positions reject those bytes according to PHP mbstring. Encoding validation preserves the uploaded bytes.

For East Asian double-byte uploads, choose the encoding used by the file. `encoding:BIG-5` and `encoding:EUC-KR` check the standard byte ranges. Use `File::default().encoding("CP950")` or `File::default().encoding("UHC")` for the corresponding Windows extensions. Each encoding rejects incomplete pairs and unassigned byte positions according to PHP mbstring.

Use `encoding:EUC-CN` for its assigned two-byte positions and `encoding:CP936` for the Windows byte repertoire. `encoding:GB18030` and `File::default().encoding("GB18030-2022")` follow PHP mbstring’s byte validation. Both accept the same two-byte and four-byte sequences.

Use `encoding:EUC-JP` or `encoding:eucJP-win` for their respective Japanese byte tables. The fluent file rule also accepts `File::default().encoding("CP51932")` and `File::default().encoding("EUC-JP-2004")`. PHP mbstring defines the assigned two-byte and three-byte positions for each variant.

Shift-JIS file validation also supports `SJIS-mac`, `SJIS-2004`, and the `SJIS-Mobile#DOCOMO`, `SJIS-Mobile#KDDI`, and `SJIS-Mobile#SOFTBANK` variants. Choose the file’s encoding, for example `encoding:SJIS-mac` or `File::default().encoding("SJIS-Mobile#SOFTBANK")`. The SoftBank variant also validates its legacy emoji escape sequences.

Use `encoding:ISO-2022-JP` or `encoding:JIS` to check Japanese escape sequences and the return to ASCII before the end of input. The file rule also accepts `ISO-2022-JP-MS`, `ISO-2022-JP-2004`, `ISO-2022-JP-MOBILE#KDDI`, and `CP50220` through `CP50222`, each with PHP mbstring’s rules for character sets and end state.

For HZ, EUC-TW, and ISO-2022-KR uploads, use `encoding:HZ`, `File::default().encoding("EUC-TW")`, or `encoding:ISO-2022-KR`. PHP mbstring validates the escape and shift sequences of HZ and ISO-2022-KR. Its EUC-TW validation covers the assigned positions in CNS 11643 planes 1, 2, and 14.

The four carrier-specific UTF-8 encodings use standard UTF-8 byte validation. For example, use `encoding:UTF-8-Mobile#DOCOMO` or `File::default().encoding("UTF-8-Mobile#SOFTBANK")`. The other two names are `UTF-8-Mobile#KDDI-A` and `UTF-8-Mobile#KDDI-B`. Validation preserves private-use characters in the original bytes.

For TIFF and ICO uploads, combine `file` with a size rule such as `dimensions:width=100,height=100`. TIFF dimensions come from the first image directory. ICO dimensions come from the last entry with the highest bit depth. These checks read metadata without decoding pixels. The `image` rule excludes TIFF and ICO.

PSD and JPEG 2000 uploads can use the same rules. For a JP2 file, dimensions come from its first root-level codestream. For a raw JPEG 2000 codestream, dimensions come from its SIZ marker. The `image` rule excludes both formats.

The same metadata check covers IFF bitmaps, WBMP, XBM, and SWF with an uncompressed or zlib-compressed body. SWF dimensions come from its stage rectangle.

```rust
use openrust::{
    contracts::validation::Validator as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, Rule, RuleSet, rules::File},
};

fn upload(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Data::from_request(request).await?;
        let rules = RuleSet::new().field("image", [
            Rule::required(),
            File::image(false)
                .dimensions(Rule::dimensions().min_width(256).ratio("1/1"))
                .max("2mb")
                .into(),
        ])?;
        let validated = Validator::make(data, rules)?.validate().await?;
        let size = validated.file("image").map(|file| file.get_size());
        Response::json(StatusCode::OK, serde_json::json!({ "size": size }))
    })
}
```

### Transfer Encoding {#transfer-encoding}

Use `base64` for canonical Base64 text. For an uploaded file, `encoding:BASE64` checks the PHP mbstring Base64 alphabet, which allows `=`, space, tab, CR, and LF anywhere in the input. The mbstring compatibility check for `Quoted-Printable`, `HTML-ENTITIES` and `UUENCODE` accepts arbitrary bytes.

```rust
use openrust::validation::{Rule, RuleSet, ValidationResult, rules::File};

fn transfer_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([("value", "required|base64")])?
        .field("upload", [Rule::required(), File::default().encoding("BASE64").into()])
}
```

### UTF-7 and UTF7-IMAP {#utf7-encoding}

Use `UTF-7` for standard UTF-7 or `UTF7-IMAP` for IMAP's modified form. Both check shifted UTF-16 units and reject malformed surrogate pairs and nonzero padding bits. UTF7-IMAP requires a closing `-` for each shifted sequence.

```rust
use openrust::validation::{RuleSet, ValidationResult};

fn mailbox_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([
        ("subject", "required|string|encoding:UTF-7"),
        ("folder", "required|string|encoding:UTF7-IMAP"),
    ])
}
```

## Validation Error Response Format

For requests that expect JSON, a validation failure returns HTTP 422 with `message` and an `errors` object keyed by field. Expanded keys use dot notation, such as `users.0.email`. Override rule messages and attribute labels in the active locale’s `lang/<locale>/validation.json`.

In rule paths, escape literal dots, asterisks and backslashes with a backslash. A complete path, including separators and escape characters, can occupy up to 1,024 UTF-8 bytes. The same limit applies after wildcard expansion.

Automatic validation and typed decoding stop adding errors when the report reaches 1,000 failed fields or 256 KiB of UTF-8 field keys and messages. The error that reaches or exceeds the byte threshold is included, even if it is the first error.

## Displaying Validation Errors

A failed validation on a session-backed web route redirects to the form and flashes its errors and submitted input for the next request. Blade views receive the request’s error bags as `$errors`. Use `request.old(Some("profile.name"))` to repopulate a field.

The redirect uses the configured target first, then a same-origin Referer, then the previous page stored in the session. The previous page's query string is retained. If no target is available, the response redirects to `/`.

### Named Error Bags

Use `validate_with_bag("profile")` on a validator or override `FormRequest::error_bag` to name the bag. In Blade, `$errors->profile->name` selects the messages for the name field in that bag.

### Excluding Sensitive Input

Password fields are omitted from flashed input. Register additional paths in `with_exceptions` with `dont_flash`.

```rust
use openrust::foundation::configuration::Exceptions;

fn configure(exceptions: &mut Exceptions) {
    exceptions.dont_flash(["profile.secret"]);
}
```
## Standard Rules and Validation Hooks

Size rules calculate numeric values only when `numeric`, `integer`, or `decimal` is declared; otherwise strings use character counts, arrays use item counts, and uploaded files use kilobytes. The error message type follows the declared rules, with numeric before array/list before file before string. Boolean and null values use their scalar text length; floats use the existing 14-significant-digit scalar conversion before size comparisons. Validation preserves the original input type.

The rule parser accepts `numeric`, `date`, `in:a,b`, `regex:/pattern/u`, `required_if:field,value`, `exclude_if:field,value`, `accepted`, `url`, `uuid`, and `array:key1,key2`, alongside the rules described above. `array:key1,key2` rejects unlisted keys; `in` checks each array element when combined with `array`. Excluded fields, including uploaded files, are removed from validated data. Rules run in declaration order.

Default `integer` follows PHP integer validation, including some integral floats and `true`; `integer:strict` requires a JSON integer and `boolean:strict` requires a JSON boolean. Numeric size rules accept negative and decimal bounds and compare decimal values without converting them to binary floats. Scientific-notation exponents outside -1000 to 1000 return an execution error.

Floats first use PHP’s default 14 significant digits when converted to text: the float `1e13` passes, `1e14` fails, and the integer `100000000000000` passes. `regex` accepts only strings or numbers; booleans and `null` without `nullable` fail.

Use `Rule::parse` inside a `RuleSet::field` array for regular expressions containing `|`, so the separator is not interpreted as another rule. PCRE2 modifiers `i m s x u A U J n D S X r` are supported. `D` makes `$` match only the end of the subject unless multiline mode is enabled. `S` is accepted without extra study, and `X` uses PCRE2’s existing strict escape handling. `r` restricts ASCII/non-ASCII case folding. Leading ASCII whitespace is skipped; spaces and newlines between modifiers are ignored. Unknown modifiers, including tabs between modifiers, return `InvalidRule`.

`Validator::after` runs after rule checks and can add errors. `sometimes` conditionally adds rules; wildcard callbacks receive the parent item. `stop_on_first_failure(true)` stops checks across fields, while `bail` stops one field. `safe()` requires successful validation and exposes only validated data.

Form requests execute `prepare_for_validation`, `authorize`, `with_validator`, validation and `after`, then `passed_validation`. Authorization and validation failure stop the action. Precognition with `Precognition-Validate-Only` does not call `passed_validation`; successful Precognition without that header may call it before short-circuiting the action. Each request has its own validator.

## Working with Validated Input {#working-with-validated-input}

`Validator::safe()` returns `support::ValidatedInput` after successful validation; `ValidatedFormRequest::safe()` borrows the already validated result. `only` and `except` select concrete nested paths, `merge` returns a new result, and `collect` returns the existing `Collection<RequestValue>`. The original input remains unchanged. Both borrowed and owned iteration expose top-level key/value pairs.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};
use serde_json::json;

fn store_safe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input = request.validate(RuleSet::parse([
            ("name", "required|string"),
            ("email", "required|email"),
        ])?).await?;
        let selected = input.only(&["name", "email"])?;
        let without_email = input.except(&["email"])?;
        let merged = input.merge(json!({"role": "reader"}))?;
        let collection = input.collect();
        Response::json(StatusCode::CREATED, json!({
            "selected": selected,
            "without_email": without_email,
            "merged": merged,
            "collection": collection,
            "name": input["name"],
        }))
    })
}
```

Subsets remain typed `ValidatedInput` values rather than untyped arrays so uploaded file handles survive filtering and merging. Use `file()` or typed collection values to access files; JSON projections represent files as `null` without exposing local paths. `to_array()` and indexing expose that JSON projection. `contracts::support::{ValidatedData, Arrayable, ArrayAccess}` provide the corresponding generic contracts. A manually constructed `ValidatedInput::new` does not run validation; use a request or validator for untrusted input.

## Enums and Value Lists {#rule-enum}

`Rule::r#enum::<E>()` and `rules::Enum<E>` validate an application enum through the existing `BackedEnum` mapping. `only` and `except` accept enum cases; a non-empty `only` list takes precedence. `when`, `unless` and `when_else` conditionally configure that same rule. `when_else` takes both branches explicitly because Rust has no optional function arguments. JSON remains a backing scalar, not a Rust enum object.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::BackedEnum,
    validation::{Rule, RuleSet},
};

#[derive(PartialEq)]
enum ServerStatus { Pending, Active }

impl BackedEnum for ServerStatus {
    type Backing = String;
    fn try_from_backing(value: String) -> Option<Self> {
        match value.as_str() {
            "pending" => Some(Self::Pending),
            "active" => Some(Self::Active),
            _ => None,
        }
    }
}

fn store_status(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Rule::r#enum::<ServerStatus>()
            .when(true, |rule| rule.only([ServerStatus::Active]));
        let data = request.validate(RuleSet::new()
            .field("status", [Rule::required(), rule.into()])?).await?;
        Response::json(StatusCode::CREATED, data)
    })
}

fn store_zone(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = request.validate(RuleSet::new()
            .field("zone", [Rule::required(), Rule::r#in(["first-zone", "second-zone"]).into()])?
            .field("topping", [Rule::not_in(["sprinkles", "cherries"]).into()])?).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

`Rule::r#in`, `rules::In`, `Rule::not_in` and `rules::NotIn` keep each list value intact, including commas and quotes. Members accept `Into<serde_json::Value>` and use the existing scalar conversion. Map application enum cases to their backing values explicitly for lists. The `r#` prefix is required for Rust keywords; it does not change the method name. Use `.into()` when combining a typed rule with ordinary rules in one array.

## Custom rules for typed input {#native-custom-rules}

Implement `validation::ValidationRule` and reference the rule by its Rust name in `#[validate(...)]`. Registration is unnecessary. You can also use `Rule::custom(Slug)` in a rule set. A declaration accepts Rust expressions such as `Slug`, `checks::Slug::new()`, or a constructor with generic arguments. The same expressions work inside `each(...)`.

```rust
use openrust::validation::{Field, RuleError, ValidationRule};

pub struct Slug;

impl ValidationRule for Slug {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(value) if value.chars().all(|c| c.is_ascii_lowercase() || c == '-') => Ok(()),
            _ => Err(field.reject("The :attribute field must be a slug.")),
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct StoreArticle {
    #[validate(required, max_length(100), Slug)]
    slug: String,
}
```

`field.value` contains the current validation value when present, including uploaded files through `as_file()`. `field.get("country")` reads a sibling field in the same object, including in a list item. `field.input.get("country")` reads from the whole input. Use `Message::new(template).with("country", country)` for custom placeholders. An attribute such as `Slug.message("Choose a valid :attribute.")` changes the wording for one field. Use `field.label()` and `field.other_label("country")` to read the same labels the validator uses.

A rule can await database queries and propagate service errors with `?`. `field.reject(...)` reports a field error from a template. Use `RuleError::invalid(...)` when the text must be displayed as written, including any literal placeholders. Add `bail` before an expensive check to skip it after an earlier rule fails. Return `true` from `implicit()` to check missing fields, blank strings and nullable values.

### Accessing the request {#custom-rule-request}

Use `field.request(rule_name)` in a rule invoked by `Valid<T>`, `ValidRequest<T>`, or `request.validate(rules)`. The shared request exposes headers and route metadata. Calling the same rule from standalone validation returns an execution error identifying the rule.

The same access works for a native `Query<T>` handler and for `Request::query_as` on the current request. Await the query while the request is still borrowed. The standalone Axum extractor supplies a bodyless request view for rules that read headers, the URI, or request extensions.

```rust
use openrust::validation::{Field, RuleError, ValidationRule};

struct RequestRegion;

impl ValidationRule for RequestRegion {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let request = field.request("request_region")?;
        let region = request.headers().get("x-region").and_then(|value| value.to_str().ok());
        if region.is_some() && field.value.and_then(|value| value.as_str()) == region {
            Ok(())
        } else {
            Err(field.reject("The region does not match this request."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct RegionalInput {
    #[validate(RequestRegion)]
    region: String,
}

#[openrust::query]
struct RegionalQuery {
    #[validate(RequestRegion)]
    region: String,
}
```

### Arrays, objects, and uploads in a rule {#custom-rule-input-view}

Use `field.input.array(path)` to iterate in array order and `field.input.object(path)` to read object keys and values. These views borrow the existing uploaded files. Use `field.input.fields()` for the root object. The `as_array()` and `as_object()` methods on an input value expose its JSON view.

Paths may use the declared input name or the alias actually used in the request. Sibling labels resolve through the same mapping.

Use `field.submitted_value()` for the current field before type conversion. Use `field.input.submitted()` to read the full input by the keys the client submitted, including aliases and uploads. Both read the parsed input after request middleware and input preparation. A form value such as `2` remains a string in this view even when the validation value is a number.

Use `InputValue::as_exact_number` to read a JSON number as an `InputNumber`. Its `as_str()` returns the numeric spelling, including trailing zeros and exponent notation. Read the submitted field when a typed conversion changes the current value. Exhaustive matches on `InputValue` must handle the `Number` variant.

Use `InputValue::get` for one literal object key. `value.get("a.b")` reads the key `a.b`, while `value.get("a").and_then(|a| a.get("b"))` reads a nested member. Missing keys and non-objects return `None`. Objects with uploads or exact numbers retain that metadata. Include `InputValue::Container` in exhaustive matches or use the accessors.

Use `value.at(0)` to read the first array member. `value.array()` and `value.object()` iterate over typed members, retaining uploaded files and exact numbers. `as_array()` and `as_object()` return the JSON views.

```rust
use openrust::http::UploadedFile;
use openrust::validation::{Field, InputValue, RuleError, ValidationRule};

struct StartsWithManifest;

impl ValidationRule for StartsWithManifest {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let submitted = field.input.submitted();
        let first = submitted.array("documents")
            .or_else(|| submitted.array("attachments"))
            .and_then(|mut files| files.next());
        if first.and_then(InputValue::as_file)
            .is_some_and(|file| file.get_client_original_name() == "manifest.txt")
        {
            Ok(())
        } else {
            Err(field.reject("Upload manifest.txt as the first attachment."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct Upload {
    #[serde(alias = "documents")]
    #[validate(StartsWithManifest)]
    attachments: Vec<UploadedFile>,
}
```

## Fluent Rule Builders {#fluent-rule-builders}

`rules::{StringRule, ArrayRule, Numeric, Date}` compile into the existing rule pipeline; validation order, error messages, wildcard dependencies and validated projection remain shared. Import `RuleBuilder` to chain string and array rules while preserving the existing `Rule::min` and `Rule::max` constructors: Rust cannot declare a static constructor and an inherent instance method with the same name. Typed builders also work directly through `.into()`.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleBuilder, RuleSet},
};

fn store_policy(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("name", [Rule::required(), Rule::string().alpha_dash(true).min(2).max(20)])?
            .field("amount", [Rule::required(), Rule::numeric(false).min(1).max(100).decimal(2, Some(2)).into()])?
            .field("starts_on", [Rule::required(), Rule::date().format("Y-m-d").after("2023-12-31").into()])?
            .field("website", [Rule::required(), Rule::url().protocols(["https"]).into()])?
            .field("id", [Rule::required(), Rule::uuid().version(4).into()])?
            .field("address", [Rule::required(), Rule::ip().version(4)?.into()])?
            .field("zone", [Rule::required(), Rule::timezone(["per_country", "US"]).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}

fn store_typed(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::validation::rules::{ArrayRule, Numeric, StringRule};
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("name", [StringRule::new().min(2).max(20).into()])?
            .field("profile", [ArrayRule::new(["name", "email"]).min(1).into()])?
            .field("count", [Numeric::new(true).integer(true).min(1).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_condition(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::validation::RuleCondition;
    Box::pin(async move {
        let required = RuleCondition::callback(|data| Ok(data.as_value()["requires_title"] == true));
        let rules = RuleSet::new()
            .field("title", [Rule::required_if(required).into()])?
            .field("metadata", [Rule::when(true, vec![Rule::array()], Vec::new()).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}

```

`Numeric` supports decimal places, digits, comparisons, multiples and strict integer checks. Fractional bounds use `BigDecimal` explicitly. `Date` supports formats, before/after/equality, exclusive or inclusive ranges, and today/now helpers using the current application clock and timezone. Date arguments accept strings or `support::Date`; date objects are formatted when the constraint is added. Builders support `when`, `unless` and `when_else`.

`rules::{Url, Uuid, IpAddress, Distinct, Timezone}` implement `contracts::validation::ParameterizedRule`; custom implementations can enter through `Rule::parameterized`. `Rule::distinct().strict().ignore_case()` configures element comparisons. IP versions accept 4 or 6 and return an error for other values. URL protocols, UUID versions (including `nil`/`max`) and `numeric:strict` also work in string rules. `integer_strict()` and `boolean_strict()` preserve the existing zero-argument constructors while exposing strict variants.

`Rule::when` and `Rule::unless` choose complete rule lists during compilation, before wildcard expansion. Boolean/callback objects such as `RequiredIf`, `RequiredUnless`, `ExcludeIf`, `ExcludeUnless`, `ProhibitedIf` and `ProhibitedUnless` compile per expanded attribute. `RuleCondition::lazy` accepts a zero-argument callback; `callback` receives the existing typed `Data`. Conditions run again after `set_data` or `set_rules`, not on every validation pass.

### Named Rule Factories {#named-rule-factories}

Named factories use the same validator as string rules. `rules::{AcceptedIf, DeclinedIf, MissingIf, MissingUnless, PresentIf, PresentUnless}` accept a field and a scalar or list of comparison values. `RequiredWith`, `RequiredWithout`, `PresentWith` and related field-list rules take explicit arrays or iterators; Rust has no variadic method arguments. Parameterized rules preserve comma and quote boundaries. `ArrayKeys`, `Contains`, `DoesntContain`, `Regex` and `NotRegex` also work as actual typed rules through `.into()`.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleBuilder, RuleSet},
};
fn store_factories(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("username", [Rule::required(), Rule::regex("/^[a-z]+$/").into(), Rule::confirmed().custom_field("confirmation")])?
            .field("terms", [Rule::accepted_if("account_type", ["personal", "business"]).into()])?
            .field("nickname", [Rule::exclude_with("username").into()])?
            .field("email", [Rule::required_without(["phone", "mobile"]).into()])?
            .field("settings", [Rule::present_if("account_type", "business").into()])?
            .field("profile", [Rule::array_keys(["name", "email"]).into()])?
            .field("roles", [Rule::contains(["reader"]).into(), Rule::doesnt_contain(["admin"]).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
```

`Confirmed::new().custom_field("confirmation")` and `Rule::confirmed().custom_field("confirmation")` select a custom confirmation field. `CurrentPassword::new().guard("web")` or `Rule::current_password(None).guard("web")` selects the named authentication guard, replacing the default selection; this requires a real authenticated guard and configured hasher. `Rule::file()` returns `File`; `Rule::image_file(false)` returns `ImageFile`. ImageFile shares file size, extension, encoding and dimension constraints; pass `true` explicitly to allow SVG.

## Rules that Receive Data and the Validator {#accessing-additional-data}

Implement `DataAwareRule::set_data` to receive the current typed `Data`, including upload metadata. Implement `ValidatorAwareRule::set_validator` to receive a handle to the same validator. Use `Rule::data_aware`, `Rule::validator_aware`, or `Rule::aware` when both traits are implemented. Stable Rust cannot dynamically discover optional traits on a `dyn ValidationRule`, so these adapters explicitly select the setters; `Rule::custom` remains the ordinary stateless entry.

```rust
use openrust::{
    contracts::validation::{DataAwareRule, ValidationRule, ValidatorAwareRule},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{
        Data, Rule, RuleContext, RuleFailure, RuleSet, ValidationError,
        ValidationFuture, ValidationResult, ValidatorHandle,
    },
};
use serde_json::{Value, json};

#[derive(Default)]
struct MatchesConfirmation { expected: Option<Value> }
impl DataAwareRule for MatchesConfirmation {
    fn set_data(&mut self, data: &Data) -> ValidationResult<()> {
        // 只保留当前规则需要的字段，不复制整份输入。
        self.expected = data.as_value().get("confirmation").cloned();
        Ok(())
    }
}
impl ValidationRule for MatchesConfirmation {
    fn validate<'a>(
        &'a self, _: &'a RuleContext<'_>, _: &'a str, value: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            Ok(if value == self.expected.as_ref() {
                Vec::new()
            } else {
                vec![RuleFailure::new("validation.confirmed")]
            })
        })
    }
}

#[derive(Default)]
struct NeedsReview { validator: Option<ValidatorHandle> }
impl ValidatorAwareRule for NeedsReview {
    fn set_validator(&mut self, validator: ValidatorHandle) -> ValidationResult<()> {
        self.validator = Some(validator);
        Ok(())
    }
}
impl ValidationRule for NeedsReview {
    fn validate<'a>(
        &'a self, _: &'a RuleContext<'_>, _: &'a str, _: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            let validator = self.validator.as_ref().ok_or(ValidationError::NotValidated)?;
            validator.with(|validator| {
                if validator.get_value("review")? == Some(&json!(true)) {
                    validator.errors_mut().add("review", "需要人工复核。");
                }
                Ok(())
            })?;
            Ok(Vec::new())
        })
    }
}

fn store_aware(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("value", [Rule::required(), Rule::data_aware(MatchesConfirmation::default())])?
            .field("status", [Rule::required(), Rule::validator_aware(NeedsReview::default())])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
```

For a rule implementing both traits, `set_data` runs before `set_validator`, followed by `validate`. Normal missing/blank/nullable skipping also skips setters; implicit rules follow their existing scheduling. Setters take `&mut self` and return `ValidationResult<()>` so failures propagate through the existing exception pipeline. Stateful rule instances are serialized only while their setters and validation execute; ordinary rules do not take that lock.

`ValidatorHandle::with` safely reads or mutates the original validator, including values, messages and its error bag. `with_async` also supports an asynchronous borrow. Nested conflicting borrows return an error instead of waiting forever. The handle works only in its current rule task; it becomes invalid after completion or cancellation and is not inherited by spawned tasks. Recursive validation of the same running validator is rejected. `RuleContext` and supplied `Data` are immutable snapshots; use the handle for live state after a mutation. Subsequent rules read the updated value, and cancellation restores the original validator to the caller.

`RuleContext::file()` exposes the uploaded file associated with the original value passed to the rule, even if a setter replaces that field. `context.data` reflects the snapshot taken after the setters; the handle provides the current validator state. Canonical escaped paths stay internal while the rule receives the display attribute name.

## Message Bags {#message-bags}

Use `MessageBag` to collect ordered field errors and `ViewErrorBag` for named bags. `add` suppresses duplicate messages; `merge(&other)` preserves duplicates. `first(key, format)` returns an empty string for a missing message. `get(key, format)` returns `MessageLookup::Exact` or a wildcard mapping that retains matching field names. Use `into_messages()` only when flattening is intended.

```rust
use openrust::support::{MessageBag, ViewErrorBag};

let mut messages = MessageBag::new([("email", ["Invalid email"])]);
messages.add_if(true, "name", "Required");
assert_eq!(messages.first(Some("email"), None), "Invalid email");
assert!(messages.has_any(["email", "phone"]));
messages.set_format(":key: :message");
assert_eq!(messages.first(Some("name"), None), "name: Required");
let mut errors = ViewErrorBag::new();
errors.put("profile", messages);
assert_eq!(errors.get_bag("profile").count(), 2);
assert_eq!(errors.count(), 0);
```

Named bag counts and forwarded read methods use only the `default` bag. Reading a missing bag does not register it; mutate an existing bag with `get_bag_mut`, or add one with `put`. JSON stores raw messages, independent of display format; decoding restores the default format. Message lists use contiguous Rust indices and JSON options follow Serde; PHP array indices, JSON flag bitmasks and runtime method dispatch are not exposed.


## Scalar and digit rules

Use `ascii`, `alpha`, `alpha_dash`, and `alpha_num` for character constraints. The alpha rules accept an `ascii` parameter; their default includes Unicode letters and combining marks, and the latter two also accept numbers. `list` requires contiguous integer keys starting at zero. Use `ip`, `ipv4`, `ipv6`, and `mac_address` for address formats, and `hex_color` for hexadecimal colors prefixed by `#` (3, 4, 6, or 8 digits).

`json` validates scalar JSON text; its parser accepts nesting below 128 containers. `digits:n`, `digits_between:min,max`, `min_digits:n`, and `max_digits:n` count ASCII digits after scalar conversion; signs and decimal points fail these digit rules. `decimal:n` or `decimal:min,max` checks the fractional digit count without accepting scientific notation. Missing required parameters or nonnumeric bounds return `InvalidRule`. These rules follow normal missing-field, blank-string, and `nullable` behavior; add `required` when a value must be provided.

Use `lowercase` and `uppercase` to check Unicode letter case without changing the input. `starts_with:a,b`, `ends_with:a,b`, `doesnt_start_with:a,b`, and `doesnt_end_with:a,b` accept strings and numbers and match any nonempty parameter. `not_regex:/pattern/flags` rejects a match and accepts the same pattern syntax as `regex`. Invalid patterns return `InvalidRule`; use an individual `Rule::parse` in a `RuleSet` when a pattern contains a pipe.

## Presence and Conditional Rules

`missing` requires a field to be absent; a supplied `null` still counts as present. `filled` allows absence but rejects an empty supplied value. `declined` requires `no`, `off`, `0`, integer zero, `false`, or boolean false. `prohibited` allows absence and empty values and rejects a populated value. `same:other` uses strict equality; `different:other,third` checks each supplied peer with strict equality.

Use `accepted_if`, `declined_if`, `missing_if`, `missing_unless`, `missing_with`, `missing_with_all`, `present_if`, `present_unless`, `present_with`, and `present_with_all` for conditional presence. Required values support `required_unless`, `required_with`, `required_with_all`, `required_without`, `required_without_all`, `required_if_accepted`, and `required_if_declined`. Presence checks count null as present; required checks also consider empty strings and arrays. Conditional parameters resolve wildcard indices from the current attribute.

`prohibited_if`, `prohibited_unless`, `prohibited_if_accepted`, `prohibited_if_declined`, and `prohibits` reject populated fields under the named condition. `exclude`, `exclude_unless`, `exclude_with`, and `exclude_without` remove matching fields from validated data, along with their child errors and uploaded files. Exclusion participates in the declared rule order; a preceding required failure can stop evaluation before exclusion. `nullable` does not bypass implicit presence rules.

## Array Membership and Formats

`array_keys:a,b` limits allowed keys; `required_array_keys:a,b` requires every key, and `in_array_keys:a,b` requires at least one. `contains:a,b` uses loose value comparison for every requested value; `doesnt_contain:a,b` uses strict comparison to reject each listed string. `not_in:a,b` reverses `in`; with an `array` rule, it reverses the result for the whole array.

`in_array:pool.*` checks strict equality against flattened candidate fields. `distinct` rejects duplicates under the declared wildcard field; `strict` preserves scalar types, while `ignore_case` uses Unicode regular-expression case matching for strings. `date_format:Y-m-d,Y/m/d` accepts any supplied format and checks the formatted result against the original input; its error names the first format. `ulid` checks a 26-character ULID, including the first-character bound.

`multiple_of:0.1` checks an exact decimal remainder. A zero divisor always fails. Scientific exponents outside -1000 to 1000 return an execution error, including in the divisor. Customize array-key errors with `:unexpected`; `:Unexpected` capitalizes the whole list only at its start, while `:UNEXPECTED` capitalizes every letter.

## Dates, Sizes, and DNS

`before:other`, `before_or_equal:other`, `after:other`, `after_or_equal:other`, and `date_equals:other` compare dates against a literal or another field. They use the application timezone and test clock. Without `date_format`, comparisons use whole seconds; with a format, microseconds participate. Use `date` or `date_format` alongside a comparison when the input itself must be a valid date.

`gt:other`, `lt:other`, `gte:other`, and `lte:other` compare numeric values, string lengths, array counts, or file kilobytes. Numeric inputs support a literal threshold. Peer values must have the same type unless both are numeric. Each comparison determines its own numeric classification; it does not change later size rules.

`timezone` accepts exact identifiers from the bundled IANA 2025b data. Use `timezone:all_with_bc` to include aliases, a region such as `timezone:asia`, or `timezone:per_country,CN` for a country. Names are case sensitive; the group and country parameters are case insensitive. Invalid groups or country parameter lengths return `InvalidRule`.

`active_url` requires a host with DNS A or AAAA records. It uses asynchronous DNS queries and does not accept a numeric IP merely because the operating system can resolve it. `validator.set_dns_resolver(resolver)` accepts a Hickory 0.25 resolver with explicit nameservers, timeout and retry settings. DNS lookup failures fail validation. `validator.fake_dns_lookups(true)` enables hostname-only test behavior for that validator; pass `false` to restore real DNS. The test switch is instance scoped so concurrent validators remain independent.

## Updating a Validator

Use `get_data`, `get_value`, and `get_rules` to inspect input and expanded rules. `get_rules` returns ordered `(attribute, rules)` pairs using native escaped paths. `set_value` updates one concrete path; wildcards are rejected. `set_data` replaces the input and restores the rules supplied to `set_rules` or the factory. `add_rules` merges temporary rules; `append_rules` also makes the merged declarations the next reset baseline.

`set_custom_messages` merges messages. `set_attribute_names` and `set_value_names` replace their maps, while `add_custom_attributes` and `add_custom_values` merge at the field level. `get_localizer` and `set_localizer` expose the translator used for errors. Outside an active validation pass, mutations discard cached success and errors; call `validate().await` again before reading `validated()` or `safe()`.

`get_exception` and `set_exception` use a typed function `fn(MessageBag, Option<&Localizer>) -> ValidationException`. It can customize the actual rejection status, error bag, and redirect. The return type replaces runtime exception class names and inheritance; each validator keeps its own factory.

## Registering validation extensions

In a service provider, use `Validator::extend` for ordinary rules, `extend_implicit` for rules that must also inspect missing or empty values, and `extend_dependent` for rules whose parameters reference other fields. Register `ProjectCode` or `project_code` and use `project_code` in declarations. Each validator receives a snapshot of the factory registrations when created.

```rust
use openrust::support::facades::Validator;

Validator::extend("upper_code", |_, value, _, _| {
    Ok(value.and_then(serde_json::Value::as_str)
        .is_some_and(|value| value.chars().all(|ch| ch.is_ascii_uppercase())))
}, Some("The :attribute must contain uppercase letters."))?;
```

Callbacks receive the attribute, `Option<&Value>`, parameters and a shared validator reference, and return `ValidationResult<bool>`. Ordinary rules skip missing values and empty strings; `nullable` skips null, and `sometimes` still skips missing fields. Implicit rules can inspect missing, empty and null values. Dependent rules expand parameters such as `items.*.other` for the current item. An `Err` propagates as an execution error. Use `Rule::custom` and `ValidationRule` for async rules.

Register a message callback using `Validator::replacer`. It receives the selected message, attribute, rule name, parameter list and shared validator reference, and returns the final message. Custom or translated messages and attribute names are resolved first. A registered replacer takes responsibility for rule placeholders such as `:min`. `Factory::resolver` accepts and returns an owned validator for construction customization. Rust uses closures and explicitly resolved services; runtime `Class@method` strings and dynamic validator subclasses are unsupported.

On one validator, use `add_extension`, `add_implicit_extension`, `add_dependent_extension` and `add_replacer`. Their plural forms accept `(String, Arc<callback>)` entries. These changes invalidate cached validation results and require revalidation.

The default factory policy is `exclude_unvalidated_array_keys()`: when a parent has an unparameterized `array` or `list` rule and nested rules, validated output contains only the validated child keys. `include_unvalidated_array_keys()` includes all parent keys for subsequently created validators; `exclude_unvalidated_array_keys()` restores the default. `array:name,email` already restricts allowed keys and does not use this pruning policy. The public `exclude_unvalidated_array_keys` boolean can be changed on one validator; subsequent `validated()` and `safe()` calls use that policy immediately.

## Custom messages and field labels {#custom-validation-messages}

Use `validate_with(rules, messages, attributes)` for the optional message and attribute maps. Use `validate_with_bag_and_options(bag, rules, messages, attributes)` for a named bag. The Request facade exposes the same entries; existing `validate` and `validate_with_bag` calls keep their defaults. Rust represents PHP’s optional arguments with explicit additional methods.

```rust
use std::collections::BTreeMap;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};

fn store_with_messages(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("title", "required|string|min:3")])?;
        let messages = BTreeMap::from([("title.required".into(), "Please provide :attribute.".into())]);
        let attributes = BTreeMap::from([("title".into(), "article title".into())]);
        let data = request.validate_with(rules, messages, attributes).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

For manually constructed validators, call `Validator::make_with(data, rules, messages, attributes)`. A Form Request can override `messages()` and `attributes()`, both returning `BTreeMap<String, String>`. All entries use the same application factory and preserve JSON 422, Web redirects/error bags and Precognition. These maps apply only to that validator and do not change shared translations.

## Rejecting unknown fields {#failing-on-unknown-fields}

Return `Some(true)` from `FormRequest::fail_on_unknown_fields` to reject body fields absent from the declared rules. `Some(false)` explicitly disables it for that form; the default `None` inherits the application default. The default application policy is disabled.

```rust
use openrust::{
    foundation::http::FormRequest,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{RuleSet, ValidationResult},
};

struct StoreArticle;

impl FormRequest for StoreArticle {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }

    fn fail_on_unknown_fields(&self) -> Option<bool> {
        Some(true)
    }
}

fn store_strict(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = StoreArticle.validate_resolved(request).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

In a provider’s boot method, resolve `foundation::http::FormRequestDefaults` through `app.container().make::<FormRequestDefaults>()?` and call `fail_on_unknown_fields(true)`. This replaces the upstream process-wide static toggle with application-scoped state, preventing one application from changing another. Validation uses body leaf keys, including nested and wildcard declarations and confirmation companions. Query parameters, uploads, `_token` and `_method` are not rejected by this policy. An `array` rule alone does not authorize every child key. Failures use the existing translated `validation.prohibited` message, JSON 422 or Web error bag; Precognition applies this check before successful preflight completion.

A named bag also works with `@error` and its `@else` fallback:

```blade
@error('title', 'article')
    <span>{{ $message }}</span>
@else
    <span>—</span>
@enderror
```

### Typed input with unknown fields {#typed-unknown-fields}

For a typed input, place `#[serde(deny_unknown_fields)]` on the input struct. Unknown keys are reported by submitted field name with the `prohibited` message, including keys whose values are empty. The declaration applies only to that struct. Apply it separately to nested structs that also reject unknown keys.

```rust
use openrust::prelude::*;

#[openrust::input]
#[serde(deny_unknown_fields)]
#[validate(anyone)]
struct ArticleInput {
    title: String,
}

async fn store(Valid(article): Valid<ArticleInput>) -> Json<String> {
    Json(article.title)
}
```

`Valid<T>`, `Request::parse` and `Json<T>` report field errors with JSON status 422. A strict `Query<T>` reports them with status 400. For a Web form using `Valid<T>`, the errors are available in the form error bag after the redirect.

## Generate rule objects {#creating-custom-rules}

Create a normal rule or an implicit rule with the following commands (use separate names):

```sh
./artisan make:rule Uppercase
./artisan make:rule RequiredTitle --implicit
```

Files are written to `app/rules/uppercase.rs` and `app/rules/required_title.rs`. Declare them in `app/rules/mod.rs` and expose the `rules` module from `app/mod.rs`, then import the generated type and pass it to `Rule::custom`. Nested names such as `Admin/Uppercase` are supported. `-i` is the short form of `--implicit`; `-f` / `--force` overwrites an existing file. Without force, a duplicate reports a conflict and preserves the original file.

`./artisan stub:publish` exposes `stubs/rule.rs.stub` and `stubs/rule.implicit.rs.stub` for application-specific generation. Both templates initially return an empty failure list: an implicit flag alone does not require a field. Implement rejection in `validate`, for example as shown below. Module-qualified imports also allow type names such as `RuleContext`, `Box`, `Option` or `Result` without conflicting with template internals.

## Field-specific closures {#using-closures}

Pass a synchronous closure directly to `Rule::custom`; no application-wide registration is needed. It receives the current rule context, the unescaped attribute name and `Option<&Value>`; return a list of `RuleFailure` values. An execution error propagates through the normal HTTP error pipeline. Rule objects keep the existing async `ValidationRule::validate` contract.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleContext, RuleFailure, RuleSet, ValidationResult},
};
use serde_json::Value;

fn store_callback(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Rule::custom(|_: &RuleContext<'_>, attribute: &str, value: Option<&Value>| -> ValidationResult<_> {
            Ok(if value.and_then(Value::as_str) == Some("foo") {
                vec![RuleFailure::new(format!("The {attribute} is invalid."))]
            } else {
                Vec::new()
            })
        });
        let rules = RuleSet::new().field("title", [Rule::required(), Rule::string(), rule])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

## Implicit rule objects {#implicit-rules}

Override `ValidationRule::is_implicit()` to run when a field is missing, empty or null, including nullable fields. `sometimes` still skips an absent field. The flag does not reject input by itself: return a failure when required. Ordinary callbacks skip absent fields, raw empty strings and nullable nulls; normal HTTP empty-string-to-null processing occurs before request validation. `RuleContext::data` exposes the input used by this validator without copying it into shared rule state. Failure translation keys use the validator’s current translator; ValidatorAware setters are not provided by this interface.

```rust
use openrust::{
    contracts::validation::ValidationRule,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleContext, RuleFailure, RuleSet, ValidationFuture, ValidationResult},
};
use serde_json::Value;

struct RequiredTitle;

impl ValidationRule for RequiredTitle {
    fn is_implicit(&self) -> bool { true }

    fn validate<'a>(
        &'a self,
        _context: &'a RuleContext<'_>,
        _attribute: &'a str,
        value: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            Ok(if value.is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())) {
                vec![RuleFailure::new("validation.required")]
            } else {
                Vec::new()
            })
        })
    }
}

fn store_implicit(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("title", [Rule::bail(), Rule::custom(RequiredTitle), Rule::string()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

## Translate rule failures {#translating-validation-messages}

Call `RuleFailure::translate` with the current `RuleContext`, replacement values and an optional locale; `None` uses the current validator language. Use application keys such as `rules.invalid` from `lang/fr/rules.json`. `translate_choice(context, count, replacements, locale)` additionally selects a plural branch using the existing translator. Each failure keeps its own selection: it does not change another failure or the request language. Missing keys remain keys, and literal messages still receive replacements. Explicitly translated messages bypass generic rule-message overrides. Construct failures through `RuleFailure::new`; the translation marker is not serialized into HTTP responses. The explicit context borrows the original translator and resolves the message immediately; it avoids hidden global state and delayed locale selection.

```rust
use openrust::validation::{RuleContext, RuleFailure};
use std::collections::BTreeMap;

fn localized_failure(context: &RuleContext<'_>) -> RuleFailure {
    RuleFailure::new("rules.invalid").translate(
        context,
        BTreeMap::from([("token".into(), "X".into())]),
        Some("fr"),
    )
}
```

## Any complete rule group {#rule-any-of}

`Rule::any_of` accepts alternative lists of rules. Every rule in one group must pass; later groups stop running after a successful group. `rules::AnyOf::new` provides the same builder. Add `required` separately when an absent field must be rejected.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleSet},
};

fn store_choice(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let choice = Rule::any_of([
            vec![Rule::email()],
            vec![Rule::string(), Rule::min(6)],
        ]);
        let rules = RuleSet::new().field("contact", [Rule::required(), choice.into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_contact(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let choice = Rule::any_of([
            RuleSet::parse([("email", "required|email")])?,
            RuleSet::parse([("name", "required|string|min:6")])?,
        ]);
        let rules = RuleSet::new().field("contact", [Rule::required(), choice.into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

For associative input, pass alternatives built with `RuleSet`; each group checks its own field mapping. Child validators use the current application factory, including extensions, database presence checks, custom messages and attribute names. Uploaded files keep their typed handles in nested groups. A group check does not replace the outer value with the child’s filtered result: use allowed array keys when additional fields must be rejected.

This rule requires an active application facade scope, like the other validation facades. Empty alternatives reject a supplied value; an empty individual group passes. All-failed groups report `validation.any_of` on the outer field and support its custom message.

## Compiling per-item rules {#accessing-nested-array-data}

`Rule::for_each` returns `NestedRules`. The callback runs when the validator is created, before any rules are evaluated, and receives the current value and expanded attribute. Return `Vec<Rule>` for the current value or a `RuleSet` whose fields are relative to it. Replacing all data or rules recompiles callbacks; repeated validation does not rerun them.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleSet},
};
use serde_json::Value;

fn store_each(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("companies", [Rule::array()])?
            .field("companies.*.id", [Rule::for_each(|_value, _attribute| {
                Ok(vec![Rule::required(), Rule::integer(), Rule::min(1)])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_bulk(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("items", [Rule::array()])?
            .field("items.*.bulk", [Rule::sometimes(), Rule::parse("boolean:strict")?])?
            .field("items.*.quantity", [Rule::for_each_with(|_value, _attribute, _flat, item| {
                let bulk = item.and_then(|item| item.get("bulk")).and_then(Value::as_bool) == Some(true);
                Ok(vec![Rule::required(), Rule::integer(), Rule::min(if bulk { 10 } else { 1 })])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_nested(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("items", [Rule::array()])?
            .field("items.*", [Rule::for_each(|_value, _attribute| {
                RuleSet::parse([("id", "required|integer"), ("tag", "sometimes|string")])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

Use `Rule::for_each_with` or `NestedRules::new` for all four arguments: value, attribute, gathered flat data and the parent context. The flat map uses canonical escaped paths so literal dots and nested paths remain distinct. `contracts::validation::CompilableRules` and `Rule::compile` are available for custom compilers. Database rules inside the returned list use the existing factory and presence verifier. For file-dependent compilation, use `Rule::for_each_context` or `NestedRules::with_context`: `NestedRuleContext::file()` reads the original typed file, `data` holds the original input, and `flattened` holds the current gathered map. Its `attribute` is a canonical escaped path. `CompilableRules::compile_context` exposes the same context to custom compilers.

Compiled fields retain wildcard message lookup, error positions, Precognition selection and validated-field filtering. Existing infallible `set_data` / `set_rules` setters retain compilation errors; the next `get_rules` or validation returns the original error kind. Corrected data or rules clears the error. Empty typed maps remain JSON objects; no PHP array/object ambiguity is introduced into existing response contracts.

## Array Error Indexes and Positions {#error-message-indexes-and-positions}

`:index` starts at zero, `:position` at one, and `:ordinal-position` renders an ordinal such as `2nd`. Use `:second-index`, `:second-position`, `:second-ordinal-position` and corresponding third through tenth forms for deeper numeric path segments; `other` refers to the eleventh numeric segment. Paths without that level leave its placeholder unchanged. `:input` uses the display value for scalar or null input, including configured value labels; arrays remain unreplaced. Ordinals reuse number formatting with its default English locale, independently of the validation message language.

```rust
use std::collections::BTreeMap;
use openrust::{http::{HttpError, HttpFuture, Request, Response, StatusCode}, validation::RuleSet};
fn store_photos(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("photos.*.description", "required|string")])?;
        let messages = BTreeMap::from([("photos.*.description.required".into(), "Please describe photo #:position (:ordinal-position), input=:input.".into())]);
        let data = request.validate_with(rules, messages, BTreeMap::new()).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

## Email Validation Modes {#email-validation-modes}

`RuleBuilder` preserves the existing `Rule::email()` return type while adding the fluent methods. `Email::new()` provides the typed builder, including `strict`, `when`, `unless`, `when_else` and additional `rules`. Additional checks use the original factory, including its resolver and current extension registrations, to create a nested validator with the original typed data, messages and attributes; custom DataAware/ValidatorAware rules receive that nested validator.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Rule, RuleBuilder, RuleSet, ValidationResult, rules::Email},
};
fn store_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("email", [Rule::required(), Rule::email()
            .rfc_compliant(false).validate_mx_record().prevent_spoofing()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_native_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("email", [Email::new().with_native_validation(true).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_custom_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let email = Email::new().rfc_compliant(false)
            .rules([Rule::not_in(["blocked@example.com"]).into()]);
        let rules = RuleSet::new().field("email", [email.into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn configure_email_tests() -> ValidationResult<()> {
    Validator::fake_dns_lookups(true)
}
```

In tests, call `Validator::fake_dns_lookups(true)` inside the application scope, or configure the application’s `Factory::fake_dns_lookups(true)`. Pass `false` to restore real lookups. Already-created validators observe their application’s factory switch, while other applications stay independent. The instance method remains an explicit per-validator override. Rust requires the boolean argument. DNS faking preserves the other selected checks and reserved-domain handling; use a host such as `example.com` instead of `.test` for a successful fake.

Factory clones share registrations and the DNS test policy. Create a new factory with `Factory::default` or `Factory::new` when independent registration state is required.

## Language file messages and labels {#language-file-messages}

Create or override keys in `lang/en/validation.json`. Language-file `custom` wildcards can span nested paths; inline messages and attribute-name wildcards match one path segment. Size-specific custom messages select `numeric`, `array`, `file` or `string` using the declared rules. Exact entries take priority. Labels are looked up in the current language’s complete attributes group before group-level fallback. Unlabelled wildcard fields keep their raw path; ordinary field names are converted from snake/camel case to words.

```json
{
  "custom": {
    "photos.*.description": {
      "min": {
        "string": "Photo :position: :attribute needs :min characters."
      }
    }
  },
  "attributes": {
    "photos.*.description": "description"
  }
}
```

## Password policies {#password-policies}

Register the provider in `bootstrap/providers.rs`. `Password::defaults()` reads the application policy; `set_defaults` registers its callback. Rust separates the zero-argument getter and callback setter instead of overloading one dynamic method. Without an application context, the default requires eight characters. `required()` and `sometimes()` use the configured policy, while `min(n)` starts a fresh explicit policy. Policies already constructed keep their values when defaults change.

```rust
use openrust::{
    foundation::Application,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::{ProviderResult, ServiceProvider},
    validation::{Rule, RuleSet, rules::Password},
};

struct PasswordServiceProvider;
impl ServiceProvider for PasswordServiceProvider {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            Password::set_defaults(|| Password::min(12).mixed_case().numbers())?;
            Ok(())
        })
    }
}

fn store_password(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Password::defaults()?.symbols().rules([Rule::max(64)]);
        request.validate(RuleSet::new().field("password", [rule.into()])?).await?;
        Ok(Response::empty(StatusCode::CREATED))
    })
}
```

### Declaring a password policy {#native-password-policy}

Register a typed `PasswordRule` with `with_services` to set the default for `#[validate(password)]` and `Rule::password()`. The default is at least eight characters. Per-field options set a separate policy. Use `current_password` to check the current authenticated user's password.

Use `hash::Password` for a password field. It reads a string, redacts its debug output and can be passed directly to the hash facade. Typed validation accepts at most 72 UTF-8 bytes. For old input, password and confirmation values are omitted after typed request validation or parsing, including values under submitted aliases and nested collection keys.

When a custom JSON deserializer first buffers input in a separate `serde_json::Value`, keep the DTO field typed as `hash::Password`. `Request::json` can then apply the byte limit to the submitted alias and redact both it and its confirmation in request diagnostics.

For nested lists, declare the password on the item type. Even if a custom deserializer rejects `rows.0.mode` before reading `rows.0.passcode`, the declaration lets the request hide `passcode` and `passcode_confirmation` under their submitted names.

A nested input can use `BTreeMap<u32, MemberInput>` without deriving `Serialize` on `MemberInput`. Submit the key as `"7"` in a JSON object or use `teams[7][label]` in a form. Keep string keys when leading zeros are significant.

For nested records keyed by UUID, use `HashMap<uuid::Uuid, MemberInput>`. For numbered slots that must start above zero, use `IndexMap<std::num::NonZeroU32, MemberInput>`. An invalid UUID or a zero slot fails decoding.

In a query map with `u32` keys, `rows[7]` and `rows[07]` refer to the same key. Submitting both returns HTTP 400 for a required map. An optional map falls back to `None` without dropping other valid parameters.

For `BTreeSet<u32>`, `each` reports errors at the submitted positions. With `each(min_value(1))`, submitting `[9, 0, 0]` reports both `options.1` and `options.2`, even though the set stores only one zero.

A `BTreeSet<Member>` can validate nested input fields without deriving `Serialize` on `Member`. If two invalid entries become equal after conversion, errors still use both submitted positions and aliases, such as `members.1.title` and `members.2.title`.

If `IndexSet<Contact>` compares contacts by ID only, validation checks the retained contact at each matching input position. For example, submitting two names for one ID checks the first name at both positions. Use `Vec<Contact>` to validate each name independently.

When a list uses `#[validate(confirmed)]`, the comparison uses decoded fields. For example, `members[0][legacy]` can match `members_confirmation[0][credential]` when `legacy` is an alias for `credential`. If the field is a `Password`, old input omits both values but keeps ordinary fields such as `label`.

For `confirmed` inside a set, send a confirmation with every entry, even duplicates. If `token` is an alias for `code`, submit `rows[5][token]` with `rows[5][code_confirmation]`. The error key uses the submitted alias.

To compare `members.*.code` with another field in the same entry, use `confirmed:members.*.repeat`. The wildcard selects the same submitted position even when the set removes duplicates. The confirmation field `repeat` need not be part of the DTO.

With `Vec<IndexSet<String>>`, `confirmed` compares groups in list order but ignores the order of members within each group. Reordering the groups or changing a member fails confirmation.

For a nested `#[openrust::input]` field, `confirmed` decodes the confirmation as the same input type. Its field aliases, custom deserializers and text transformations apply before comparison. The nested type does not need to derive `Serialize`.

Nested sets retain the submitted keys at each level. An error on `groups[3][contacts][5][name]` appears as `groups.3.contacts.5.name`, even when the collection removes duplicate contacts.

For string sets, `each` checks transformed text at each submitted position. With `#[transform(uppercase)]`, `ß` becomes `SS` before the length check. Invalid entries still produce separate errors even if the transformation makes them identical.

Use only one spelling of each UUID in a typed map. If two keys differ only in letter case but decode to the same UUID, request validation reports an error on the map itself.

When a fieldless enum is missing or invalid, `Valid<T>` can temporarily use its first variant to discover dynamic password rules. The request still fails validation. The original input is not replaced. Declare secrets with `hash::Password` or a static password rule when they must remain hidden even if a custom decoder prevents recovery.

If the deserializer converts that separate value to a plain `String`, mark the DTO field with `#[validate(password)]` to redact it and its confirmation in request diagnostics. `Request::json` does not run validation rules. A `String` does not inherit the 72-byte limit of `hash::Password`.

When typed decoding fails, the framework can reconstruct a temporary value using placeholders for failed fields. If it can build that value, it calls `ValidatesRequest::fluent_rules` to discover password paths, including aliases and confirmation fields. The original input still fails decoding and uses the declared rules. The hook's validation rules and errors do not override that failure. Declare sensitive fields with `hash::Password` or a static password rule when redaction must apply even to inputs that cannot be reconstructed.

Password rules resolved by the request validator also protect their submitted values when old input is flashed. Their confirmation fields and declared aliases are omitted, including when the validator stops on an earlier field.

```rust
use openrust::{
    foundation::configuration::ApplicationBuilder,
    hash::Password,
    validation::PasswordRule,
};

fn register_password_policy(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_services(|app| {
        app.instance(PasswordRule::min(12).letters().mixed_case().numbers());
    })
}

#[openrust::input]
#[validate(anyone)]
struct ResetPassword {
    #[validate(required, password(min = 12, symbols), confirmed)]
    password: Password,
}
```

Use `letters`, `mixed_case`, `numbers`, `symbols`, `max`, `when`, `unless` and `when_else` to compose a policy. `rules` replaces the previous additional rule list. Base and additional checks use the original validator factory, including custom messages and aware rules; complexity checks still inspect the original password. The policy is iterable as its base/additional rules; complexity and breach checks belong to the policy itself. `applied_rules()` returns typed settings, and `to_password_rules_string()` builds an HTML `passwordrules` attribute.

Add `.uncompromised(0)` to reject any known occurrence, or pass a higher threshold to allow that many occurrences. The default verifier sends only the first five uppercase SHA-1 characters to the breach range API with padding enabled. Basic failures do not query it. As in the fixed mechanism, connection exceptions are reported and an unavailable service or unsuccessful response permits the password; this check supplements the local policy. The default timeout is 30 seconds. Override the `UncompromisedVerifier` contract for another source; standalone factories can use `set_uncompromised_verifier`. Trait arguments are an explicit value and signed threshold, not a dynamic data array. Application-local defaults and bindings isolate concurrent applications; they do not use process-global mutable state.

## Direct validation and manual error redirects {#direct-validator-entries}

`Validator::validate` creates and runs the configured application validator. Use `validate_with` for custom messages and labels; `Factory::validate` accepts all four explicit arguments. The concrete validator’s `passes().await` reruns validation and returns the opposite of `fails()`.

```rust
use openrust::{
    contracts::validation::Validator as _,
    foundation::http::FormRequest,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Redirect, Validator},
    validation::{AfterValidation, AfterValidationRule, Data, RuleSet, ValidationResult},
};

fn validate_article(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Validator::validate(
            Data::from_request(request).await?,
            RuleSet::parse([("title", "required|string|min:3")])?,
        ).await?;
        Response::json(StatusCode::CREATED, data)
    })
}

fn save_form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut validator = Validator::make(
            Data::from_request(request).await?,
            RuleSet::parse([("title", "required|string|min:3")])?,
        )?;
        if !validator.passes().await? {
            return Ok(Redirect::to("/edit", Default::default())?
                .with_errors(request, &validator, "article")?
                .with_input(request, None).await?.into());
        }
        Response::json(StatusCode::CREATED, validator.validated()?)
    })
}

struct CheckTitle;
impl AfterValidationRule for CheckTitle {
    fn after(&self, validator: &mut openrust::validation::Validator) -> ValidationResult<()> {
        if validator.get_value("title")?.and_then(|value| value.as_str()) == Some("blocked") {
            validator.errors_mut().add("title", "Title is blocked.");
        }
        Ok(())
    }
}

struct StoreArticle;
impl FormRequest for StoreArticle {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }
    fn after(&self) -> Vec<AfterValidation> {
        vec![CheckTitle.into_callback()]
    }
}
fn validate_form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = StoreArticle.validate_resolved(request).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

`with_errors` accepts a validator, a `MessageProvider`, a message bag, or message arrays such as `[("title", "Invalid title.")]`. Existing bags are borrowed until session storage; the adapter does not clone them first. Specify the error bag and request explicitly. `after_many` adds a list of boxed callbacks; `after_rule` and `after_rules` register services implementing `AfterValidationRule`. In a Form Request, `into_callback()` converts that service into the existing callback type while preserving its place in the list. These methods adapt dynamic callable forms without changing callback order or the validation pipeline.

## Conditional rules for several fields {#conditional-multiple-fields}

`sometimes` accepts one field, an array, a vector, or a borrowed slice of fields. It keeps field order, repeated fields, and each wildcard item’s callback context. Conditions read the original data before validation, so this example reuses the scalar comparison bridge to preserve numeric-string and boolean behavior. Rust callbacks receive `&Data` and `Option<&Value>` instead of a dynamic Fluent object. Single-field borrowing does not allocate a new string.

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::{facades::Validator, php_integer_less_than_value, php_loose_string_value_equal},
    validation::{Data, Rule, RuleSet},
};

pub fn store_collector(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut validator = Validator::make(
            Data::from_request(request).await?,
            RuleSet::parse([("games", "required|integer|min:0")])?,
        )?;
        validator.sometimes(["reason", "cost"], vec![Rule::required()], |input, _| {
            let games = &input.as_value()["games"];
            php_integer_less_than_value(100, games) || php_loose_string_value_equal("100", games)
        })?;
        Response::json(StatusCode::CREATED, validator.validate_request(request).await?)
    })
}
```

Inline messages search attribute/rule, rule, and attribute in that order, retaining the native `BTreeMap` order within each tier. A wildcard can win before a later exact entry in that tier. Avoid overlapping entries when order should not decide the message. Inline wildcards match one segment, including wildcard rule names; language-file custom messages use their separate cross-path lookup. A false `sometimes` condition still records the parsed wildcard’s primary name, as required for later error labels.

## Displaying errors and repopulating a form {#displaying-errors-and-old-input}

The `web` middleware shares a request-local `$errors` object, including when there are no errors. Use the default bag’s `any`, `all`, `first`, `get` and `has` methods, or select a named bag. `@error` reads the first matching message and supports wildcard fields; `$message` is local to the directive.

```blade
@if ($errors->any())
    <ul>
        @foreach ($errors->all() as $error)
            <li>{{ $error }}</li>
        @endforeach
    </ul>
@endif

<input name="title" value="{{ old('title', 'Untitled') }}">
@error('title')
    <p>{{ $message }}</p>
@enderror

@error('title', 'login')
    <p>{{ $message }}</p>
@enderror
<p>{{ $errors->login->first('title') }}</p>
```

`old(key, default)` and `request()->old(key, default)` read the existing session flash through the HTTP rendering bridge. A missing key uses the default; a stored `null` remains null. Render with a returned view or `Response::view` so the actual request is available. Escaped echoes protect both error text and old values. The next request ages out the flash normally; cached templates receive the current request’s errors and old input.


## Form Request redirect targets {#form-request-redirect-targets}

Override `redirect_to()` for a URL, or `redirect_route()` for a named route. An explicit URL takes priority and is generated through the current request’s URL generator; the named route is resolved only after a validation failure. This corresponds to the URL and named-route attributes using native trait methods. Register the `dashboard` route before accepting requests; an unknown name propagates its URL-generation error instead of silently falling back. JSON failures still return 422 when the target resolves; successful validation does not resolve the target.

```rust
use openrust::{
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, Response, StatusCode},
    validation::{RuleSet, ValidationResult},
};

#[derive(Default)]
pub struct StorePostRequest;

impl FormRequest for StorePostRequest {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }

    fn redirect_route(&self) -> Option<&str> {
        Some("dashboard")
    }

    fn error_bag(&self) -> &str {
        "post"
    }
}

pub async fn store_post(_: ValidatedFormRequest<StorePostRequest>) -> Result<Response, HttpError> {
    Ok(Response::empty(StatusCode::CREATED))
}
```
