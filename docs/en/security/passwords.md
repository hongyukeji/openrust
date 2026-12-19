# Password Reset

Inject `openrust::auth::Passwords<User>` into the handler. The user type must match the `web` session guard. The default Eloquent provider reads from the primary database for resets. A custom typed provider that uses a different login field must implement `find_by_email`.

Mark the GET page containing `{token}` with `#[auth::page(reset_password)]` for `send_reset_link(email)`. The skeleton implements `From<&User>` for `openrust::mail::Address`. For custom delivery, use `send_reset_link_with(email, send)` without a page or address conversion.

The default cache must support locks. Unknown addresses and repeat requests within 60 seconds return success without delivery. `validate(email, token)` does not consume the link. `reset(email, token, &password)` consumes it before writing the password. With a session, cleanup of other sessions is scheduled after save.

On session drivers that support cleanup, only other sessions matching the user and the previous credential fingerprint are removed. Sessions with another signed-in guard or no fingerprint are left intact. Cleanup alone does not guarantee revocation on every driver.

`openrust::auth::ResetPasswordEmail` carries the reset URL and token. Its default mail view displays a 60-minute lifetime. Override it in `resources/views/vendor/auth/reset-password.blade.html` using `$url` and `$minutes`. Sending this message alone does not issue or validate a token.

## Requesting the password reset link

Register the routes that accept reset requests and render the reset form. Mark the form handler with `#[auth::page(reset_password)]` and give its route a `{token}` parameter. The link includes the email address in the query string. An application without a marked handler can use the named `password.reset` route. The broker looks up the user through its configured provider. The user exposes `CanResetPassword` through `Authenticatable`.

A reset lookup with a single email credential calls `UserProvider::find_by_email`. A typed provider whose users sign in by email can use the default implementation. Providers that sign in by username implement their own email lookup. On a derived Eloquent user, name the field `email` or mark it with `#[auth(email)]`. Multi-field credential lookups keep all their filters.

```rust
use openrust::{
    auth::{AuthResult, Credentials, passwords::PasswordResetStatus},
    database::Value,
    support::facades::Password,
};

pub async fn request_reset(email: &str) -> AuthResult<PasswordResetStatus> {
    let credentials = Credentials::new([("email", Value::from(email))], "");
    Password::send_reset_link(&credentials, None).await
}
```

The default user sends the link through `ResetPassword`. Pass a callback as the second argument of `send_reset_link` to customize delivery. Convert the returned status with `as_str()` to translate it. The broker uses the configured response time floor for link requests and unsuccessful resets.

<span id="default-password-reset-email"></span>

The default reset email includes a localized action button, a plain-text link, and an expiry notice. The notice uses the default broker selected by `auth.defaults.passwords` and its `auth.passwords.<broker>.expire` value in minutes.

### Custom reset emails {#custom-reset-email}

In your service provider’s boot method, register `ResetPassword::create_url_using` to customize the link or `ResetPassword::to_mail_using` to replace the email. Both receive the user and reset token. A custom email callback builds its own link. The default user sends through `send_to`, which supplies the user to the callbacks.

```rust
use openrust::{
    auth::{AuthResult, notifications::ResetPassword},
    notifications::messages::{MailDelivery, MailMessage},
};

fn customize_reset_mail() -> AuthResult<()> {
    ResetPassword::to_mail_using(|user, token| {
        let url = ResetPassword::new(token).url(user.get_email_for_password_reset())?;
        Ok(MailDelivery::Message(Box::new(
            MailMessage::new()
                .subject("Reset your account password")
                .action("Change password", url),
        )))
    })
}
```

## Resetting the password

Validate the password and confirmation in the application. Pass the lookup credentials, token, new password and persistence callback to `Password::reset`. The callback hashes and saves the password, rotates the remember token, and may dispatch `PasswordReset`. Return success after the write succeeds.

The repository reserves the token before the callback so concurrent requests cannot reuse it. A successful callback removes the reservation. An error releases it unless a newer token has replaced it. An interrupted callback can leave a reservation until expiry or a new link request.

## Token storage

Database tokens match the exact address returned by `CanResetPassword::get_email_for_password_reset`. If your application treats addresses as case-insensitive, have the user provider return the canonical stored address. If the unique index considers two different addresses equal, the repository refuses to overwrite the existing token.

Choose a broker with `Password::broker(Some("users"))` or configure `auth.defaults.passwords`. The default database table is `password_reset_tokens`. The broker uses `expire` in minutes and `throttle` in seconds. Select the `cache` driver and a shared store for cache-backed tokens across instances. Run `./artisan auth:clear-resets` to clear expired database tokens, optionally passing a broker name.

If an independent, authorized flow changes a password on the same database, call `openrust::auth::passwords::DatabaseTokenRepository::revoke_pending(&mut tx, "password_reset_tokens", email).await?` inside the password transaction. Pass the configured table and the canonical reset address. It returns `true` when no token exists or the pending token was deleted. On `false` or an error, roll back the entire change. A claimed token belongs to a reset already in progress. Do not use this helper in the broker’s own callback or for cache tokens.
