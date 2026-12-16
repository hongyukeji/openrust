# Precognition

Precognition runs a form request's authorization and validation before a user submits the form. Successful validation returns an empty `204` response with `Precognition-Success: true`; invalid JSON requests return `422` with the usual `message` and `errors` fields.

## Enabling Precognition

Apply the built-in `precognitive` middleware to the routes you want to validate. Use an injected `ValidatedFormRequest` or `ControllerDispatcher::with_form_request` so validation runs before the controller action.

```rust
use openrust::{
    foundation::http::ValidatedFormRequest,
    http::{HttpError, Response, StatusCode},
    routing::{RouteGroup, RoutingError},
    support::facades::Route,
};

async fn store(form: ValidatedFormRequest<StoreUser>) -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, form.validated().all())
}

fn routes() -> Result<(), RoutingError> {
    Route::group(RouteGroup::new().middleware_name("precognitive"), |router| {
        router.post("/users", store);
        Ok(())
    })
}
```

`StoreUser` implements [FormRequest](../the-basics/validation.md). A request becomes precognitive only when the middleware confirms the exact header `Precognition: true`. `Request::is_attempting_precognition()` checks the header; `Request::is_precognitive()` checks the server's confirmation. Sending the header to a route without the middleware leaves ordinary execution and Session persistence intact.

## Selecting validation rules

Send `Precognition-Validate-Only: name,email` to validate selected fields. Wildcards select expanded attributes: `users.*.email` matches `users.0.email`, while `users.*` does not match the extra `.email` segment. Comma-separated names are not trimmed. An empty header selects no rules. Without the header, all rules run.

The middleware adds `Precognition: true` to attempted requests and appends `Precognition` to `Vary` for every response, including ordinary requests and validation or authorization failures. Middleware that returns an early response keeps its original status; it does not become a successful validation response.

## Partial validation for typed input {#typed-partial-validation}

On a route using `Valid<T>` or `ValidRequest<T>` or `BorrowedValidRequest<'_, T>`, the field selector uses the declared serialized names. Selected fields run their JSON or form decoders and declared validation rules. Decode errors use the submitted names, including Serde aliases. Select a collection field to check its shape or use a wildcard to select its individual elements.

```rust
use openrust::{routing::RoutingError, support::facades::Route, validation::Valid};

#[openrust::input]
#[validate(anyone)]
struct UpdateDevice {
    #[serde(alias = "legacyId", deserialize_with = "decode_hex")]
    #[validate(invalid = "Enter a hexadecimal device ID.")]
    device_id: u32,
    label: String,
}

fn decode_hex<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    let text = <String as serde::Deserialize>::deserialize(input)?;
    u32::from_str_radix(&text, 16).map_err(serde::de::Error::custom)
}

fn register() -> Result<(), RoutingError> {
    Route::post("/devices", update_device)?.middleware_name("precognitive")?;
    Ok(())
}

async fn update_device(Valid(device): Valid<UpdateDevice>) -> String {
    format!("{}:{}", device.device_id, device.label)
}
```

Send `Precognition: true` and `Precognition-Validate-Only: device_id` with `{"legacyId":"ff"}` to get 204 without submitting `label`. An invalid code returns 422 under `legacyId`. Partial validation does not construct the complete input, invoke its dynamic rules, or run the action.

## Request lifecycle and side effects

Middleware, controller construction, form construction, input preparation and authorization still run. A successful injected form request stops before the action executes. With `Precognition-Validate-Only`, the success hook also stops before `passed_validation`; without that header, `passed_validation` runs before dispatch stops. Keep these hooks and dependency factories free of unintended writes.

Confirmed requests start and read the normal Session and return its cookie, but skip saving it and updating the previous URL. This preserves flash data and prevents ordinary middleware Session changes from being persisted. Precognition does not roll back writes made by middleware, dependency constructors, custom validation rules, external services or explicit Session operations.

## Files and dynamic rules

The server validates uploaded files using the normal [file rules](../the-basics/validation.md). Frontend helpers omit files by default. Call `validateFiles()` when live validation should upload them. A required file omitted by the client still fails `required` unless you adjust the rules.

Override `FormRequest::validation_rules(&self, request: &Request)` to select rules based on `request.is_precognitive()`. Its default delegates to `rules()`. For example, require a password or file only for the final submission while keeping type and size checks on files that are sent.

## JavaScript helper

Use version `2.1.1` of the JavaScript client shown below to validate a form before submission.

```js
import { client } from 'openrust-precognition-client';

await client.post('/api/users', { name: 'Ada' }, {
    only: ['name'],
    onPrecognitionSuccess: () => { /* valid */ },
    onValidationError: response => { console.log(response.data.errors); },
});

await client.post('/api/users', values, { precognitive: false });
```

The final submission executes the action normally. For Web routes, keep Session and CSRF protection enabled and provide the normal CSRF cookie or token. API routes retain their existing authentication and authorization requirements. See [middleware](../the-basics/middleware.md) and [validation](../the-basics/validation.md).
