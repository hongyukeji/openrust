# Email Verification

## Deriving email verification {#deriving-email-verification}

Derive `MustVerifyEmail` on a concrete user type. By convention it reads `email` and `email_verified_at`. Use `#[auth(email)]` or `#[auth(email_verified_at)]` for different field names. The state may be a boolean or an optional timestamp, civil datetime or zoned datetime.

```rust
use openrust::{
    auth::{Authenticatable, MustVerifyEmail, RememberToken},
    hash::PasswordHash,
    time::Timestamp,
};

#[derive(Clone, Authenticatable, MustVerifyEmail)]
pub struct Member {
    pub id: u64,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    pub password: Option<PasswordHash>,
    pub remember_token: Option<RememberToken>,
}
```

Attach `RequireVerifiedEmail` to a route to check the derived state. A signed-in user who still needs verification goes to the marked prompt for an HTML request. Requests expecting JSON and applications without a marked prompt receive 403. Guests receive the normal unauthenticated response.

## Typed verification links {#typed-verification-links}

For a signed-in user, duplicate `signature` or `expires` parameters cause a 403 response before the provider writes the verification status. Keep the original signed query string when forwarding the link.

`EmailVerification<U>` uses `auth::id_string(&user.auth_id())` to generate and check the user ID in the link. Strings keep their original text; other IDs use their JSON representation. Resend verification links if a custom user's legacy identifier differs from this value.

Add `EmailVerification<Member>` to handlers in the `web` group. Register the send handler as a throttled POST and the marked handler as a GET with `{id}` and `{hash}`. Implement `From<&Member> for Address` to specify the recipient.

A typed session user that derives `MustVerifyEmail` needs a registered `verify_email` page before HTTP starts. Mark either verification page only when the typed provider has a verifying user. Independent Artisan commands remain available while you finish wiring the pages.

```rust
use openrust::{
    auth::{EmailVerification, guard::Auth, page},
    http::{HttpError, Response},
    mail::Address,
};

use crate::app::models::Member;

impl From<&Member> for Address {
    fn from(member: &Member) -> Self {
        member.email.as_str().into()
    }
}

pub async fn send_verification(
    auth: Auth<Member>,
    verification: EmailVerification<Member>,
) -> Result<Response, HttpError> {
    let member = auth.user().await?.ok_or(HttpError::Unauthenticated)?;
    verification.send_link(&member).await?;
    Ok(Response::no_content())
}

#[page(verify_email)]
pub async fn verify_email(
    verification: EmailVerification<Member>,
) -> Result<Response, HttpError> {
    verification.verify().await?;
    Ok(Response::no_content())
}
```

`url(&member)` generates an absolute signed link valid for 60 minutes. `send_link(&member)` queues a `VerificationEmail` through the default queue and skips users who have already verified their address. The verification handler checks the signature itself. An unsigned, altered or expired link returns 403. A link for a different identity or an old address raises `InvalidVerificationLink` with 403. Guests receive the normal unauthenticated response.

Implement `UserProvider::mark_email_as_verified` on your typed session provider. Match the user ID, exact current email and unverified state in the write. The handler reloads the persisted user and returns it. Opening a valid link again leaves the verification state unchanged. This typed path uses the provider directly. The legacy workflow below dispatches `Verified`.

### Customizing the verification email view {#typed-verification-email-view}

The typed `VerificationEmail` renders `auth::verify-email` using the mail components. Create `resources/views/vendor/auth/verify-email.blade.html` to customize both the HTML and plain-text versions. The view receives `$url` and `$minutes`.

```blade
<x-mail::message>
Custom verification, {{ $minutes }} minutes.

<x-mail::button :url="$url">Confirm email</x-mail::button>
</x-mail::message>
```

## Verification routing

Expose `contracts::auth::MustVerifyEmail` through the authenticatable user to use the existing notification listener. Dispatching `Registered` sends a verification notification to an unverified user who exposes that capability.

Mark the prompt handler with `#[auth::page(verification_notice)]` and the signed-link handler with `#[auth::page(verify_email)]`. Register a GET route for each, with `{id}` and `{hash}` on the signed route, and apply both `auth` and `signed` to that route. The named routes `verification.notice` and `verification.verify` are available for applications without marks. In the link handler, load a mutable model for the authenticated account and call `fulfill`.

```rust
use openrust::{
    contracts::auth::MustVerifyEmail,
    foundation::auth::EmailVerificationRequest,
    http::{HttpError, Request},
};

pub async fn verify(
    request: &mut Request,
    user: &mut dyn MustVerifyEmail,
) -> Result<(), HttpError> {
    EmailVerificationRequest::fulfill(request, user).await
}
```

The verification request checks the authenticated user and the current email digest. A new verification stores the timestamp and dispatches `Verified`. Reusing a valid link leaves the timestamp and event count unchanged. Verification links expire after `auth.verification.expire` minutes, defaulting to 60.

<span id="verification-after-email-change"></span>

A verification link applies to the exact current email address, including case. When an application changes the address, clear `email_verified_at` in the same database update and send a new link. Persist verification with a conditional update for the current address and an unset verification timestamp. Use `where_exact_text` to match the address independently of the database collation. Concurrent requests dispatch `Verified` only for the request that writes the timestamp.

The default `User` delegates its conditional update to `openrust::auth::email_verification::set_verification`, passing the model and its email, verification timestamp and update timestamp column names. The helper uses the model connection and table, matches the primary key and exact email, and updates in-memory attributes only after a successful write. It returns `false` for an already-matching state or a stale email and propagates database errors. For declared models, verification runs the update hooks and dispatches `Updated` only after a successful write. Revoking verification still bypasses model events. `EmailVerificationRequest::fulfill` remains responsible for dispatching `Verified`.

If an update hook changes the email address or clears the verification timestamp, verification returns `false` without writing any of the changes.

<span id="default-email-verification-mail"></span>

The default verification email uses a localized action button and includes the temporary signed URL in its plain-text version.

### Custom verification emails {#custom-verification-email}

In your service provider’s boot method, register `VerifyEmail::to_mail_using` to replace the email. The callback receives the user and the generated link. Use `VerifyEmail::create_url_using` to supply a different link before rendering the email. If the destination route uses signed middleware, generate an appropriately signed URL.

```rust
use openrust::{
    auth::{AuthResult, notifications::VerifyEmail},
    notifications::messages::{MailDelivery, MailMessage},
};

fn customize_verification_mail() -> AuthResult<()> {
    VerifyEmail::to_mail_using(|_, url| {
        Ok(MailDelivery::Message(Box::new(
            MailMessage::new()
                .subject("Confirm your email")
                .action("Verify email", url),
        )))
    })
}
```

## Resending and protecting routes

Register `verification.send` for the resend endpoint. Apply `auth` and `throttle:6,1`, then call `send_email_verification_notification` for an unverified user.

Apply `verified` to require verification. An unverified user receives the marked prompt for an HTML request and a 403 for a JSON request. The middleware remembers the address of a GET request when a session is available. You can override the prompt with `verified:your.route`.
