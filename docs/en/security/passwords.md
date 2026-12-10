# Password Reset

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

Choose a broker with `Password::broker(Some("users"))` or configure `auth.defaults.passwords`. The default database table is `password_reset_tokens`. The broker uses `expire` in minutes and `throttle` in seconds. Select the `cache` driver and a shared store for cache-backed tokens across instances. Run `./artisan auth:clear-resets` to clear expired database tokens, optionally passing a broker name.
