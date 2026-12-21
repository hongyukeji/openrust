# Admin Dashboard and API

`vendor/openrust-admin` contains the dashboard at `/admin`, the Rust resource framework, migrations and the management API. The application binary includes the dashboard assets in full mode. API-only mode provides the same data and authorization endpoints for a separate frontend. Both modes use the application’s `users` table, integer primary keys, and web sessions.

For local modules, combined installation and deactivation, see [Modular development](modules.md).

## Installation and access {#installation}

Run these commands from the application root. For API-only mode, replace the first line with `./artisan install:admin --api-only`. On Windows, use `artisan.bat`. Replace `42` with an existing user ID.

```sh
./artisan install:admin
cargo build --locked
./artisan migrate
./artisan admin:user 42
```

Both modes compile the framework drivers and official extensions, including settings, auditing, the inbox, Excel and resource generators. Cache, queue and storage use your application configuration. Configure connections and credentials when using external services. The host controls publication of its sign-in routes.

Admin defaults Telescope recording to off to keep diagnostic jobs out of business queues. Set `TELESCOPE_ENABLED=true`, refresh the configuration cache and restart long-running processes to record requests. Explicit application configuration takes precedence.

The Cargo package is `openrust-admin`. Import `openrust_admin` in Rust.

Restart the application and sign in with that user’s email and password. The migration creates `admin_roles`, `admin_role_users`, `admin_role_permissions`, `admin_menus`, and `admin_media`. The `admin:user` command adds the user to the built-in administrator role and grants all currently registered abilities to that shared role. Running it again after registering a resource affects every built-in administrator. Application-defined gates still apply.

If the application has no users yet, replace the last command with `./artisan admin:user --create`. Enter a name, email, and password, then confirm. By default, the password must contain at least 6 characters and fit within 72 bytes. The command creates the user and grants the role in one transaction. For an existing email, grant access by user ID.

Run `./artisan admin:user` in a terminal to enter an existing user ID and confirm the grant. For automated deployments use `./artisan admin:user 42 --no-interaction`. Omitting the ID in this mode fails.

### Disable and reinstall {#disable-reinstall}

Run `./artisan install:list` to compare the manifest with the running binary. Preview with `./artisan uninstall:admin --dry-run` for the full panel or `./artisan uninstall:admin --api-only --dry-run` for an explicit API-only installation. Blog, Forum and the full panel all need `admin-api`. Stop each dependent feature first if you want to remove the API. Disabling just `admin` keeps the API available if another feature still needs it.

Drain outstanding jobs and stop all application instances, producers, schedulers and workers before confirming `--offline`. Follow the [package instructions](../digging-deeper/packages.md) to include additional queue connections. For the full panel run `./artisan uninstall:admin --offline --no-interaction`. For API-only mode add `--api-only`. Run `cargo build --locked`, check `install:list` and restart your services. The command keeps role assignments, migration history, data and published files. Remove any obsolete public assets from your deployment separately.

To restore the panel, repeat the original installation, rebuild and run pending migrations. Existing administrators keep their assignments. Check permissions before granting any new capabilities.

### Recover an administrator password {#password-recovery}

An operator with application shell access can run `./artisan admin:reset-password 42`. Replace 42 with the user ID of an active built-in administrator. Enter the new password twice and confirm. The default is to cancel. Input is hidden. The password must meet the panel policy, fit in 72 bytes and differ from the previous one. The command rejects password arguments, pipes and non-interactive use.

Sign in again after a reset. Existing local sessions fail on their next request. The reset clears the remember token and revokes pending reset links for that email in the default table. If a reset is in progress or the account or password changes before confirmation, check its state before retrying. With activity logging enabled, look for `admin.console.password.reset`. A log failure emits a warning after the password change has committed.

Sites using host authentication such as Fortify, a custom password broker or an external identity provider should use that provider’s recovery process. This command does not revoke external tokens.

### Publish overrides {#publish-overrides}

The package includes a working UI. Publish only what you want to change. Run `./artisan vendor:publish --tag=admin-config` to create `config/admin.rs`. In `config/mod.rs` declare `mod admin;` and insert `values.insert("admin".into(), admin::load(env)?);` before returning the map. Merge an existing `admin` entry instead of replacing it. Rebuild and refresh the configuration cache.

Site branding overrides the application defaults. A personal accent color takes precedence until the user clears that preference. To change just the English title label for blog articles, put `{"articles":{"fields":{"title":"Editorial headline"}}}` in `lang/vendor/blog/en/admin.json`. The other fields keep their module translations. Other locales are unaffected.

`./artisan vendor:publish --tag=admin-lang` publishes the server-side category translations under `vendor/admin` inside the application language directory. Keep the directory under the project root. The browser's own interface translations are part of the frontend bundle.

In UI mode `admin-views` publishes the Blade shell at `resources/views/vendor/admin/app.blade.html`. Preserve its escaped variables, root element, data attributes and script. `admin-assets` copies the compiled UI to `vendor/admin` under your public directory. Files there take precedence over embedded assets. Repeating the commands preserves existing files. After an upgrade compare local changes and update the entire asset set together. API-only mode does not publish the shell or assets. If you switch to API-only mode, remove previously published public files from the deployment after checking for customizations.

## Interface language {#language}

Built-in admin screens, including roles, assignments, settings, media, notifications and the activity log, use the request language selected by the framework. These controls support all 18 bundled languages. With default language negotiation, open `/admin?locale=ar` to preview the right-to-left layout. Internal navigation preserves your explicit language choice. Admin displays resource, field, action and custom menu labels as supplied by your application. Application data and messages returned by the server may use a different language.

Resources can set `Resource::TRANSLATIONS` to a package prefix such as `blog::admin.articles`. Register the module’s language files with `load_bundled_translations_from` in the provider. Under `articles`, use `label` for the menu, `fields.title` for the title field and `options.kind.question` for an option. The menu and HTTP schema follow the request locale. An explicit menu label or a saved dictionary takes precedence. Without a translation the declared text is used. When you explicitly select a language in the dashboard URL, the built-in client passes that language to management API reads, including menus and schemas. CMS, Blog and Forum ship English and both Simplified and Traditional Chinese. Field names and submitted values stay unchanged.

## Sign in with a username, phone number or email {#login-fields}

Open a filtered panel link and sign in to return to the page if you still have access. When your session expires, the panel prompts you to sign in again. It never resubmits a failed write automatically. Refreshing the menu removes tabs you can no longer access. If your account loses panel access, reloading the page returns HTTP 403 and lets you return to the website or sign out to switch accounts.

The default users table supports email sign-in. If your application has unique `users.username` and `users.phone` text columns, add `"login_fields": ["email", "username", "phone"]` to the `admin` configuration in `config/mod.rs`, rebuild and refresh cached configuration. Enable only existing sign-in fields managed by your application. Use the phone number as stored, together with a password. The editable display name `name` is not a sign-in field.

To let built-in administrators manage login identifiers, explicitly add `"member_fields": ["username", "phone"]` to the same configuration. Only identifiers also enabled in `login_fields` are editable. Keep verified phone numbers and account recovery fields under host control. Read `data.member_fields` from `GET /roles/members`. Send these fields alongside `name` when creating or updating a member. Omit a field to preserve its value. Usernames contain 1–64 characters, starting with a Unicode letter or underscore. Subsequent characters may also include digits, dots and hyphens. Phone numbers contain 7–15 digits with an optional leading `+`. A conflict with another account’s login identifiers returns 409.

When creating a member, keep the host email and provide a sign-in method allowed by the current policy. `GET /roles/members` returns `data.initial_identifiers`. A `null` value means email suffices. For a nonempty list such as `["username","phone"]`, provide at least one listed field. An empty list means you must create the account in the host application and then assign a role. A policy change can invalidate an open form. If the server returns 422, reload the list to check the required fields.

For direct sign-in, `GET /session` lists the available identifiers in `data.login_fields`. Send `{"login":"admin","password":"…"}` to `POST /login`, or send `email` and `password` only when email sign-in is enabled. An identifier matching multiple users returns 401. All identifiers for one account share the failed password attempt limit.

**Image verification for built-in sign-in**

Enable `login_captcha` in Registration & security. The default is off. A five-digit challenge precedes password sign-in and requests to send an SMS or email code. Users can refresh the image or listen to audio. Submitting a received code requires no second image. Host-managed sign-in follows the host policy. Keep rate limits and applicable two-factor checks in place.

Read `GET /session`. When `data.login_captcha` is true, post `{}` to `POST /login/captcha` with the same session and CSRF token. Display `data.image` (PNG) and offer playback of `data.audio` (WAV). For password requests to `POST /login` or delivery requests to `POST /login/code`, send `data.id` as `captcha_id` and the five-digit string as `captcha`, keeping leading zeros. Refreshing replaces the current challenge. Each challenge lasts 120 seconds and accepts one attempt. Incorrect or expired answers return 422. Request a fresh image after a failed sign-in. Replicas need shared sessions and a shared cache supporting atomic add.

`admin` includes the [captcha-rs](https://github.com/samirdjelal/captcha-rs) renderer. For API-only builds, use `cargo build --locked --features admin-api,openrust-admin/captcha` or bind `dyn openrust_admin::security::LoginCaptcha` in the container. Its `generate()` method runs on a blocking worker thread and returns `Result<CaptchaPrompt, HttpError>`. The same module exports `CaptchaPrompt` with a server-only `answer` and Base64 data URIs for the PNG and WAV. Keep answers out of logs and media metadata.

## Sign in with Fortify {#fortify}

The dashboard compiles Fortify through `admin-api`. A fresh application uses built-in sign-in until the host registers authentication. To switch, follow the [Fortify installation guide](fortify.md), run `./artisan fortify:install`, review email verification and view settings, rebuild, migrate and restart. Verify that the host account can sign in and has dashboard access. Once the host takes over, `POST /api/admin/v1/login` returns 404.

To turn off passkeys, remove `passkeys` from `features` in `config/fortify.rs`, rebuild, refresh any configuration cache and restart the processes. The host still handles passwords and two-factor authentication. Keep the credentials, application key, user handle secret and RP ID for reactivation. While the dashboard depends on Fortify, `uninstall:fortify` reports the dependency chain.

When the host registers both `login.store` and `password.request`, guests can choose **Forgot password?** on the password form. The link follows the host route prefix. It stays hidden during a two-factor challenge and when the host does not register a recovery page, for example when Fortify views are off. Independent clients can read `data.host_methods.forgot_password` from `GET /session` instead of hard-coding a URL.

When Fortify is enabled, the dashboard uses the host application's login flow. If you have two-factor authentication enabled, enter your password and then use an authenticator code or a single-use recovery code.

For a separate frontend, start with `GET /session`. If `login` is set, post the email and password to that same-origin URL. If the response contains `data.two_factor` set to `true`, fetch the session again and post either `code` or `recovery_code` to the `challenge` URL. Set `X-CSRF-TOKEN` to the latest `csrf_token` on each submission. After a successful challenge returns 204, fetch the session again and check that `allowed` is `true` before opening the dashboard.

Enable [Fortify Passkeys](fortify.md#passkeys), run its migrations and configure the exact Admin origin and RP ID. On HTTPS or localhost, open **Change password** from the avatar menu, name the passkey, confirm your current password and follow the device prompt. Sign out and choose **Sign in with a passkey**. Registration requires the host password update and confirmation routes. The host stores the credential. Admin rechecks `allowed` after sign-in.

For independent clients, `GET /session` exposes `host_methods.passkey` to guests and `host_methods.register` to admitted users when the corresponding routes exist. Pass `options` and `submit` to the official Passkeys client. Confirm the password at `confirm` before enrollment. Send `X-OpenRust-Admin: 1` on host authentication requests for Admin activity logging. For Socialite, use `host_methods.providers` links. They require `user.socialite.providers` and the host's named `user.providers.redirect` route. The host controls callbacks, challenges and the final redirect.

The panel appears only when `GET /session` returns `host_methods.two_factor` for an authorized member. It uses the [Fortify](fortify.md) web routes with `confirmPassword` enabled. In your profile, select **Two-factor authentication** and verify your password. Set up an authenticator with the key and enter its current code. If setup is interrupted, verify your password and resume. Store the eight recovery codes offline. Closing the panel, navigating away or waiting two minutes clears the displayed values. Regenerating the codes invalidates the previous set. You can also disable the factor here.

Use the provider URL as returned, including `from_admin=1`. This marks the initiating session for auditing only. With Activitylog, a successful callback with Admin access records `admin.api.login` with action `socialite` and the redirect status. A provider identity alone grants no Admin access. For an Admin-only host, set `fortify.redirects.login` to `/admin`; this changes the destination for all host sign-ins.

If you remove a provider from `user.socialite.providers` after the redirect, a matching callback received while that provider is disabled is rejected and consumes the pending sign-in. Once you restore the provider, start again from the login page. Existing accounts and bindings are retained. Admin still checks current permissions.

## Sign in through a host OIDC provider {#oidc}

Follow [OIDC](oidc.md) to configure the provider and implement fixed host routes. For a provider called `work`, name the two GET routes `oidc.work.redirect` and `oidc.work.callback`. Set `"oidc_providers": ["work"]` in `config/admin.rs`. The callback path must match the provider’s registered `redirect` path. The host verifies the callback and looks up an existing binding by verified issuer and subject. The user still needs `admin.access` and must not be suspended.

Any value other than `null`, including an empty array, delegates authentication to the host. Missing providers do not reopen built-in password or code sign-in or local password changes. Set this option to `null` to stop delegating to OIDC. Fortify or a registered `login.store` still takes precedence over local authentication. With OIDC alone the page shows only available provider links. Keep the host’s `login.store` to offer its password flow alongside OIDC. Preserve `from_admin=1` on sign-in links. With Activitylog enabled, filter successful Admin logins by `oidc`.

Removing a provider from the Admin list hides its link. To disable the provider, also close its login and callback routes on the host. Refresh cached configuration and restart long-running processes.

## Roles and menus {#roles}

Open **User management** (`/admin/roles?tab=members`) in the role menu group. Search by name or user ID and select **Edit** to add or remove individual roles. The directory lists application users other than yourself, including users without admin roles. It shows only roles you can assign. An empty role list does not rule out other permissions.

On wide screens with organization data, search the tree on the left to find a department and see its parent path. Select a node to filter members. **All** clears this filter. Narrow screens use the assignment selector. Both layouts keep the same filter when you resize or reload. The server applies permissions and pagination.

On a phone, expand the filters to select status, role, group and any available assignment or date criteria. Collapsing the filters keeps your selections and displays the active count. Choose **Reset** to clear them. On standalone editing pages the save and return buttons stay at the bottom as you scroll.

User groups require `admin.users.manage`. Run `./artisan migrate`, then send `{"name":"Editorial","code":"editors","enabled":true}` with an optional `description` to `POST /roles/groups`. Codes accept 1–64 ASCII letters, digits, underscores or hyphens and are stored in lowercase. Use `GET /roles/groups` for counts and `PUT` or `DELETE` on `/roles/groups/{record}` to update a group or delete an empty one. List members and candidates with `GET /roles/groups/{record}/members` and `GET /roles/groups/{record}/candidates` using `search`, `page` and `per_page`. Send `{"ids":[1,2]}` to the members URL with `PUT` to add or `DELETE` to remove up to 100 distinct users atomically. Disabled groups allow removals only. Membership grants neither roles nor admin access.

Use `GET /roles/groups?member_id=2` to find a user’s groups with their full member counts. Send `{"ids":[1,2]}` to `POST /roles/groups/{record}/transfer/{destination}` to move members as a batch. The source may be disabled. The destination must be a different, enabled group. A missing source membership, an existing destination membership or a disabled destination returns 409 and rolls back the batch. Audit entries include `record`, `destination` and the successfully moved `ids`.

`GET /roles/groups?search=edit&enabled=1&member_id=2&page=1&per_page=20` combines name or code, status and member filters. `enabled` accepts `1` or `0`. Search treats `%` and `_` literally. Supply `page` or `per_page` for descending ID order and pagination `meta` (20 per page by default, maximum 100). Omit both for all matches.

When editing a group, `PUT /roles/groups/{record}` accepts an optional `original` object containing the initial `name`, `code`, `description` and `enabled`. The built-in form sends all four fields. An intervening change returns 409 and keeps the draft open. Review the latest values and reopen the form.

Keep the original snapshot when editing groups or role scopes from an independent client. If two administrators submit different changes against the same snapshot, the first save wins and the other returns 409. Fetch the current values and reconcile the changes before submitting again. With `custom:group`, opening an old link after membership removal checks the scope again. If no other rule grants access, the record disappears from lists and read, update and delete requests return 404.

In **User management**, combine group, name or ID, role and status filters. Choose **Edit** to add or remove memberships. Disabled groups remain searchable and allow removals only. Membership grants no Admin roles but can affect access through shared group policies.

Both `GET /roles/members?group_id=3` and `POST /roles/members/lookup?group_id=3` filter by group. Use `0` for users with no memberships, or omit the parameter for all visible users. `data.groups` supplies each group’s ID, name, code and enabled state. `data.items[].group_ids` includes all memberships for that user.

The generated client reads `GET /roles/members` from `data.items` and pagination from `meta`. Treat login identifiers as optional. An unassigned site user may appear by name without an email. Exact login lookup through `POST /roles/members/lookup` only returns accounts the caller may maintain. After granting or revoking a role, reload both the directory and any selected account. Use `initial_roles` when creating a member and check `member_fields` before sending extra identifiers.

The generated client includes group management and member transfers. Read the group array from `data` and check for `meta` before using pagination. Exclude the read-only `id` and `members` fields from both the update and its `original` snapshot.

With `admin.organization.manage` as well, filter by organization, department (including descendants within the same organization) or position. Expand **Assignments** in the user editor to assign or remove a position. Changes use `PUT` or `DELETE /organization/members/{user}/{department}/{position}` and can affect department-based access.

For example, `GET /roles/members?assignment=departments:5&group_id=3` combines department and group filters. Other `assignment` values include `companies:1` and `positions:7`. Each account counts once. Resolve all assignments in `data.items[].assignments` against `data.organization`. Without organization management permission, the directory returns `organization: null`, omits assignments and rejects assignment filters with 403.

Run `./artisan migrate` and declare `const OWNER_COLUMN: Option<&'static str> = Some("author_id");` on a resource to opt in. The column must be a read-only host user ID. Creation and import bind it to the current user. Built-in administrators with `admin.roles.manage` can configure ordinary roles in Data scopes. `GET /roles/scopes` returns registered resources, roles, departments and rules. Send `{"resource":"blog-articles","operation":"read","mode":"selected","departments":[3]}` to `PUT /roles/{role}/scopes`. Choose `read` or `write`. Modes are `all`, `department_tree`, `selected`, `own`, `department` (no assignments means no matches) and `inherit` (remove the rule). Pass an empty array unless using `selected`. Matching role rules are combined by union and intersected with `Resource::scope`. Without matching rules the resource’s own restrictions apply. `GET /roles/scopes/preview/{user}?resource=blog-articles&operation=read` previews permitted owners before resource restrictions and grants no access.

In Data scopes, click **Choose user to check** to search by name or ID, or enter an ID directly. `GET /roles/scopes/users?search=2&page=1` requires `admin.roles.manage` and the built-in administrator role. Results include yourself and users without Admin access, and expose only IDs and names. Selecting a user does not switch identities. Run the preview again after changing users.

In **Preview saved scope**, filter owners by organization, name or user ID. `GET /roles/scopes/preview/1?resource=blog-articles&operation=read&organization_id=3&search=Reader` lists matching owners allowed by the saved scope who hold a position in any department of organization 3. Multiple assignments count once. Omit `organization_id` to include owners without assignments. Filters affect neither saved policies nor effective record counts.

Choose **Direct department only** or pass `department_id=5` to match owners assigned directly to department 5, excluding its descendants. If you also pass `organization_id=3`, department 5 must belong to organization 3. Changing the organization clears the department selection. Filtering leaves saved policies and **Check record counts** results unchanged.

To check members of an active **Owner group**, add `group_id=7` to the preview. This requires `admin.users.manage` in addition to scope access. `GET /roles/scopes` returns `can_filter_groups` for this control. A disabled or missing group matches nobody. Add `primary=1` to require a [primary position](#organization) in the selected organization and department. A secondary assignment there does not match. Both filters narrow the saved scope without granting access.

Register custom data scopes in a `Resource` implementation with `OWNER_COLUMN`. Blog drafts and forum topics use this declaration:

```rust
const OWNER_SCOPES: &'static [openrust_admin::organization::OwnerScope] =
    &[openrust_admin::organization::SHARED_GROUP];
```

`GET /roles/scopes` lists mode keys and labels by resource under `custom`. `custom:group` matches users sharing at least one active group with the actor. No active group means no matches for this rule. Membership removals and group deactivation take effect on the next request. Groups grant no admission, roles or operation permissions. Blog and forum author isolation still applies.

Include `original` when selecting or replacing a custom scope. For example, send `{"resource":"blog-articles","operation":"read","mode":"custom:group","departments":[],"original":{"mode":"inherit","departments":[]}}` for the first assignment. Unregistered modes return 422. Removing a declaration makes the saved branch match nobody until an administrator selects a replacement using the previous snapshot.

To implement a scope, supply a unique `mode` (`custom:` plus 1–9 lowercase ASCII letters, digits or underscores), `label` and `owners` on `OwnerScope`. The callback takes the actor ID and `read` or `write`. Return a query builder selecting one column of user IDs. All registered callbacks run during query construction, so only build a subquery; do not execute reads or writes.

Choose **Check record counts** above the saved scope’s owner list or send `{"resource":"blog-articles","operation":"read"}` to `POST /roles/scopes/effective/2`. This requires a built-in administrator with `admin.roles.manage` and the resource’s `view_any` permission. The check resolves the target account through the host user provider and applies Gate, suspension, role restrictions and resource queries without switching the signed-in user. The audit records the operator, target user and resource.

`access` indicates Admin admission. `counts` reports `view_any` and `view` for `read`, or `update` and `delete` for `write`. A `null` means denied; zero means allowed with no matching records. Unsupported operations and those unavailable to the operator are omitted. Counts exclude creation, actions and additional business validation at write time.

`department_tree` expands all current assignments to their descendants within the same organization. Moving a branch or reassigning a user takes effect on the next query. No assignments means no matches. Check `department_tree` on `GET /roles/scopes` for driver support (unavailable on SQL Server). `selected` includes only explicitly selected departments. `all` overrides narrower roles in the union, while `inherit` removes only this rule. Neither bypasses resource authorization. Send `"original":{"mode":"selected","departments":[3]}` with updates (use `inherit` and an empty array for a missing rule). A changed mode or department set returns 409. Reload and review before retrying.

The built-in Website page uses the `website` group independently of custom `site` groups. After upgrading, run `./artisan admin:user 1` with the intended built-in administrator’s ID to sync permissions. `GET /settings/website` requires `admin.settings.website.view`; `PATCH` additionally requires `admin.settings.website.update`. Send the entire previous `data.values` object as `original` and changed fields as `values`. Stale updates return 409. Icons and logos accept public image paths on the same site, such as `/images/icon.png`. Reload Admin to apply the HTML `application-name` and `icon`. Hosts can read public metadata through `openrust_settings::Settings<openrust_admin::Website>`. Locale and time zone metadata do not override process configuration.

Run `./artisan migrate` before selecting or uploading a website logo, favicon, admin logo or login background. The admin logo falls back to the website logo. Picking an image previews it privately. Saving publishes it. Upload requires `admin.media.upload`; binding requires `admin.media.view` and both settings group permissions. Without `admin.media.manage_all`, you can bind only your own files.

Use `GET /media?type=image&search=logo` to retrieve images and `references`. Choose a field from `public_images` in `GET /settings/{group}` and submit the snapshot plus `values` such as `{"logo":"media:42"}`. Only PNG, JPEG and WebP are supported. Use the settings API to maintain references rather than writing to storage directly. The public URL is `/branding/42` under the API prefix; the original download still requires authentication. Deleting a referenced file returns 409. Clearing, replacing or resetting the last public reference makes the public URL return 404.

Website and Appearance support application defaults. **Discard changes** drops the draft. **Restore defaults** removes stored overrides for this page after confirmation. Reload to see the default brand and icon. Check `data.resettable` on `GET /settings/{group}`. If true, users with both view and update permissions can send `POST /settings/{group}/reset` with only `original` (the full `data.values`). Locked properties or stale snapshots return 409. Custom `SettingsPage` implementations opt in with `const RESETTABLE: bool = true;`. Only properties listed in `FIELDS` are reset.

Parameters uses each group’s existing permissions. Switch groups, search by label or key, and filter by override status. To expose defaults, declare `const PARAMETER_SCOPE: Option<&'static str> = Some("Public site details");` in `SettingsPage` to describe where the group applies. Only enable this for fields whose defaults viewers may see. Exclude credentials. `GET /settings/{group}` returns `scope`, `revision` and `parameters` with `default`, `overridden` and `locked` per field. Explicitly storing a default still counts as an override.

Send the complete `values` as `original` with the returned `revision` (including `null`). For `PATCH /settings/{group}`, also send `values` such as `{"attempts":3}`. When `RESETTABLE` is also enabled, send just `original` and `revision` to `POST /settings/ui_security/reset/attempts` to restore that field alone. Writes require view and update permissions. Reload on 409 for a lock or stale revision.

Registration & security controls the built-in login failure limit, rate-limit window and minimum length for new passwords. Sync administrator permissions after upgrading. `GET /settings/ui_security` requires `admin.settings.ui_security.view`; changes and resets also require `admin.settings.ui_security.update`. PATCH the complete `original` snapshot and `values` such as `{"password_min":16,"attempts":3,"decay_seconds":120}`. Allowed ranges are 6–32 characters (still at most 72 bytes), 2–5 failures and 60–900 seconds. Defaults are 6, 5 and 60.

In Registration & security, select any nonempty combination of username, phone number and email. All seven combinations use one sign-in field and a password. Disabling email sign-in keeps the account email. Missing or empty `admin.login_fields` defaults to email only. An explicit `["username","phone"]` no longer adds email implicitly. When upgrading, include `email` if needed.

`GET /settings/ui_security` returns `context.configured_fields`. Send `{"login_mode":"username_phone"}` as `values`, for example. Choices are `username`, `phone`, `email`, `username_phone`, `email_username`, `email_phone`, `email_username_phone`, or the default `configured` to follow deployment settings. Only methods enabled by both settings apply. Saving an empty intersection returns 422. Check that administrators have a selected identifier before their next sign-in. If deployment changes remove all selected methods, restore the configuration; email is not enabled as a fallback. When `context.host_login` is true, the host handles sign-in.

Enable Admin email in Mail & SMS and save the sender address and name. The host selects a named mailer with `ADMIN_MAILER` or `admin.mailer`. The default is `smtp`. To use SES or SESv2, enable the corresponding feature and point the setting at a [mailer configured for that transport](../digging-deeper/mail.md). Set endpoints and credentials at deployment, then refresh cached configuration and restart. The Admin channel starts disabled and takes its initial sender from `mail.from`.

`GET /settings/ui_mail` requires `admin.settings.ui_mail.view`. Saving, resetting and testing also require `admin.settings.ui_mail.update`. Use the settings protocol with `values` such as `{"enabled":true,"from_address":"team@example.test","from_name":"Editorial"}`. Send only `revision` to `POST /settings/ui_mail/send-test` to test the saved sender against your signed-in account’s email address. The limit is three requests per user per minute. A 204 means the configured service accepted the message. Check the recipient inbox for delivery. A 409 indicates a disabled channel or stale revision, 502 or 503 a delivery or configuration failure, and 429 a rate limit. Modules depending on `openrust-admin` with `settings` can send plain text with `openrust_admin::send_admin_mail(to, subject, body).await?`.

See [password requirements and sign-in methods](#login-methods) for `password_min` and `password_composition`. The built-in Guard limits attempts per account and IP, returning 429 on subsequent attempts. The route limit still applies. Password changes, signing out one device and signing out other devices share a limit of five requests per account per minute. Member creation has a separate limit of ten per minute. Fortify and host authentication, password updates and public registration retain their respective policies.

`GET /roles/members?search=10&page=1` requires `admin.users.manage`. `data.roles` lists assignable roles. `data.items` defaults to 20 users per page (`per_page` accepts 1–100, otherwise 422) with `id`, `name` and `role_ids`. Send `PUT` to `/roles/{role}/users/{user}` to grant a role or `DELETE` to revoke it. Each write checks authorization again and returns 204 on success. Once a user loses `admin.access`, even an open tab receives 403 on its next protected request.

When `data.has_created_at=true`, filter users by creation date. `GET /roles/members?created_from=2024-02-01&created_through=2024-02-29` includes both dates as stored in the database. Either bound works alone. Date filters exclude accounts without a creation timestamp. Exact identifier lookup accepts the same parameters. Missing timestamp columns, invalid dates and reversed ranges return 422.

Use `GET /roles/members?search=10` for names or numeric IDs. When `data.manage_accounts` is `true`, you can also look up an account. Send `{"login":"member@example.test"}` as JSON with the CSRF header to `POST /roles/members/lookup?status=granted`. This matches the email or an identifier in `data.member_fields` exactly, only for members you can edit. Role, status, sorting and pagination work as in the directory. The UI keeps the identifier out of the URL, so re-enter it after reloading.

Combine status and assignable role ID filters before pagination with `GET /roles/members?status=granted&role=2`. Each row includes `status`: `granted` when a role grants `admin.access`, `unassigned` when none does, or `suspended` when an access suspension overrides the roles. These values describe admin role grants. The host Gate still checks actual requests.

If `users` has a `created_at` column, the directory returns `data.has_created_at: true`. Use `sort=created_at` for oldest first or `sort=-created_at` for newest first. Missing timestamps sort last. Ties use ascending user ID. When creating accounts, `admin:user --create` and the member form set `created_at` and `updated_at` to the current database time if those columns exist.

With standard `users` sessions, built-in administrators can create members. First create a non-reserved role with `admin.access`. Check `data.manage_accounts` in the directory and choose a role ID from `data.initial_roles`. Send `name`, `email`, `password`, `password_confirmation` and an integer `role_id` to `POST /roles/members`. By default, passwords must contain at least 6 characters and fit in 72 bytes. Account creation and role assignment commit together. Success returns 201 with `data.id`; duplicate email returns 409. Send `name` to `PATCH /roles/members/{user}` to rename a member and expect 204. When the host handles login, password changes or profile updates, manage accounts through the host.

Choose **Edit** on a member. When `can_suspend` is `true`, send `PUT` to `/roles/members/{user}/suspension` to suspend admin access or `DELETE` to restore it. Both return 204. Only built-in administrators with member management permission can do this. They cannot suspend themselves or other built-in administrators. When `suspended` is `true`, direct admin login and protected requests from existing sessions return 403. Roles and site sessions remain intact. Restoring access still requires the usual permissions.

Select accounts across pages and confirm their IDs to suspend or restore admin access in bulk. Send `PUT` (suspend) or `DELETE` (restore) to `/roles/members/suspensions` with the JSON body `{"ids":[7,9]}`. Supply 1–100 distinct positive integer IDs. Both operations are idempotent and return 204. Including yourself or another built-in administrator returns 403, missing targets return 404, and invalid input returns 422. A failure leaves the entire batch unchanged. Restoring access removes suspensions without granting roles.

Grant both `admin.users.manage` and `admin.users.export` to export selected members across pages. After upgrading, run `./artisan admin:user 1` with an existing administrator ID in place of 1 to sync the built-in role. Send `{"ids":[7,9]}` and the CSRF header to `POST /roles/members/export` with up to 100 unique positive integer IDs. Including yourself or a built-in administrator returns 403. Missing targets return 404. `members.xlsx` contains only IDs, names, assignable role names separated by line breaks, and admission status.

Create a role in the dashboard. Select `admin.access` for users who need access to the dashboard and add the relevant resource permissions. Open the members drawer, search by name or user ID, and check the ID before confirming. Removing a member takes effect on the next request. Remove all members before deleting a role. Manage the built-in administrator role through the command line.

`GET /roles/{role}/candidates` returns IDs and names, excluding yourself and current members. This endpoint and `GET /roles/{role}/users` are relative to the admin API prefix. Both require `admin.users.manage` and accept `page` and `search` with the same `per_page` range and default as the member directory and `GET /organization/users`. Numeric input matches an exact ID. Other input searches names.

Menu settings control labels, order, and folder depth. Each user sees only the entries they can view. Until the application registers business resources, the dashboard shows only the built-in entries available to that user.

For membership management alone, grant `admin.access` and `admin.users.manage`. Managers can open User management or call `GET /assignable-roles` for role IDs and names. They must hold every permission in a role to assign it. The built-in administrator role is excluded. Creating, editing, and deleting roles also requires `admin.roles.manage`.

### Select group members by assignment {#group-assignments}

Open a group's member list or **Add members**. With both `admin.users.manage` and `admin.organization.manage`, you can combine a name or user ID with an organization, department (including descendants) or position. Select up to 100 people across pages. Changing filters or switching lists clears the selection. Search for an enabled destination by name or code when moving people.

Use `GET /roles/groups/{record}/members?assignment=departments:5&search=Lee` or `/roles/groups/{record}/candidates?assignment=positions:7&page=1`. `companies:1` selects an organization. Each user counts once, even with multiple assignments. An invalid selection returns 422. Without organization permission, omit `assignment`; supplying it returns 403. This filter changes the list only. Group membership never assigns a role, but can affect resources using `custom:group`.

### Release references to retired resources {#retired-scopes}

If you cannot delete an empty role because it still has scopes, open **Scopes for unregistered resources** in Data scopes. The `retired` list from `GET /roles/scopes` shows the resource, role, operation, mode and department IDs for resources without an owner scope on this node. Keep rules for temporarily disabled modules so they take effect again when enabled. Choose **Release reference** only when every node has permanently retired the resource.

Built-in administrators with `admin.roles.manage` may send `DELETE /roles/{role}/scopes/retired` with `{"resource":"old-reports","operation":"read","original":{"mode":"selected","departments":[5]}}`. Success returns 204, removes only that rule and its department links in one transaction and logs `admin.api.scopes.retired`. A role with members, a restored resource, a stale snapshot or a replay returns 409. Built-in roles are protected. If only a custom mode was retired, choose another mode under the existing resource instead.

### Manage and copy roles {#role-details}

Filter roles by name, code or type. Check the member count and description, then review granted and revoked permissions before saving. Leave the code blank for `role-{id}`. Custom codes are unique across the site, trimmed and lowercased. Use 1–64 ASCII letters, digits, hyphens or underscores. The name `administrator` and the prefix `role-` are reserved. Descriptions accept up to 500 characters. Back up custom codes and descriptions before rolling back migration `000024`, which drops both columns.

`GET /roles?kind=custom&search=review` returns matching roles. Use `kind=builtin` for built-in roles. Keep `name`, `code`, `description` and `abilities` from a result as `original`. To edit, send `PUT /roles/{role}` with the new name, permissions, code and description alongside `original`. Omitted codes and descriptions are preserved. A stale snapshot or duplicate name or code returns 409.

Choose **Copy role** and enter a new name, or send `POST /roles/{role}/copy` with `name`, optional `code` and `description`, and `original`. The server copies current permissions, read and write scopes and selected departments without assigning members. It returns 201 and `data.id`. Only built-in administrators can copy scoped roles. Built-in roles and roles beyond your own grants cannot be copied. Audit event `admin.api.roles.copy` identifies the source and new role. Remove all members and restore inherited scopes before deleting a role.

Filter the permission matrix by resource, action or permission key. **Granted only** shows permissions that at least one matching role has. **Not granted** shows permissions that at least one matching role lacks. To inspect one role, enter its full code and check which roles matched.

### Sync the permission catalog {#permission-sync}

After installing or updating modules, choose **Sync permissions** in the permission matrix or call `GET /permissions`. This requires `admin.roles.manage`. The `abilities` and `permission_labels` lists reflect this node's registered code and your Gate permissions. Refreshing the catalog never grants new permissions to custom roles. Open an editable role to filter pending changes by grants or revocations before saving.

Built-in administrators also see `stale` entries for custom roles with unregistered grants, provided they can delegate all remaining registered grants. Keep grants for temporarily disabled modules. Only choose **Remove grants** after confirming that **every node** has permanently retired all listed permissions. From an independent client, send the entry's `name`, `original` and `inactive` unchanged to `POST /roles/{role}/permissions/sync`. The transaction rechecks the role, all grants and the unregistered keys on this node. Refresh on 409. Success returns `data.removed`, clears only the listed unregistered grants for that role and logs `admin.api.permissions.sync`. The resource path `permissions` is reserved.

### Restrict field access {#field-access}

In `impl Resource`, set `const PROTECTED_FIELDS: &'static [&'static str] = &["summary"];` to protect a declared summary field. You cannot hide `id`. With `ABILITY` set to `blog.article`, the permission matrix registers `blog.article.fields.summary.read` and, if the field is on the form, `blog.article.fields.summary.write`. Grant them to the relevant roles when upgrading an existing resource. Write permission alone permits neither reading nor writing. Resource permissions and record scopes still apply.

The edit page and drawer show readable detail fields outside the writable form in a read-only summary. For example, the author and revision remain visible during an edit. They have no named inputs and the revision is sent only through the version check. Use `creating()` for server-assigned values. Omit sensitive columns from `FIELDS` or protect them with field permissions. Closing an action drawer with changed arguments asks for confirmation. Cancel to keep the input or confirm to discard it.

Without read access, the UI schema, lists, details, relation projections and Excel exports omit the field. Searching, filtering or sorting by it returns 422. Without write access the form omits the field, and submitting it directly (even as `null`) or importing a value returns 403. If a required field is not writable, creation and import are blocked; you can still update other permitted fields. Static OpenAPI definitions identify the required permissions through `x-admin-read` and `x-admin-write`. Use `GET /schemas/{resource}` at runtime. Check field permissions in any custom actions or independent endpoints you implement.

### Reset a member's password {#member-password}

Edit a member with an assigned role and expand **Reset member password**. Check the name and ID, enter **your own current password**, then enter and confirm the member's new password. Only built-in administrators with both `admin.users.manage` and `admin.users.reset_password` can do this. You cannot target yourself, another built-in administrator or an account without an Admin role. Use the host's credential workflow if it manages sign-in or profile updates.

You must be able to assign every role the member holds. An independent client first reads `revision` and the password rules from `GET /roles/members/7/password`. Use the same session and a CSRF token to `PUT` `revision`, `current_password`, `password` and `password_confirmation` to that path. Validation failures return 422. On 409, reload and review the change. This operation shares the rate limit for personal password changes and device revocation.

Success returns 204, clears the remember token and invalidates old Admin sessions on their next request. Revoke independent API tokens separately. Filter the audit log by `admin.api.members.password.reset` to review the operator, target ID and outcome.

### View and revoke member sessions {#member-devices}

With the built-in password form and `SESSION_DRIVER=database`, edit a user in **User management** and expand **Member devices**. Viewing requires `admin.users.manage` and `admin.sessions.view`. Revocation also requires `admin.sessions.revoke`. After upgrading, run `./artisan admin:user 1` with an existing built-in administrator's ID to sync abilities. Use [your profile](#profile) for your own devices. Other built-in administrators are protected.

Filter the list by activity in the last 5, 15 or 60 minutes. Bulk revocation affects only the first 100 eligible sessions in the filtered list. Refresh and check the count before confirming. Recent activity does not prove the member is still online.

`GET /roles/members/7/devices` lists website sessions by last activity, with IP, browser string and Unix timestamp in seconds. Other drivers return `listed=false` and an empty list. Read-only viewers and sessions shared by multiple Guards get no `device` handle. Send `DELETE` to the same path with a CSRF token and `{"devices":["returned handle"],"current_password":"your own password"}`. Supply 1–100 distinct handles from your current session. Each device is checked separately. `revoked` counts successful deletions and `changed` counts sessions that changed during execution. Refresh after a 404 for stale or mismatched handles. Invalid input or password returns 422. Password checks share a rate limit with personal password changes.

Revocation ends the selected website sessions, including access outside Admin. New sessions opened after the list loaded, separate API tokens and remember credentials survive. Filter the audit log by `admin.api.members.devices.destroy` for the operator, target user and result. To prevent renewed Admin access, suspend the member.

### Start and end maintenance {#maintenance-mode}

Open **Registration & security** to check [framework maintenance mode](../getting-started/configuration.md#maintenance-mode). Changes require `admin.settings.ui_security.view`, `admin.settings.ui_security.update` and `admin.maintenance.control`. Review grants after upgrading. Verify that you can run `./artisan up` on the server, then choose **Start maintenance** and confirm your current password. Maintenance applies to the whole site. Workers and scheduled tasks follow the framework's maintenance rules.

`GET /maintenance` reports the driver, state and available controls. Send `current_password` to `POST /maintenance/prepare`. Keep the session and HttpOnly bypass cookie. Within 60 seconds, send the returned `ticket` to `POST /maintenance` in the same session. Both requests require CSRF tokens. A missing bypass cookie, expired ticket or state conflict returns 409. Success returns 204. Ordinary requests now receive 503, except for paths excluded by the framework.

Keep the same browser and choose **End maintenance**, or send the current `operation` to `DELETE /maintenance`. The bypass cookie applies only to this maintenance window, lasts at most 12 hours and does not replace authentication or authorization. If you lose the browser, permission or credentials, run `./artisan up` on the same deployment. Admin does not take over maintenance started from the CLI. Filter the audit log by `admin.api.maintenance.down` and `admin.api.maintenance.up`.

Admin supports the `file` and `cache` maintenance drivers. Use `file`, `database` or `redis` for the default cache and any selected maintenance cache. Multiple nodes must share sessions, maintenance state and cache locks. In-process stores are read-only here because a separate `./artisan up` process cannot restore service. Avoid concurrent changes from the CLI during the transition.

### Close or restore public registration {#public-registration}

Under **Registration & security**, turn off **Allow public registration on the host** to stop [Fortify](fortify.md) web registration, starter kit API registration and account creation on first social sign-in. Linked accounts can still sign in. Administrators can still create members. New accounts do not automatically receive Admin access. The default allows the host to offer registration where enabled. Turning the switch on does not publish routes.

Inspect `context.registration_routes` from `GET /settings/ui_security` for detected route names. Send `PATCH` to the same path with the returned `values` as `original`, the `revision`, a CSRF token and `values: {"allow_registration": false}`. Success returns 204; a stale snapshot returns 409. Submit a fresh snapshot to `POST /settings/ui_security/reset/allow_registration` to restore the default. Filter the audit log by `admin.api.settings.ui_security.update`.

This switch uses the guest Gate `fortify.registration`. If the host already defines this Gate, include `openrust_admin::security::current().await?.allow_registration` in its decision. Integrate custom registration controllers separately. Previously published login templates may still show the link until updated. The server rejects submissions from forms opened before registration closed.

### Password and passwordless sign-in {#login-methods}

In **Registration & security**, set a maximum session length for built-in sign-in. The default `session_minutes=0` leaves expiry to the host. A value of `5`–`1440` sets a fixed limit in minutes from sign-in on each device. Activity does not extend it. The host's `SESSION_LIFETIME` still limits idle time. Sessions predating the upgrade start the clock on their first authorized Admin visit. Shortening the limit keeps the original start time, so you may need to sign in again yourself. Fortify and other `login.store` hosts enforce their own policy.

After expiry, the next protected Admin request returns 401 before executing any write. `GET /session` reports a signed-out state and a fresh CSRF token. Expiry signs this device out of the default website Guard, preserving other Guards and devices. Filter the audit log by `admin.api.session.expired`. Signing in again starts a new interval.

In a multi-process deployment, point every process at the same settings database. Admin uses `refresh()` from the [settings package](settings.md) when opening or submitting settings, checking built-in sign-in, writing passwords, or sending Admin mail. New requests after a successful save need not wait for periodic reconciliation. Requests fail if the policy cannot be refreshed. Requests already in progress are not cancelled.

Set `password_composition` in `PATCH /settings/ui_security` alongside `password_min`. Choose `length` (default, no extra character requirements), `alphanumeric` (letters and numbers), `mixed` (uppercase and lowercase letters plus numbers), or `strong` (also requires a symbol). For example, send `{"password_min":16,"password_composition":"strong"}` in `values` with the latest `original` and `revision`. `GET /me` exposes both requirements so clients can display them before submission.

Creating a member, changing your own password through `PUT /me/password`, and running `./artisan admin:user --create` use the same [password policy](../the-basics/validation.md#native-password-policy). The maximum is 72 UTF-8 bytes. HTTP validation returns 422 with errors under `password` for unmet composition rules. Existing passwords and host-managed password forms keep their previous behavior.

Saving or restoring security settings must leave the operator at least one usable sign-in method. Admin checks the [enabled identifiers](#login-fields) with the same lookup used at sign-in. For example, if your phone number is another user's username and both fields are enabled, that number is ambiguous. Without another usable identifier or code destination, the change returns 422 and the previous settings stay in effect. Bind another identifier first or enable only the unambiguous method. The check neither attempts a password nor sends a code. When the [host handles sign-in](#fortify), its account policies apply.

When saving a code-only policy, Admin checks that at least one enabled destination on your own account is valid and uniquely bound. An absent, malformed or shared destination cannot be your only sign-in method. A 422 leaves the previous settings in effect. This check sends no messages; test delivery in a separate browser session before switching.

In Registration & security, enable `password_login`, `sms_code` and `email_code` independently. Only passwords are enabled by default. `login_mode` limits password identifiers only. The UI hides tabs for a single method. Bind unique, trusted destinations and test delivery before disabling passwords. A code is a standalone credential, not a second factor. Host-managed sign-in continues to use the host pipeline.

Enable and test Admin email in Mail & SMS before enabling email codes. Disable email codes before disabling or resetting the Admin mail channel. For SMS sign-in, include `phone` in `admin.login_fields` and store unique international numbers starting with `+` and a country code. [Configure and test SMS](#sms-channel) before enabling sign-in codes.

Read `login_methods` from `GET /session`. Keep the session cookie and CSRF token. Send `{"method":"email_code","login":"admin@example.test"}` to `POST /login/code`. A 204 acknowledges processing without confirming account existence. Repeat the fields with a six-digit string `code` at `POST /login`. Preserve leading zeros. For SMS use `sms_code` and the phone number. Refresh the session token on success. Verification requires the original session and rechecks account binding, Admin access and suspensions. With image verification enabled, include `captcha_id` and `captcha` when requesting delivery. Send only `method`, `login` and `code` to verify the six-digit code.

`code_ttl` defaults to 300 seconds (60–600), `code_interval` to 60 seconds (30 through the lifetime), `code_daily` to 10 per destination per 24 hours (1–20), and `code_attempts` to 5 per code (1–5). Share sessions and cache across instances. Rate limits return 429. Failed delivery does not issue a valid code.

### Configure and test SMS {#sms-channel}

Configure the [SMS extension](../digging-deeper/sms.md) on the host. Use the same named profiles and a shared cache on every node. After upgrading, grant `admin.settings.ui_sms.view` to the role responsible for SMS. Changes, resets and tests also require `admin.settings.ui_sms.update`. In **Mail & SMS → SMS**, select a profile, enable it and save. Admin inherits a non-`log` host default and `admin.sms_template`; a logging default leaves SMS disabled. Before changing or resetting the channel, keep another sign-in method active and turn off SMS sign-in.

`GET /settings/ui_sms` lists profile and driver names in `data.context.profiles`. PATCH the same path with `original` (the returned `data.values`), `revision` and `values`, for example `{"enabled":true,"profile":"telnyx","sender":"","template":""}`. Leave `template` blank for text. Named templates receive `code`; Tencent Cloud receives one positional argument. Only set `sender` for drivers supporting per-message overrides. Configure Alibaba Cloud and Tencent Cloud signatures, endpoints and credentials on the host.

POST only the latest `revision` to `/settings/ui_sms/send-test`, up to three requests per minute. Tests use saved settings and the current account's unique `users.phone`. Test codes cannot sign you in. A 204 confirms provider acceptance only. A 409 indicates stale settings or a disabled channel, 422 invalid input or phone, 429 rate limiting, and 502 or 503 unconfirmed submission or unavailable configuration. Saving does not verify delivery. Test a number in your target market before enabling sign-in.

## Navigation and theme {#navigation}

If a resource definition fails to load, the panel identifies the resource and shows the HTTP status when available. Use the request ID from the response (`X-Request-Id`) to find the related log entries. For a missing page, return to the dashboard or go back if you navigated within the panel. Once the connection or service recovers, choose **Retry** to reload the resource definition. This does not resubmit a form.

Choose **Create** in the blog tag or forum board list. If you submit an empty form, the drawer highlights required fields. Saving refreshes the list with its current filters. The new record appears only if it matches those filters.

The bell opens your inbox. The account menu contains your profile, password, recent activity, preferences and sign-out, subject to availability and permissions. Set `"personal_pages": ["todos"]` in the `admin` configuration to put a registered personal task resource in this menu. `GET /menus` marks visible personal items with `personal: true`. The host controls placement. This setting neither grants access nor scopes records. Restrict reads and writes to the current user in the resource.

On a shared browser, each account has its own theme, accent color, sidebar style, collapsed state, layout, tab bar and breadcrumbs for each admin path. Choose **Restore defaults** in Preferences to reset your appearance and follow the site color and layout again. This does not change the site settings or another account. Without browser storage, changes last only for the current page.

Drag groups or resources in the menu tree to reorder them. You can also select a resource and move it with the arrow buttons. Save after changing a label or group. Clear the group to restore the default grouping. Child pages such as Permissions and Positions follow their parent resource. Choose a sidebar, top menu or mixed layout in Preferences. The tab menu lets you pin the current page or close other unpinned tabs.

Choose a resource and enter its group, then press Enter after each subfolder name. For example, `"group":"Operations","subgroups":["Content","Articles"]` places the entry under Operations → Content → Articles. A name can appear in separate branches, but only once along a path. Folders appear where their first visible member occurs. Empty folders are omitted. By default, `GET /menus` lists resource entries. The dashboard uses `GET /menus?pages=1` to list user management, groups and permissions separately according to the current grants. Moving or hiding `@members` leaves the placement and permissions of `@groups` and `roles` intact. Moving a page to a custom folder preserves its page ID link. Saving a partial menu preserves the paths of omitted resources, including entries restricted to other roles.

The standard page directory links B03 to Blog comment moderation, J03 to security events, J04 to exceptions, and M01 to member sessions. Open member sessions to select a member and inspect their devices. The original resource and operation permissions still apply. The CRUD generator, schema browser, API documentation and API console are available only in the local environment.

Run `./artisan migrate` to enable icons, labels by locale, visibility and an additional registered menu permission. For example, set `options` to `{"labels":{"en":"Library"},"icon":"tags","ability":"admin.media.view"}`. Other languages keep the default label. Both `hidden` and `disabled` remove an entry from normal navigation while preserving its settings. Menu managers can restore entries and clear their options in the editor. The editor itself stays available. Enforce access on the destination separately. Authorized users can still open a direct link. Clear display options before rolling back this migration.

Filter by name, group, resource key, node type or status. Clear filters to drag entries into order. Switch languages to preview a label. Saving submits the full draft. When calling `PUT /menus`, put the edited entries in `original` in their original `GET /menus` order and their edited copies in `items`. Both arrays must cover the same keys. On a 409, review the retained draft before reloading.

Register destinations in the configuration returned by `config/admin.rs`. Use stable keys of up to 95 ASCII letters, digits, underscores or hyphens. Replace the example URL with a trusted destination.

```json
{
    "menu_links": {
        "site": { "label": "Visit site", "route": "home" },
        "docs": { "label": "Reference", "url": "https://docs.example.test/manual", "ability": "admin.media.view" }
    }
}
```

Choose either a named `route` that requires no parameters or an absolute HTTPS `url` with a domain name and no credentials or port. Rebuild the application, refresh any configuration cache and restart long-running processes. Menu managers can choose **Add link**, select a destination and save. The navigation entry opens a new tab. Removing the entry deletes its menu settings and leaves the registration available for reuse. Missing routes and unauthorized destinations stay out of the menu. The optional `ability` controls visibility. Check authorization again at the destination.

API clients identify a link by a key such as `link:docs`. Keep the server-provided `href` and original snapshot. In `items`, set `unplaced` to `false` to add the link or `true` to remove it. Altering the target or omitting the snapshot returns 422.

Press `Ctrl+K` or `⌘K` to search authorized menus and use the arrow keys and Enter to select a page. Use the star to add or remove favorites. The browser stores only menu keys for favorites and up to eight recent pages per account and admin path. Click your avatar to view your profile or sign out. `GET /me` returns `permission_labels` keyed by the current account’s abilities, with registered resource, page and settings group names and custom action labels.

Open **Preferences** from the account menu to choose resource table density and toggle the tab bar and breadcrumbs. Changing density in a resource toolbar updates the same preference for the next visit to Blog articles or Forum topics. The browser stores these choices separately for each Admin path and account. **Restore defaults** restores standard density, the tab bar and breadcrumbs and leaves site branding intact.

Long text fields support Markdown editing and preview. Saving preserves the source. Select text and use the toolbar to make it bold. Preview and detail views support tables and open links in a new tab. They skip raw HTML and show alt text without fetching external images. `data.form` from `GET /schemas/articles` reuses the OpenAPI create schema. Use `required` and `properties.title.maxLength` for field hints. The server enforces validation.

Resource lists keep the search term, filters, sort order, page and page size in the URL. For an article resource that supports filtering by status and sorting by title, try `/admin/articles?filter[status]=draft&sort=-title&page=2&per_page=10`. The server checks your permissions and data scope each time you open the link.

For exact filters on the list API, pass integers for integer fields and `true`, `false`, `1` or `0` for booleans. For example, `GET /forum-boards?filter[parent_id]=7&filter[locked]=true` lists locked boards directly under board 7. Invalid values return 422.

For blog articles, open `/admin/blog-articles?record=12` to view an article, `?edit=12` to edit it or `?edit=new` to create one. Specify only one action. IDs must be positive decimal integers without leading zeros, up to `9007199254740991`. If the target is repeated, ambiguous, invalid or missing the required action permission, the page removes it and keeps the list query.

Forms with a text area and forms on narrow screens open on a separate page. Choose **Records** to discard unsaved changes. Saving returns you to the list with its query intact. Short desktop forms open in a drawer.

A loading bar appears at the top after 180 ms of pending page requests. It disappears when the last request finishes. Check the job details for import and export progress.

The breadcrumb shows the current group and page. Use the page tabs to revisit recent pages. Closing the active tab opens another page or the dashboard. The browser stores tabs per account within the current browser tab and removes inaccessible entries on reload. Use the tab menu to refresh the current view or close unpinned tabs to the right. Switching tabs saves resource searches, filters, sorting, pagination, trash mode and scroll position in this browser tab for the current admin path and account. You can reopen a background tab after reloading the page. Closing a tab clears its state. Tab storage excludes drafts, detail IDs and exact account lookups. When session storage is unavailable, navigation state lasts only until the next page load. You can hide tabs and breadcrumbs in Preferences. The initial theme follows your system preference. The browser remembers your choice of light or dark mode on this device.

## Custom pages, components and themes {#pages}

Place the page in a Rust module in your application and include it from its parent module. Rebuild and grant `admin.access` and `admin.pages.briefing.view`. Visit `/admin/briefing` or read `data.blocks` from `GET /schemas/briefing`. When querying business records, check their permissions and scope inside `blocks`.

```rust
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_admin::{Block, Page};

struct Briefing;
impl Page for Briefing {
    const PATH: &'static str = "briefing";
    const LABEL: &'static str = "Briefing";
    const MENU_GROUP: Option<&'static str> = Some("Editorial");
    const DASHBOARD_ORDER: Option<u16> = Some(10);
    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async move {
            let (id, _) = openrust::auth::user_id(request).await?
                .ok_or_else(openrust::auth::unauthenticated)?;
            Ok(vec![Block::Details {
                title: "Current account".into(),
                items: vec![("User ID".into(), id.to_string())],
            }])
        })
    }
}
openrust_admin::register_page!(Briefing);
```

`MENU_GROUP` supplies the initial menu group on a `Page` or `Resource`. A saved placement takes precedence, including a saved entry without a group. Set `Page::DASHBOARD_ORDER` to show the page blocks on the home dashboard as well. Lower numbers come first, then the resource path. Omit it for a standalone page. Each widget loads independently through the existing authorized page endpoint. Changes to the menu payload cannot grant access or select new widgets.

The built-in `Text`, `Statistic` and `Details` blocks display plain text, a statistic and a list of key-value pairs. Before `load` returns in `config/mod.rs`, add `values.insert("admin".into(), serde_json::json!({"title":"Editorial","primary":"#00796b","components":"/admin-components.js"}));`. Rebuild and refresh your configuration cache. All three settings are optional. Use a six-digit hex color and a root-relative, same-origin module path.

For custom rendering, add `Block::Component { title: "Editor".into(), name: "admin-editor", data: serde_json::json!({"id": id}) }` to the vector above. Serve this JavaScript module at `/admin-components.js`. The page loads the module on demand and sets the element’s `data` property before connecting it.

```js
customElements.define('admin-editor', class extends HTMLElement {
    connectedCallback() { this.textContent = `Editor ${this.data.id}` }
})
```

### Custom text inputs {#custom-inputs}

Add the following code to the same JavaScript module on your origin. Declare `Field::new("title", "Title").component("admin-headline").writable("required|string|max:160")` in your resource. Element names start with `admin-` followed by lowercase ASCII letters, digits or hyphens. The element receives `value` and `disabled` before it connects. When the user edits a value, emit a bubbling `input` event. The native input below already does this.

Use writable text fields with a `string` rule. Fixed choices, dictionaries, primary keys and passwords are excluded. Resource forms and child rows share this control. If loading fails, the form shows a warning and a text input. Server permissions and validation still apply. Independent clients can read the name from `x-admin-control.component` on the form property and submit a string.

```js
customElements.define('admin-headline', class extends HTMLElement {
    input = document.createElement('input')
    get value() { return this.input.value }
    set value(text) { if (text !== this.value) this.input.value = text }
    set disabled(flag) { this.input.disabled = flag }
    connectedCallback() {
        this.input.setAttribute('aria-label', this.getAttribute('aria-label'))
        this.input.placeholder = 'Headline'
        this.replaceChildren(this.input)
    }
})
```

### Standalone tool forms {#tool-forms}

Add this example to a page included by your application or module. No model or migration is needed. Grant `admin.pages.estimate.view` and `admin.pages.estimate.submit` separately. A viewer without submit access sees only the page blocks. Send a session-authenticated request with a CSRF token to `POST /pages/estimate/submit` to get an array of result blocks. Editing clears the last result. Validation errors preserve other inputs. Use the validated arguments in the callback and authorize access to specific records separately.

```rust
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_admin::{Block, Field, FieldType, Page, ToolForm};

struct Estimate;

impl Page for Estimate {
    const PATH: &'static str = "estimate";
    const LABEL: &'static str = "Estimate";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("units", "Units")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1|max:100"),
            Field::new("note", "Note")
                .writable("required_if:units,100|nullable|string|max:40"),
        ],
        handle: |_, values| Box::pin(async move {
            let units = values["units"].as_i64().ok_or_else(|| openrust::abort(422))?;
            Ok(vec![Block::Statistic {
                title: "Estimated units".into(),
                value: (units * 5).to_string(),
            }])
        }),
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

openrust_admin::register_page!(Estimate);
```

## Add blocks to a resource page {#resource-slots}

Implement this method inside `impl Resource` to add a note at the bottom of the create form. Other slots default to empty. Use `Header` above the list, `Toolbar` in the toolbar, `Edit` on the edit form and `Detail` after the record details. The server omits slots for operations the current actor cannot perform. Editing also requires permission to view details.

These blocks apply to the entire resource. `GET /schemas/{resource}` returns them in `slots`. Use plain text, statistics or the same-origin components above. Only include data the current actor may see. Fetch record-specific information through the authorized detail endpoint.

```rust
fn blocks(
    slot: openrust_admin::ResourceSlot,
    _actor: &serde_json::Value,
) -> Vec<openrust_admin::Block> {
    match slot {
        openrust_admin::ResourceSlot::Create => vec![openrust_admin::Block::Text {
            title: "Catalog".into(),
            body: "Check the parent before saving.".into(),
        }],
        _ => Vec::new(),
    }
}
```

For record-specific content, implement `async fn record_blocks(actor: &Value, record: &Value) -> Result<Vec<Block>, HttpError>`. The detail view adds `?blocks=1`. After checking row access and projecting readable fields and relations, the server calls the hook and returns `blocks` alongside `data`. The default is an empty array. Without this parameter, the hook does not run and the response omits `blocks`. Check permissions separately for any additional queries made by your hook.

Use `Block::Timeline { title, items }` for revisions or activity. Each item is a pair of strings for an event and its description. The panel renders plain text in the supplied order. Blog fetches up to 20 revisions per page, newest first. The timeline includes revision numbers, restore sources and save times. It omits previous content, summaries and editor identities.

For long histories, implement `record_block_page(actor, record, cursor)`. It takes the same first two arguments as `record_blocks` plus an `Option<openrust::pagination::Cursor>`. The async result is `Result<(Vec<Block>, Option<String>), HttpError>`. Return `None` for the last cursor. Scope every query to the authorized record. The cursor only determines where to continue. See [Blog revisions](blog.md#drafts).

To enable [text autosave](blog.md#autosave) on a standalone editor, declare `const AUTOSAVE_FIELDS: &'static [&'static str] = &["title", "summary"];` on a versioned resource. Only opt in plain text or textarea fields. The default is an empty list.

Use `Resource::BLOCK_ABILITIES` to require additional permissions for record blocks. Declare existing permissions in `Resource::action_abilities(action)` for the action list, execution and queued jobs. Narrow the authorized relation query with `Resource::selectable(query)` to apply the same conditions to options, selected values and write validation. See [Blog tags](blog.md#tags).

### Extend a resource slot from the host {#resource-hooks}

With Blog enabled, put these declarations in a module the application loads. The first hook adds a note. The host replaces that note, so only the second callback runs in this example. Use `module_forum::TopicResource` for Forum. Declare the corresponding dependency in the consuming module.

Each resource and slot has its own order. The resource’s `blocks` run first, followed by additions and then explicit replacements. Within each stage, lower priorities run first and names break ties in lexical order. Use `.replace("default")` to replace all default blocks in the slot. Duplicate names, competing replacements, unknown targets and attempts to replace a replacement fail at startup. Only authorized slots invoke their callbacks, which receive the current account ID. Rebuild and restart after changing registrations.

```rust
use module_blog::ArticleResource;
use openrust_admin::{Block, ResourceHook, ResourceSlot, register_resource_hook};

register_resource_hook!(ResourceHook::new::<ArticleResource>(
    ResourceSlot::Header,
    "editor.check",
    |actor| vec![Block::Text {
        title: "Editorial".into(),
        body: format!("Editor {actor}"),
    }],
).priority(10));

register_resource_hook!(ResourceHook::new::<ArticleResource>(
    ResourceSlot::Header,
    "site.check",
    |actor| vec![Block::Text {
        title: "Editorial".into(),
        body: format!("Site editor {actor}"),
    }],
).replace("editor.check"));
```

## Field dictionaries {#options}

Generate a session client with `./artisan admin:openapi`. The four dictionary operations use `/dashboard/dictionaries` and `/dashboard/dictionaries/{record}`. After a 409, fetch the latest entries and compare the changes before saving. Make sure the proxy forwards the JSON body on DELETE. Personal tokens cannot manage dictionaries.

After upgrading, run `./artisan migrate` and sync `admin.dictionaries.manage` for your chosen administrator with `./artisan admin:user 42`. Under Dictionaries → Dictionary types, select `todo_priority`, name it and save. Edit the labels, colors, availability and order in Dictionary entries. Reopen the task form or filters to see the changes. Disabled keys remain visible and filterable. Omit unchanged disabled fields when patching existing records.

Inside `impl Resource`, declare `const DICTIONARIES: &'static [(&'static str, &'static str)] = &[("kind", "forum_kind")];` to bind a writable text field. Fixed `options` seed the dictionary and prevent adding or removing business keys. Without fixed options, create the type and entries before accepting writes. Disable bound entries instead of deleting them. Each request reads the database directly.

After changing a dictionary, click Refresh in the toolbar of a resource bound to it. The list keeps its filters and reloads labels and disabled options. If the field definitions fail to load, click Retry.

`GET /dashboard/dictionaries` returns `items` and field `bindings`. POST `{"code":"channels","label":"Channels","enabled":true,"entries":[{"value":"web","label":"Web","enabled":true}]}` to the same path. PUT the complete object without `id` to its `/{id}` subpath, including `revision` and ordered `entries` (up to 500). DELETE takes `{"revision":1}`. Stale revisions, duplicate codes and attempts to delete bound or nonempty types return 409. Clients can read `options`, `disabled_options` and `colors` from the resource schema and writable keys from the field’s `enum` under `form.properties`. Static OpenAPI exposes `x-admin-dictionary`.

Declare fixed choices in `FIELDS` with `Field::new("kind", "Category").options(&[("news", "News"), ("guide", "Guide")]).filterable().writable("required|string")`. Resources can share a constant slice. Dictionaries require a plain text column, unique keys and nonempty keys and labels. Rebuild after changing the choices.

Lists and details show labels and fall back to the stored key for legacy values. Forms, filters and Excel imports use stored keys such as `news`. Invalid writes return 422 with `errors.kind`. Independent clients can read `fields[].options` from the UI schema or use `enum` and `x-enum-labels` on OpenAPI write properties and filter parameters.

## Organizations, departments, positions and data access {#organization}

Use `./artisan admin:openapi` for the 14 session operations under `/organization`. Use the numeric IDs from the directory to tell departments with identical names apart. Pass `with_assignments=1` to `GET /organization/users` to load assignments. To transfer a user, PATCH `/organization/members/{user}/{department}/{position}` with the current IDs in the URL and the destination `organization`, `department` and `position` in the JSON body. Refresh the directory on 409.

Run `./artisan migrate` after upgrading. Existing organizations start without a lead. With `admin.organization.manage`, click the member count in the organization list and search by name or user ID. You can appoint a member from any department in that organization, including nested departments. Each member counts once across all positions. Appointing a lead grants no roles or Admin access.

`GET /organization` returns `members`, `leader_id` and `leader_name` for each entry in `companies`. List candidates with `GET /organization/companies/2/members?search=7&page=1&per_page=20`. To appoint user 7, send `{"original":0,"leader_id":7}` to `PUT /organization/companies/2/leader`. Use the current lead's ID as `original` for a handover and set `leader_id` to 0 to clear the lead. A nonmember returns 422. A stale `original`, an appointment in a disabled organization or removing the lead's last position there returns 409. Positions in other organizations do not count. Filter the audit log by `admin.api.organization.company_leader` to review handovers.

Search positions by name or code. After `./artisan migrate`, existing positions and new positions without a custom code show `pos-<id>`. Assignments stay intact. POST `{"name":"Editor","department_id":3,"code":"desk_editor"}` to `/organization/positions` to assign a custom code. Different departments can use the same position name. Codes must be unique across the site, including disabled positions. Use 1–64 ASCII letters, digits, underscores or hyphens. Codes are trimmed and stored in lowercase. The `pos-` prefix is reserved. Invalid codes return 422. Duplicate codes or names in the same department return 409.

PUT `{"name":"Senior editor"}` to `/organization/positions/7` to keep the existing code. Send `"code":null` to restore the automatic code. Assignments use position IDs. Changing a code grants no roles. Resolve conflicting assignments before moving a position across departments, or neither the name nor the code will change. Back up custom codes before rolling back the position code migration.

Department names must be unique under the same parent within an organization. For example, `East / Support` and `South / Support` can coexist. Top-level departments share parent `0`. Disabled departments still reserve their names. Creating, renaming or moving a department to a conflicting name returns 409 and leaves the original records intact. Filter by name and check the full path before opening the direct member list.

Before moving a department to another organization, move its children, reassign its members and remove explicit role data scopes referencing it. Otherwise the request returns 409. Filter the activity log by `admin.api.organization.rename` for the `move_department` action and department ID. Resolve duplicate names across branches in each organization before rolling back to the old version. If duplicates remain, rollback stops and preserves the records and sibling constraint.

Run `./artisan migrate` to add nested departments. Existing departments stay at the top level. POST `{"name":"Platform","organization_id":1,"parent_id":2}` to `/organization/departments` to add a child. PUT `{"name":"Platform","parent_id":0}` to `/organization/departments/3` to return it to the top level. Omit `parent_id` on rename to preserve the parent. The parent must belong to the same organization and cannot be the department itself or a descendant. Departments with children cannot be deleted or moved across organizations. Assignment selectors show full paths. Same-department permissions still use direct assignments.

After migration, `admin_organizations` has one enabled default organization. A fresh installation creates a single organization named `默认组织` with code `default`, without sample departments or positions. Rename it in Organizations. Department and assignment forms preselect it and hide the organization selector when there is only one choice. Omit `organization_id` on department creation to use the current default. Omitting it on update preserves the existing affiliation.

`GET /organization` returns `is_default` and a stable `code` for each company. Use `is_default`, not the code, to identify the current default. With `admin.organization.manage`, send `{"original":1}` to `PUT /organization/companies/2/default`, where 1 is the current default ID. A stale ID, a disabled target, or disabling or deleting the current default returns 409. Switching is audited and does not move departments, positions or assignments, grant roles or expand access.

Upgrades put previously unassigned departments in a separate default organization rather than merging them into an existing company. Otherwise the lowest enabled organization ID becomes the default. Legacy positions without a department remain shared within `shared_organization_id`, preserving assignment IDs. Specify a department for new positions. Reassign members in other departments before binding a shared position. Rollback retains organizations and department affiliations. Back up the database first to restore the default selection and shared position boundaries.

POST `{"name":"Example Ltd"}` to `/organization/companies`. Pass `data.id` as `organization_id` to `/organization/departments`, then the department ID as `department_id` to `/organization/positions`. Include `name` in each request. Departments in different companies can share a name. A mismatched position returns 422; deleting an organization with departments returns 409. Resolve duplicate names across parents and back up relationships before rolling back.

### Category trees {#category-tree}

Provide a host `categories` table with auto-incrementing `id`, `name` (80 characters), `description` (500 characters), `status` (`enabled` or `disabled`) and integer `parent_id` defaulting to 0. Existing categories become roots. Replace any registration at this path with `openrust_admin::register_resource!(openrust_admin::Categories);` and grant the required `category.*` permissions. Expand branches, search and add children from the list.

`GET /categories?tree=1` returns the entire directory in ID order. Build the tree using `parent_id`. Regular requests remain paginated. PATCH `/categories/7` with `{"parent_id":2}` to move a branch or use 0 to return it to the root. Missing parents, self-links and descendants return 422. Deleting a non-leaf returns 409.

For [CMS sections](cms.md), add this declaration to its `Resource` implementation. Pass the table used by `scope`, the parent column and the label column. Include both columns in the grid and detail views. Use an editable non-null integer parent with a default of 0 and a text label. Search by the label if enabled. Both fields must always be readable. The schema returns `tree.parent` and `tree.label`. Only visible parents can be selected. A hidden child still prevents deletion. Writes lock the directory in ID order, so measure contention before using this for a large tree.

```rust
const TREE: Option<openrust_admin::Tree> =
    Some(openrust_admin::Tree::new("cms_sections", "parent_id", "title").sortable("position"));
```

To sort siblings, add a dedicated integer column such as `position` with a default of `1000000`. Keep it out of `FIELDS`. Declare a version column and call `.sortable("position")` on `Tree::new(...)`. Run `./artisan module:migrate Blog --force` to add the column to an existing Blog installation. In the tree, choose Reorder row, drag nodes or use the arrows and confirm. Cancelling leaves the stored order unchanged.

`POST /blog-categories/reorder` requires list and update access. Send `{"parent":5,"ids":[8,6],"versions":{"6":1,"8":2}}` for all siblings under the chosen parent (0 for roots), up to 100. Read back with `?tree=1`. A changed set or stale version returns 409. Refresh before trying again. The operation never changes parents.

### Assignments and data access

After `./artisan migrate`, open **Assignments** and search by name or ID. Filter the tree by organization, department (including descendants) or position. For example, call `GET /organization/users?with_assignments=1&assignment=departments:2&page=1`. Replace the filter with `companies:1` or `positions:3` to filter by organization or position. Results exclude you and paginate users, showing all assignments for each matching user. Omit `with_assignments` for just IDs and names.

Choose **Make primary** on an assignment. A user can have one primary position. Existing and new assignments start without a designation. A transfer keeps the designation, and removing the primary assignment leaves the choice open. All assignments still count toward department access. You need `admin.organization.manage` and cannot change your own primary position. Send `{"original":null,"primary":{"department":2,"position":3}}` to `PUT /organization/users/7/primary`. To switch, supply the current department and position in `original`. To clear it, set `primary` to `null`. A stale `original` or missing assignment returns 409. Check `assignments[].primary` in `GET /organization?user=7` and filter the audit log by `admin.api.organization.primary`.

In Users or Assignments, select **Transfer** next to an existing position. Choose the destination organization, department and position and review both paths before confirming. A transfer replaces only that assignment. Other positions and roles remain in place. Subsequent requests use the new department access. To keep both positions, use **Assign position** instead.

Send `{"organization":1,"department":4,"position":5}` to `PATCH /organization/members/7/2/3` to move user 7 from position 3 in department 2 to position 5 in department 4 of organization 1. This requires `admin.organization.manage`. You cannot transfer yourself. A successful transfer commits in one transaction and returns 204. An incompatible or identical position returns 422. A removed assignment, a duplicate destination, a changed organization, a disabled destination or loss of a required lead position returns 409 without a partial transfer. Read `GET /organization?user=7` again before retrying. In `admin.api.organization.transfer` audit events, `department` and `position` identify the source. On success, `ids` lists the destination organization, department and position IDs in that order.

After upgrading, run `./artisan migrate` to create `admin_departments`, `admin_positions` and `admin_assignments`. Run `./artisan admin:user 42` with an actual administrator ID to refresh permissions. Grant `admin.organization.manage` only to trusted administrators. They can manage all departments and positions and change other users’ assignments, which can affect access to business data.

Create a department and a position, then search for members by name or ID. Users can hold multiple positions across departments. `GET /organization?user=7` returns the directory and that user’s assignments. Send `PUT` or `DELETE` to `/organization/members/7/2/3` to assign or remove position 3 in department 2 for user 7. You cannot change your own assignments. Deleting a department or position in use returns 409.

Filter departments by organization and name. Matching subdepartments show their full path. Positions also support a department filter. Click the Direct members count to open a roster. `GET /organization` includes `members` on departments and positions. Counts cover distinct users assigned directly, excluding subdepartments. Multiple positions in one department count once. `GET /organization/departments/2/members` and `GET /organization/positions/3/members` require `admin.organization.manage` and support `search` (name or user ID), `page` and `per_page`. Read-only rosters include yourself if assigned and return only IDs and names.

Run `./artisan migrate` after upgrading. Departments accept an integer `sort_order` from 0 to 999999. Lower values appear first, with ties ordered by name then ID. Existing departments start at 0. Omit the field on update to preserve it.

Choose Make lead on a department and select a direct member. `GET /organization` returns `leader_id` and `leader_name`. Send `{"original":0,"leader_id":7}` to `PUT /organization/departments/2/leader`. `original` is the current lead ID; 0 means unassigned. Send `{"original":7,"leader_id":0}` to clear it. This requires `admin.organization.manage`. A non-member returns 422. A changed lead or removing their last direct position returns 409. Leading a department grants no roles or data access.

Departments start enabled. Filtering by status shows the full paths of matching departments. Send `{"enabled":false}` to `PUT /organization/departments/2/status` to disable one, or set `enabled` to `true` to restore it. This requires `admin.organization.manage`. Move child departments and clear the lead, assignments and explicit data scope references first or the request returns 409. Disabled departments retain existing position definitions but cannot receive new subdepartments, positions or assignments. `GET /roles/scopes` omits disabled departments; submitting their IDs returns 404.

Filter organizations and positions by status. Run `./artisan migrate` after upgrading. Existing records start enabled. With `admin.organization.manage`, send `{"enabled":false}` to `PUT /organization/companies/1/status` or `PUT /organization/positions/3/status` to disable a record. Set `enabled` to `true` to restore it. Organizations with any departments (even disabled ones) and positions with assignments return 409 on disable. You cannot create or move departments into a disabled organization or assign people to a disabled position. IDs, roles and data scopes are preserved.

In `Resource::scope`, return `openrust_admin::organization::same_department(Db::table("reports")?, "owner_id", actor)` to include only reports whose owner shares at least one department with the current user. Users without assignments see no rows. Positions grant no action permissions. On creation, check eligibility and set a trusted owner in `creating`.

## Excel and CSV imports and exports {#excel}

Choose **Export CSV** on a resource list or add `format=csv` to its export URL. The default is XLSX. CSV files use commas, a UTF-8 BOM and double-quoted fields. Text starting with a formula marker gets a leading apostrophe to discourage spreadsheet evaluation. Some editors remove that protection when saving again. Use XLSX to preserve the original text.

Upload a UTF-8 `.csv` file with or without a BOM at the same import endpoint. Use writable field names in the first row and the same column count throughout. Limits are 2 MiB and 100 records. Double-quote fields containing commas, quotes or line breaks, doubling each internal quote. Empty cells count as omitted. Use decimal integers, `true`, `false`, `1` or `0` for booleans and JSON arrays for collections. Resource validation applies before the batch transaction. This section covers synchronous resource exchange. The member directory still exports XLSX.

Blog supports draft imports with both `blog.article.create` and `blog.article.import`. Forum topics only support export. The following steps use the Blog endpoints relative to the Admin API prefix.

1. Send `POST /blog-articles/import/template?format=csv` to download writable column names without data. Omit the query for XLSX. Use column names from the form, since the list export may include read-only fields.
2. Upload the file as `file` in a multipart request to `POST /blog-articles/import/preview`. Check `data.total` and `data.failures`. Each failure contains a logical record number (`row`, starting at 2) and a list of field names (`fields`, possibly empty). Invalid file structure returns 422. Preview prepares the data without saving it. Keep validation hooks free of side effects.
3. After reviewing, submit the file again to `POST /blog-articles/import`. Each step checks both permissions. Submission validates the new upload again. Association checks, write hooks and database constraints can still reject the batch. Successful drafts start at revision 1.

If the preview reports errors, select **Download errors** and choose CSV or XLSX. A separate client can resubmit the same file as `file` to `POST /blog-articles/import/failures?format=csv`. Omit the format for XLSX. The server checks create, import and field permissions again and validates the file. The report contains only `row` and `fields`. A newline inside a cell does not start a new record. A valid file produces just the header. The report omits cell values and creates no drafts.

**Import blog drafts in the background**

Configure a queue a worker can consume directly, such as `QUEUE_CONNECTION=database`. Web and worker processes need the same database and a shared private upload disk. Run `./artisan migrate --force` to create the `admin_transfers` receipts and queue batch tables. Start `./artisan queue:work` and restart existing workers. The sync connection supports immediate imports only.

Select a file in the article list and check **Run in background** after a successful preview. Open **Import history** to check your progress, cancel pending imports or retry after correcting permissions or data constraints. The worker checks the account, permissions, file digest and each record again. A single transaction creates all drafts. One failed row rolls back the entire file. The same size and row limits apply as for immediate imports.

Session clients need list, import and create permissions. Upload `file` to `POST /blog-articles/import/queue`. A 202 response includes `id`, `batch` and `attempt`. Read up to 25 of your entries with `GET /blog-articles/transfers`. Pass the last ID as `before` for the next page. Send the current attempt number, for example `{"attempt":1}`, to `POST /blog-articles/transfers/{id}/cancel` or `/retry`. Cancellation returns 204. A retry returns 202 with a new attempt number. Refresh the list after a 409. Include a CSRF token on all writes.

A worker can reserve the job up to three times. If it exits unexpectedly, the queue can redeliver the job after the reservation expires. The next worker checks the receipt and skips drafts already committed. Authorization, file and data validation failures require manual attention.

Success removes the source file. Failed imports retain it for up to 24 hours from the original submission. Retries do not extend the deadline. Schedule `./artisan admin:transfers:prune` to delete expired files while retaining receipts. Custom resources must enable both `IMPORT` and `QUEUED_IMPORT`, use the same database connection as receipts and exclude password fields from the form.

### Queue an export and download the result

Filter the resource list, choose **Queue export CSV** or **Queue export XLSX**, then open **Imports & exports**. Filter your own authorized tasks by resource path, direction, status and submission time. You can cancel queued tasks or retry failures before expiry. Run a queue worker and give all application replicas and workers access to the same private storage.

For example, send `POST /blog-articles/export/queue?format=csv&search=Alpha`, find the receipt with `GET /transfers?resource=blog-articles&direction=export`, then download with `POST /blog-articles/exports/{id}/download`. Each page lists up to 25 receipts. Pass the last ID as `before` for the next page. The worker exports up to 1,000 rows using current data and permissions. Execution and download both require list and export permissions. If visible columns or filtered results change, download returns 409. Submit a new export. Results expire 24 hours after submission and return 410 thereafter. The pruning command removes expired files and keeps completed receipts.

Build with `admin,blog,forum`, run `./artisan migrate`, and grant `blog.article.view_any` plus `blog.article.export` or `forum.topic.view_any` plus `forum.topic.export`. Existing administrators can refresh their grants with `./artisan admin:user 1` (replace `1` with the administrator ID). Choose **Export Excel** on the draft or topic list, or send a CSRF-protected `POST /blog-articles/export` or `POST /forum-topics/export` with the list query string. Each download checks the current author and read scope again. The workbook contains only grid columns, excluding body text and author IDs. Export does not enable import.

Both Admin modes include Excel. Add `const EXPORT: bool = true;` or `const IMPORT: bool = true;` to the resource’s `impl Resource` as needed. Rebuild and grant the corresponding permissions. Send a CSRF token with both requests.

For example, `POST /articles/export?filter[status]=draft&sort=-title` requires `article.view_any` and `article.export`. The response is an XLSX file. Exports use the list scope, search, filters, sort order and `grid()` columns, ignoring pagination. Narrow the filters if the result exceeds 1,000 rows and returns 422. Numbers are written as text to preserve long IDs.

`POST /articles/import` requires `article.create` and `article.import`. Submit a single-sheet XLSX in the `file` field of a `multipart/form-data` request. The limits are 2 MiB compressed and 8 MiB uncompressed. Start at A1 with consecutive `form()` field names such as `title` and `content`, followed by up to 100 rows. Omit formulas, read-only fields and blank rows. An empty form disables imports. Each row uses the create rules and `creating` hook. All inserts share a transaction. Success returns 201 with `data.ids`.

## Dashboard counts {#dashboard}

The activity panel in Overview reads authorized audit entries. Filter by local date, your own actions or current assignment. Select events, daily trend or source and expand a row for details. The end date includes the entire day in the browser time zone. The panel reads 20 entries at a time in descending ID order. Shares, trends and details cover only the entries loaded so far. Choose **Load more** to extend this set or **Reset** to clear filters and reload. Days with no entries are omitted.

`GET /audit` requires `admin.audit.view`. Use `module=login` to filter by source. Filtering by current assignment also requires `admin.organization.manage`. Set `assignment` to `companies:1`, `departments:2` or `positions:3`. Narrow the selection if it exceeds 1,000 members (422). Membership changes affect historical results.

In **Activity log**, open a write to see the request ID, HTTP status and recorded targets. A successful versioned edit shows the old and new revision. Moving a record to the trash and restoring it also show the deletion flag. For submitted grid fields the log stores names only, with no text or password values. Failed requests retain their status without a committed change.

With Excel enabled, grant both `admin.audit.view` and `admin.audit.export` to export the current filtered page. `POST /audit/export` uses the same filters and cursor as `GET /audit`. The CSV contains at most 20 rows and excludes IP addresses, session references and request bodies. Set the retention period for the admin log with [Activitylog](./activitylog.md). For example, `./artisan activitylog:clean admin --days=90` deletes admin records older than 90 days. Verify your retention policy before running it.

Open **Security events** in the audit log. With `admin.audit.view`, filter access denials, session revocations, password resets and permission changes. `GET /audit/risks?risk=reset&severity=high&state=open` returns up to 20 events by descending ID. Pass `before` for the next page. Check the original request, actor, target and time before taking action.

With `admin.audit.respond` as well, send `{"result":"acknowledged"}` to `POST /audit/risks/{record}` first. Then submit `verified`, `contained` or `false_positive` as the result. Each step appends an entry and preserves the original event. On 409, refresh and check who handled it. Record the outcome here and perform any session revocation or permission changes separately.

With Admin and [Pail](../the-basics/logging.md#tailing-log-messages-using-pail) enabled, register `openrust_admin::LogEvents` with `openrust_admin::register_page!` alongside your other application pages. Grant `admin.pages.log-events.view` to operators who may open **Runtime logs**. While `./artisan pail` runs, the page shows up to 20 complete records from the latest active capture. Each row shows the timestamp, level, origin and any valid request ID. Log messages and context stay in the capture. With no active capture the page displays an empty state.

With [Pulse](./pulse.md) enabled, the dashboard links to the Pulse page for users authorized by Pulse. Set up its authorization before granting access to metrics.

When OpenTelemetry or [New Relic](./new-relic.md) is compiled into the host, register `openrust_admin::TelemetryStatus` alongside your custom pages and grant `admin.pages.telemetry-status.view` to operators. The page reports whether OpenTelemetry trace export is configured and shows New Relic export counters for the current process. Check the collector to verify delivery. For request correlation, find the response’s framework-generated `X-Request-Id` in the `openrust.request.id` span attribute. Incoming request IDs stay out of telemetry, and request identifiers are excluded from metric attributes.

When the [AI SDK](../ai/ai-sdk.md) is enabled, register `openrust_admin::AiProviders` for operators with `admin.pages.ai-providers.view`. The page resolves configured text models through the application’s AI manager, including Bedrock when enabled. Business code continues to call models through the application’s HTTP or queue entry points.

With [AI Gateway](../ai/ai-sdk.md#model-gateway) enabled, register `openrust_admin::AiGatewayStatus` and grant `admin.pages.ai-gateway.view`. The page shows model aliases and their target order, active limits, and up to 20 recent attempts with token counts and outcomes. It also shows whether usage storage, output quotas, budgets and billing are enabled. Gateway settings and credentials remain in their existing configuration or secret store.

When [Webhook Client](./webhook-client.md) or [Webhook Server](./webhook-server.md) is enabled, register the corresponding pages with `openrust_admin::register_page!`. Implement `WebhookScope` in the application to bind the storage scope and database connection. Supply `INBOUND_PROFILES` for the receipt configuration summary and `OUTBOUND_ENDPOINTS` for the endpoints operators may pause or resume.

- `WebhookReceipts<S>` shows exhausted receipts and processing attempts for verified requests.
- `WebhookDeliveries<S>` shows failed deliveries and attempts with an unknown outcome, including their recorded HTTP status codes.
- `WebhookEndpoints<S>` pauses and resumes configured endpoints using the displayed revision. When a request returns 409, refresh the page before retrying.

Grant `admin.pages.<page>.view` to open a page and `admin.pages.<page>.submit` to use its form. The default page names are `webhook-receipts`, `webhook-deliveries`, and `webhook-endpoints`. Manual replay requires a reason and the application's replay policy. The actor comes from the signed-in account. The existing dispatcher or recovery schedule and queue workers process approved replays. Reconcile unknown outcomes with the receiver before requesting another attempt. The pages display metadata and omit request bodies, endpoint URLs, and signing secrets.

Use `PayOrders<S>` with the [Pay extension](./pay.md) to reconcile an order and check or submit an approved refund. The application's `PayScope` authorizes the operation and resolves the business reference to a merchant, expected order amount and, when applicable, a previously approved refund with a stable number. The refund form uses those server-side values. A conflicting amount returns 409. When the channel outcome is unknown, use the refund status action with the existing business reference. Check amount and status before treating an order or refund as settled.

Use `CashierBilling<S>` with [Cashier](./billing.md) to inspect the subscription and the specified invoice for a business account. The application's `CashierScope` checks ownership and supplies the configured billing profile and owner key. A permitted synchronization queries the provider for the existing subscription and updates the same subscription record used by webhooks. Invoice amounts use the currency's smallest unit. The page omits payment credentials and invoice download URLs.

Register both pages with `openrust_admin::register_page!` as needed. Grant `admin.pages.pay-orders.view` or `admin.pages.cashier-billing.view` for access, and the corresponding `.submit` permission to use the form. The application applies its order, refund, and customer policies inside the scope hooks for every form submission. Payment and billing callbacks continue through their existing verified handlers.

For [Web3](./web3.md), register `Web3Status<S>` with a `Web3Scope` that names the configured connections operators may check. The form passes the named connection to the existing manager to verify its chain ID. The result shows the configured ID and check status.

For [gRPC](../digging-deeper/grpc.md), implement `GrpcScope` and register `GrpcStatus<S>`. Each `GrpcCheck` identifies a named client and a service implementing the standard health RPC. The check uses the application's existing client interceptor and TLS configuration. It reports serving, unavailable, authorization, or timeout results.

`VanityStatus` shows the registration status of `evm:wallet:vanity`. `TinkerStatus` shows the registration status of `tinker` and can run the fixed `inspire` check through Tinker's existing Artisan interface. The interactive tools are available from the terminal.

Register the pages with `openrust_admin::register_page!` as needed. Grant `admin.pages.<page>.view` to open a page, and `.submit` to run a check. The default page names are `web3-status`, `grpc-status`, `evm-wallet-vanity`, and `tinker-status`.

Register `RenderingStatus<S>` to inspect [Inertia resources](../getting-started/frontend.md) and [MiniJinja templates](../the-basics/views.md#jinja-route-links) when those features are compiled. Define `RenderingScope::INERTIA_ENTRY` with the application's Vite entry and `RenderingScope::JINJA_VIEW` with a dedicated diagnostic template that accepts empty view data. The page reports the default homepage and SSR settings, Vite entry resolution, and the template render result. The render result is a status summary. Template output stays in the application's own views.

Grant `admin.pages.rendering-status.view` to open the page. The Admin UI serves its bundled assets alongside the application's own frontend. When deploying the standalone binary with an Inertia homepage, package the application's Vite output and Inertia root view with it.

With Telescope and Activitylog installed, set `TELESCOPE_ENABLED=true` and open **Exceptions** in the audit log. Reading summaries requires `admin.audit.view` and `admin.exceptions.view`. The list returns `enabled: false` when collection is disabled. Configure access and retention before collecting diagnostics.

`GET /audit/exceptions?module=blog&class=PublishError` groups exceptions by family. Each result includes the count, first and last timestamps, and latest sample in the filtered range. Set `created_from` (inclusive) and `created_before` (exclusive) in Unix seconds. Use `before` to page through results. The module, request ID and environment come from `context.module`, `context.request_id` and `context.environment`. Missing metadata stays blank.

Grant `admin.exceptions.trace` separately to read file names, line numbers and up to 50 stack frames at `GET /audit/exceptions/{incident}/trace`. The response excludes absolute paths, arguments and raw messages. Grant `admin.exceptions.resolve` to mark the latest sample resolved with `POST /audit/exceptions/{incident}/resolve`. On 409, refresh and check for an existing resolution or a newer sample.

On your first visit, the setup guide links to site settings and user management when you have access. Dismissing the guide saves your choice in this browser for the current admin path and account. Shortcuts show favorites first. The last login comes from your own activity and requires no site-wide audit access. With `admin.system.view`, `GET /dashboard` also returns `data.versions.framework` and `data.versions.admin`. Follow the version link to inspect the system.

Resource counts, media, organization and recent activity load independently. Retry a failed request without refreshing the other cards, or use the refresh button at the top to reload all metrics. The personal task count includes only your own tasks. Use **Assigned to me** on the task card to open team assignments.

On the dashboard or overview, select a resource with counts enabled and a filterable grid field with one to six options. Choose a donut or bar chart. The browser remembers the resource, field and chart type per account and admin path. Each option makes one list request for its total. Percentages use the sum of the option counts, excluding unclassified records. Select a legend item to see matching records or the total card to open the unfiltered list.

Select the unread count to open an unread-only inbox, or use the check button to mark a message as read on the dashboard. Retry a failed inbox request independently. Messages remain usable if a chart request fails.

Monitoring and developer tools use separate read permissions. `GET /dashboard/system` requires `admin.system.view` and returns versions, OS, architecture, route and package counts, and configuration and route cache status. `GET /dashboard/routes` requires `admin.routes.view` and lists only HTTP methods and URI templates. `GET /dashboard/packages` requires `admin.packages.view` and lists discovered package names and versions. A separate frontend can use `abilities` from `GET /me` to display these links.

Refresh Service health to check the database, cache and queue. A synchronous queue shows `unconfigured`. A failed probe shows `error` and one exceeding three seconds shows `timeout`. Filter response times by service, status and period. The page keeps up to 60 sets of samples from the last hour and drops them on navigation. Only registered, authorized monitoring links appear. Each extension also enforces its own access checks.

System information shows the app version, environment category, build-time debug assertions, OS version and system uptime. Copy diagnostics includes only these fields, the framework and Admin versions, architecture, and route and package counts. Unknown environments appear as `custom`. Use a public version identifier starting with a digit and up to 64 characters long. Package details still require separate permission.

The cache panel uses `GET /dashboard/cache` to show the default store, probe status and latency, and the configuration and route cache flags. The hit rate is unavailable when the store supplies no metrics. Set `"cache_scopes": {"front-page": "blog:articles:front"}` in the host’s `admin` configuration to map a public alias to one exact logical key. Use 1 to 64 ASCII letters, digits, hyphens or underscores in the alias. Leave out the store prefix and wildcards. Give each application sharing a store a distinct `CACHE_PREFIX`. Rebuild cached configuration and restart long-running processes after changes.

The panel shows the store alias and the configured driver when they differ. Independent clients can read `data.configured_driver`, which is `null` when the store has no driver configuration. For DynamoDB, follow the [cache guide](../digging-deeper/cache.md) to set up the cache table and connection. The probe reads a cache key without registering the table as a SQL resource. For `error` or `timeout`, check the table name, read permissions and network.

No scopes are registered by default. Reading requires `admin.system.view`. Invalidation also requires `admin.cache.invalidate`. After confirmation, the panel sends `POST /dashboard/cache/front-page/invalidate` with `{}`. Repeated requests return 204, unknown scopes return 404 and extra keys or parameters return 422. The operation removes only the registered item, leaving other applications’ entries and the configuration and route caches intact. When enabled, the operation log records the public alias.

Use `"cache_locks": {"feed": "blog:feed:lock"}` to register a separate read-only lock. Select its alias to call `GET /dashboard/cache/feed/lock`. A successful read reports only whether the lock is held. Use distinct names for locks and data keys.

When you enable `horizon`, `pulse` or `telescope` alongside Admin, `GET /dashboard` returns monitoring links in `data.links`. Each entry has a `name` and a `url`. Admin checks the named route and the extension’s authorization callback, hiding links when checks fail. The destination still runs its own middleware. Configure same-origin dashboard paths and ensure your authorization callbacks can identify the user on an Admin request.

Add `const DASHBOARD_COUNT: bool = true;` to a resource’s `impl Resource` to display a count on the dashboard. Select the card to open the list. `GET /dashboard` returns `data.counts` keyed by resource path. Each opted-in resource runs one count query if the user has `view_any` permission. Counts use the `Operation::Index` scope without page filters.

For an empty resource without a chart field, the dashboard offers a direct link to its standalone editor if the current schema allows creation. Read-only users keep the link to the list. Tree resources and personal tasks use their own creation controls.

## Personal tasks {#personal-todos}

Both UI and API-only installs register personal tasks automatically. Run `./artisan migrate` to create `admin_todos` and refresh permissions with `./artisan admin:user 1`, replacing 1 with the actual administrator ID. Add, inspect, complete or reopen tasks on the dashboard. The account menu opens the full list. `GET /menus` marks the task widget with `personal_tasks: true`. Set `admin.personal_todos` to `false` to disable automatic registration. Explicit resource or page macros for the same path take precedence.

To use host storage instead, provide a `todos` table with an auto-incrementing `id`, integer `owner_id`, `title` (160 characters), nullable long text `content`, and strings `priority` and `status`. Existing title-only tables can add the nullable `content` column. With integer user IDs, register `openrust_admin::register_resource!(openrust_admin::PersonalTodos);` at module scope and grant `todo.view_any`, `todo.view`, `todo.create`, `todo.update` and `todo.delete` as needed. If the path is already registered, extend that resource instead.

Open tasks from the account menu. Create or edit a task with up to 20,000 characters of Markdown and preview it. The list omits the body; open details to read it. Send `{"title":"Review topics","content":"- [ ] Confirm dates","priority":"urgent","status":"pending"}` to `POST /todos`. Priorities are `normal` and `urgent`; statuses are `pending` and `done`. Omit `content` in `PATCH /todos/1` to keep it or send `null` to clear it. The server sets ownership and scopes reads, counts and writes to the current user.

Use `GET /todos?filter[priority]=urgent&filter[status]=pending` to find your urgent open tasks. Add `search` to filter by title. Checking a task on the dashboard moves it to Completed. Uncheck it there to reopen it. Even accounts with the same role cannot read, change or delete each other’s tasks. Requests for another user’s task ID return 404.

## Announcements {#announcements}

Open Announcements under messaging. Grant `admin.announcements.manage` to let authors manage their own notices for departments they belong to. Grant `admin.announcements.all` in addition to allow other departments or the entire site. This second permission alone does not grant management access.

1. Choose a department from `GET /announcements/departments`. Save a draft with `POST /announcements`, for example `{"title":"Review","content":"Please check the cover","department_id":1,"pinned":true,"starts_at":0,"expires_at":2051222400}`. The dashboard renders plain text. Use Unix seconds, with zero for an immediate start on publication. Expiry is required. Department zero targets all eligible members.
2. List your drafts and history with `GET /announcements`. Filter by `status` (`draft`, `published`, `withdrawn`) and start time using inclusive `from` and exclusive `until`. To edit, send `action=edit`, the current `revision` and a complete `draft` object to `PATCH /announcements/1`.
3. `GET /announcements/1/audience` counts distinct members with admin access, excluding suspended accounts, and shows up to ten names. Send `{"action":"publish","revision":1,"count":3}` to the same PATCH endpoint using the actual preview values. Empty audiences are rejected. On a revision or count conflict (409), reload and preview again. The publication transaction fixes the recipient list. Membership changes that preserve the count take effect at publication.
4. Members read notices on the dashboard or through `GET /me/announcements`. New members do not receive earlier notices. Department notices also require current membership. Pinned notices come first. Expired notices disappear. The dashboard refreshes within 30 seconds or on demand. Send `{"action":"withdraw","revision":2}` to hide a notice on the next read. Authors retain history. Withdrawal cannot erase content already read.

## Message templates {#message-templates}

Grant operators `admin.messages.manage` to open Templates. Each author's template key, language and channel identify a series. Language tags are compared in lowercase, so `en` and `EN` collide on the same channel. Only declared plain-text placeholders are expanded, once.

1. Send `{"code":"review","locale":"en","channel":"database","draft":{"title":"Review","body":"Check {{issue}}","variables":["issue"]}}` to `POST /message-templates`. Declare up to 32 distinct variables. Names start with a lowercase letter and may contain lowercase letters, digits and underscores up to 64 characters. Pass an empty array for fixed text.
2. Send `{"revision":1,"values":{"issue":"Issue 15"}}` to `POST /message-templates/1/preview`. Missing, extra or empty values, line breaks in titles and undeclared variables return 422. Confirm and send the same request to the template's `/test` endpoint for a self-test, limited to three per minute. Check the inbox for database notifications. Mail and SMS require an enabled channel and its settings read and write permissions. SMS requires a unique phone number and a plain-text channel separate from login code templates. External charges may apply.
3. Filter `GET /message-templates` by `locale`, `channel` (`database`, `mail`, `sms`) and `enabled` (0 or 1). Send `{"action":"publish","revision":1}` to `PATCH /message-templates/1` to publish and enable a version. Use the current revision with `action=edit` and a complete `draft`, or `action=enable` and a Boolean `enabled`. Draft edits preserve published versions. Stale revisions return 409. Read history with `GET /message-templates/1/versions`.

## Sending messages and tracking deliveries {#deliveries}

Grant `admin.messages.dispatch` only to staff allowed to contact admin accounts across the site. Publish your own [template](#message-templates), configure an asynchronous queue and start a [worker](../digging-deeper/queues.md). External tests and deliveries may incur charges and require additional channel settings permissions.

1. In Send message, choose a published locale, enter the variables and select users, direct department members or roles. Preview counts distinct eligible admin accounts, from 1 to 100 per batch. Leave the time blank to enqueue immediately or schedule up to 30 days ahead in the browser’s local time.
2. Check the audience size, content and channel. You can send yourself a test. Confirm within five minutes. Reusing a ticket returns the existing batch. Preview again if the audience or published version changes. Editing the template after confirmation leaves the batch content intact.
3. In Delivery history, filter your records by creation time, template key and status. Cancel a scheduled batch before its due time. Workers recheck permissions, recipient eligibility and template availability. Retry individual failures only when submission never started. For submitting or unconfirmed deliveries, check the provider receipt before taking further action. Creating another batch can duplicate messages. Acceptance does not imply a read receipt.

Use the `/api/admin/v1` prefix. Send this example to `POST /deliveries/preview`, then pass only `{"ticket":"…"}` from the response to `POST /deliveries/test` for a test or `POST /deliveries` to confirm. Keep tickets out of logs and retain the application key needed for decryption.

```json
{"template":1,"version":1,"values":{"issue":"15"},"audience":{"users":[2],"roles":[3]},"scheduled_at":0}
```

## Team tasks {#team-tasks}

Run `./artisan migrate` to create `admin_team_tasks`. Assign both people to the same department and give them access to Admin. Grant supervisors `admin.tasks.dispatch`. To refresh an administrator's grants, run `./artisan admin:user 1` with the actual account ID.

In **Team tasks**, choose **Sent by me**, find a colleague by name and enter a title, description, priority and local deadline. Supervisors see only tasks they assigned and can filter by assignee, status or overdue work. Recipients can filter **Assigned to me** by sender and submit results. Reassignment immediately removes the previous assignee's access. If the two people no longer share a department, the record stays in storage and neither can access it. Dispatch permission grants no access to anyone's personal tasks.

Independent clients can use the following session endpoints. Include a CSRF token on writes.

- Find candidates with `GET /team-tasks/members?name=Lin`. Send `{"title":"Review article","content":"Check references","assignee_id":3,"priority":"urgent","due_at":2145916800}` to `POST /team-tasks`. Use a future Unix timestamp in seconds and priority `normal` or `urgent`.
- Use `GET /team-tasks?assignee_id=3` for tasks you assigned and `GET /me/team-tasks?issuer_id=2` for tasks assigned to you. Both support `page` and `status` (`pending`, `done`, `revoked`, `overdue`).
- Supervisors can send `{"action":"reassign","assignee_id":4,"revision":1}` to `PATCH /team-tasks/1`. For `remind` or `revoke`, omit the assignee. Assignments, reassignments and reminders also try to notify the recipient through the inbox after commit. Notices omit task content. A delivery failure leaves the saved task intact.
- Recipients can send `{"action":"complete","revision":2,"result":"References verified"}` to `PATCH /me/team-tasks/1`. Only pending tasks accept actions. Refresh before deciding how to proceed after a 409 due to a stale revision or a status conflict.

## Inbox {#notifications}

With admin login auditing enabled, a successful sign-in is compared with the previous successful sign-in for that account. A change in IP address or device platform sends an `admin.login.changed` inbox message to that user if the signal was available on both occasions. Read it with `GET /notifications?type=admin.login.changed`. First sign-ins, failed attempts and pending two-factor challenges do not trigger alerts. The message omits raw addresses, user agents and credentials. Switching networks can also trigger this advisory. Authorization is independent of these signals.

Both installation modes register the personal inbox automatically. `./artisan migrate` reuses an existing [database notification](../digging-deeper/notifications.md) migration or `notifications` table and creates the table if needed. Rolling back Admin migrations preserves this shared table.

Return the `database` channel from `via`. In `to_database`, set `title` and `body` to strings in `DatabaseMessage.data`. Import `use openrust::notifications::Notifiable;` and call `openrust_admin::AdminRecipient(user_id).notify(&notice).await?` from a request or job. Use the recipient’s `i64` user ID.

Modules can use `AdminRecipient(user_id).route()` to obtain a framework `DatabaseRoute` for the same inbox as Admin. Take the recipient ID from the authenticated session. Restrict both queries and read actions to your notification type. See [Blog subscriptions](blog.md#notifications).

Generate a session client with `./artisan admin:openapi`. It covers the inbox and all three read-state operations. With Activitylog, it also describes `GET /me/activity` and `GET /audit`. Use UTC dates for inbox filters. Activity filters take Unix seconds and the response returns milliseconds. The personal endpoint does not accept an actor ID. The audit endpoint requires `admin.audit.view`. None of these operations are in the personal token document.

`GET /notifications?page=1` returns up to 20 Admin messages for the current user. Append `&unread=1` to show only unread messages. Send `PUT` to `/notifications/{uuid}/read` to mark a message as read or `DELETE` to mark it as unread. Both return 204.

Combine filters with `GET /notifications?type=admin.bulk&created_from=2026-12-01&created_through=2026-12-31`. Both UTC dates are inclusive. Open a title to see the full message and optional `sender` text. The payload can specify a registered `resource` such as `blog-articles`. The API returns the key only if the current user can access it. The detail view links only to current menu destinations, which check permission again. Message URLs are ignored. Reconnecting refreshes the unread count and any open inbox. **Mark all as read** covers all your messages, including those outside the current filter.

Use **Mark all as read** in Notifications to mark your unread Admin messages across all pages. Send an empty object to `PUT /notifications/read`. A repeated call returns 204 and leaves other recipients and application messages untouched.

## Attachments {#media}

### Use a profile avatar {#avatar}

Open your profile from the account menu and choose **Change avatar**. Select one of your own images with `admin.media.view`. Uploads and cropping also require `admin.media.upload`. Cropping saves a PNG copy. Review the preview and save to update the toolbar and member directory. Removing an avatar leaves the original and cropped copy in the library. Profiles managed by the host are read-only here.

`GET /me/profile` and the member directory include `avatar_id` when set. Send `PUT /me/avatar` with a CSRF token and `{"original":null,"media_id":7}`. Use the previous ID for `original` when replacing or removing an avatar. Set `media_id` to `null` to remove it. A stale snapshot returns 409. Only the owner and users with `admin.users.manage` can fetch the current PNG thumbnail at `GET /avatars/{user}/{record}`. Older links stop working after replacement. An avatar reference prevents deletion without publishing the original. Filter the audit log by `admin.api.avatar.update`.

After upgrading, run `./artisan migrate` to create `admin_media`. Run `./artisan admin:user 1` with an actual administrator ID to synchronize the built-in role. Attachments use the `local` disk under `storage/app/private/admin/media` by default. Keep this directory private and share it across application replicas.

Grant `admin.media.view` to list 20 attachments per page with `GET /media?page=1` and download with `GET /media/{id}`. Grant `admin.media.upload` to submit a `multipart/form-data` field named `file` to `POST /media`. By default, JPEG, PNG, WebP, and PDF files up to 5 MiB are accepted. Success returns 201 with `data.id`. Grant `admin.media.delete` to call `DELETE /media/{id}`, which returns 204 on success. Each user can access only their own attachments unless also granted `admin.media.manage_all`.

Combine file name, type, uploader ID and reference filters, for example `GET /media?page=1&search=logo&type=image&user_id=2&usage=used`. Use `image` or `pdf` for `type`, `used` or `unused` for `usage`, and a positive integer for `user_id`. Totals apply the same access scope as the results. Only registered Admin media references count; other application code may still use an unreferenced file. Select or drop 1–20 files. Admin uploads each file separately, shows individual results and retries only failed items. Each request checks permissions, type, size and destination folder.

Run `./artisan migrate` to record `uploaded_at` (Unix seconds) for new uploads. Image `width` and `height` are encoded pixel dimensions before EXIF rotation. Missing legacy metadata and dimensions for PDFs or unrecognized images are `null`. The library includes both selected calendar dates in the browser’s local time zone. The API accepts either or both Unix timestamps `uploaded_from` (inclusive) and `uploaded_before` (exclusive). For example, `GET /media?uploaded_from=1767225600&uploaded_before=1767312000` selects January 1, 2026 UTC. Date filters exclude unknown times. Empty or reversed intervals return 422.

The library and image picker use `GET /media/{id}/thumbnail` to generate a PNG that fits within 192 × 192 pixels without stretching or upscaling. This requires `admin.media.view` and access to the original. Click a thumbnail in the library to view the original.

Choose **Convert** in the media library or request `GET /media/{id}/convert/{format}`. Each item lists the available extensions in `conversions`. JPEG, PNG and WebP images support `jpg`, `png` and `webp`, plus `avif` when compiled in. Conversion requires access to the original and accepts up to 10 requests per minute. Downloading a copy leaves the original, attachment count and upload policy unchanged. Unavailable formats and inaccessible files return 404. Non-image files and images that cannot be processed return 422.

Choose **Crop**, drag a rectangle or enter pixel coordinates, then choose **Save PNG copy**. Clients send `{"x":10,"y":20,"width":160,"height":90}` to `POST /media/{id}/crop`. Coordinates start at the top left of the EXIF-oriented original. This also requires `admin.media.upload`, PNG uploads enabled and output within the upload size limit. A 201 response returns `data.id` for a new unfiled copy owned by the caller, without the original references. Both operations use the framework `image` driver and limit input to 5 MiB, 8192 pixels per side and 16 million pixels overall. Stricter host limits apply. Undecodable or oversized images, non-images and out-of-bounds selections return 422.

Run `./artisan migrate` before using bulk deletion. Send `{"ids":[1,2]}` with 1–100 distinct positive integers to `DELETE /media`. Bulk deletion and cleanup require `admin.media.view` and `admin.media.delete`. Missing or inaccessible files return 404; registered references return 409. Either leaves the entire selection intact.

Single and bulk deletion remove metadata and register disk cleanup in one transaction before deleting files. A 204 means cleanup completed. A 202 lists outstanding IDs in `data.pending`; the attachments are already unavailable for download. After fixing storage, choose **Retry cleanup** or fetch up to 100 authorized IDs with `GET /media/cleanup` and send `{"ids":[2]}` to `POST /media/cleanup`. Retries never accept storage paths.

Run `./artisan migrate` to put existing attachments in **Unfiled**. Folders are single-level categories per owner. Moving files preserves storage paths, ownership, downloads and published images. Select your folder before uploading, or select one or more files and choose **Move to**.

`GET /media/folders` lists visible folders. Send `{"name":"Editorial"}` to `POST /media/folders` or `PUT /media/folders/{id}` to create or rename one. Names must be unique per owner. `DELETE /media/folders/{id}` returns 409 unless the folder is empty. Use `GET /media?folder_id=3` to filter or `POST /media?folder_id=3` to upload into your own folder. Omitting the ID lists all visible files or uploads an unfiled attachment.

Send `{"ids":[1,2]}` to `POST /media/folders/3/move` with 1–100 distinct IDs. Destination `0` means unfiled. Folder operations require `admin.media.view`. Creating, renaming and moving also require `admin.media.upload`; deleting requires `admin.media.delete` in addition to view. `admin.media.manage_all` allows organizing other users’ files, but even administrators must match the file and folder owner. Missing, inaccessible or mismatched items return 404 without moving any files.

Choose **Temporary link** on a file, select a lifetime, then generate and copy the link. Clients can send `{"minutes":15}` (an integer from 1 to 60) to `POST /media/{id}/link`. Use the signed relative URL in `data.url` unchanged on the same origin. `data.expires_at` is a Unix timestamp in seconds. Both issuance and download require a signed-in account with `admin.media.view` and current access to the file. Invalid or expired signatures return 403; deleted or inaccessible files return 404. Moving a file preserves the link.

### Switch media disks {#media-disks}

The media library shows the disk for each file. Combine filters with `GET /media?disk=s3&type=image`. The `disk` filter accepts `local` or `s3`. Results respect the current account's media permissions and omit storage paths.

Choose `local` or `s3` for new uploads and cropped copies. To use a private S3-compatible bucket, configure the host's `filesystems.disks.s3` on every node, including `AWS_BUCKET`, `AWS_DEFAULT_REGION` and credentials. Set `AWS_ENDPOINT` and `AWS_USE_PATH_STYLE_ENDPOINT` as required by the provider. The host manages credentials; Admin never accepts or returns the keys. Block anonymous access at the storage provider. The read/write test does not check the bucket policy.

`GET /settings/ui_uploads` requires `admin.settings.ui_uploads.view`. Testing, saving and resetting also require `admin.settings.ui_uploads.update`. Send the complete `original` snapshot and `values` such as `{"disk":"s3","directory":"news","max_kib":1024,"pdf":false}` to `POST /settings/ui_uploads/test`. It writes, reads and deletes a temporary file and returns 204 without saving the draft. Send the same body to `PATCH /settings/ui_uploads` to save. Saving and resetting repeat the check. Failure returns 503 and preserves the previous settings.

Upgrades assign `local` to existing files and pending deletions. Downloads, avatars, thumbnails, branding images and cleanup keep using each file's original disk. Keep its directory, bucket and permissions available. Failed cleanup returns 202; retry with the original IDs after restoring access. Before rolling back the disk migration, switch back to local storage, move or delete remote files and complete pending deletions.

Use 1–48 ASCII letters, digits, hyphens or underscores for the directory. New files go to `admin/{directory}/{user}`. Existing files stay in place. Set a limit of 1–5120 KiB and enable at least one of `jpeg`, `png`, `webp` or `pdf`. Clients with upload permission can fetch `extensions` and `max_kib` from `GET /media/policy`.

## Application settings {#settings}

The application's `admin` and `admin-api` features include `settings`. `GET /settings/ui_brand` requires `admin.settings.ui_brand.view`; PATCH also requires `admin.settings.ui_brand.update`. Edit `title` and `primary` (`#RRGGBB`) and reload. Personal color preferences take precedence.

In Appearance, set the desktop `layout` to `side` (the default sidebar), `top` (top menu) or `mixed`. Set `watermark` to `true` to repeat the signed-in account ID over the workspace. It defaults to `false` and never shows an ID on the login screen. This visual cue does not prevent screenshots or exports. Reload after saving. Narrow screens keep the navigation drawer. Personal layout preferences in the avatar menu are stored per browser, Admin path and account. Choose **Site default** to remove the override and follow future site changes.

The preview shows text contrast on light and dark panels. When contrast falls below 4.5:1, tab text uses an adjusted color while the saved brand color stays unchanged.

To add business settings, define and register `SiteSettings` as shown in [Database settings](settings.md), then add this code to the same module.

```rust
use openrust_admin::{Field, FieldType, SettingsPage};

impl SettingsPage for SiteSettings {
    const LABEL: &'static str = "Site settings";
    const FIELDS: &'static [Field] = &[
        Field::new("title", "Site title").writable("required|string|max:30"),
        Field::new("registration_enabled", "Allow registration")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
}

openrust_admin::register_settings!(SiteSettings);
```

Rebuild and migrate. Grant `admin.settings.site.view` to allow reading settings and grant `admin.settings.site.update` as well to allow saving. Register only text, integer, and boolean fields intended for administration. Registering encrypted fields prevents startup.

`GET /settings` lists visible groups. After reading `GET /settings/site`, send the complete `data.values` as `original` and changed fields as `values` to `PATCH /settings/site`. Success returns 204. Changed or locked settings return 409. Reload and review the current values before saving again. Validation errors return 422.

## Activity log {#audit}

With Activitylog enabled, open **Recent activity** from the account menu. `GET /me` reports availability in `personal_activity`. `GET /me/activity` always uses the signed-in member and rejects `actor` with 422. Members can read their own entries without the site-wide audit permission. Filter by module and status with `?module=blog-articles&status=200`. Date bounds and cursors work as in the activity log. Details link only to visible menu entries. The destination checks access again. The log stores a self-reported platform hint, never the complete user agent. Older entries may lack a platform or module. Module filters only match tagged entries.

Filter **Sign-in log** by account, date, HTTP status and channel. It covers direct sign-ins and host authentication started from the admin panel. For example, request `GET /audit?event=admin.api.login&channel=password`. Open a successful sign-in and select **Same session** to see subsequent operations and sign-out. The audit endpoint accepts `session_ref`, a random reference generated for each sign-in. It cannot authenticate a user. Personal activity neither accepts nor returns this reference. Anonymous failures have no session link.

`GET /audit?event=admin.api.login&actor=1` filters by event name and actor ID. Both filters are optional. Keep them when requesting the next page. An actor ID filter excludes failed attempts with no identified actor.

Combine local dates, HTTP status and actor filters in the sign-in and activity logs. `GET /audit?event=admin.api.login&status=429&created_from=1767225600&created_before=1767312000` returns rate-limited sign-ins on January 1, 2026 UTC. Either Unix seconds boundary is optional. The start is inclusive and the end exclusive. `status` accepts integers from 100 to 599. Keep the filters and pass the record ID as `before` for the next page.

With both `admin.users.manage` and `admin.audit.view`, User management shows the last direct Admin sign-in time and IP. Edit a user and expand the login history to page through their records. `GET /roles/members` returns `data.items[].last_login` with `created_at` (Unix milliseconds) and `ip`. It is `null` without a record and omitted without audit permission. This reflects retained Activitylog events, not live sessions.

The login audit field `ip` uses the framework’s `Request::get_client_ip()` and the host’s trusted proxy configuration. Older records and connections without an address return `null`. Failed attempts retain their status and source address without attributing them to the submitted identifier. Host and Fortify login flows bypass this endpoint.

The application's `admin` and `admin-api` features include [Activitylog](activitylog.md). Rebuild and run `./artisan migrate`. Grant `admin.audit.view` to roles that need access. To add the new permission to an existing administrator, rerun `./artisan admin:user 1` with the actual user ID.

The audit middleware records write requests to the `admin` log, including direct Admin sign-ins, sign-outs, and resource actions. It stores the route name, response status, authenticated user ID, and available target IDs. It omits request bodies. The host application handles logging for its own sign-in flow. If logging fails, the framework reports the error and preserves the original response.

Open the activity log or call `GET /audit`. The `data.items` array contains up to 20 records in descending ID order. `created_at` is a Unix timestamp in milliseconds. If `data.next` is `42`, request `GET /audit?before=42` for the next page. A null cursor marks the last page.

## Queues and scheduling {#operations}

For SQS, the queue panel reads approximate message counts from the configured queue. Authorized operators can retry failures under the same queue name and pause or resume OpenRust workers. See the separate [queue driver setup](../digging-deeper/queues.md). With Horizon enabled, the dashboard links to the Horizon panel when the host’s Horizon authorization allows it. Size the master and worker memory limits for the deployed application. A Redis cache may share a server with queues. Give each application its own prefix and register exact keys for Admin invalidation.

Monitoring uses `GET /dashboard/queue` and `GET /dashboard/schedule`, requiring `admin.queue.view` and `admin.schedule.view` respectively. POST to the same path with `/pause` or `/resume` appended requires the corresponding `.control` permission and a CSRF token. Synchronous connections have no separate worker. Scheduler controls affect all tasks except those using `even_when_paused()`.

Select a queue discovered through worker polling with `?connection=database&queue=mail&minutes=60`, or configure `admin.queues` as `[["database","mail"]]` in advance. Pass the same connection and queue when pausing or resuming. Trends cover 15 or 60 minutes. Null means no event was sampled. `POST /dashboard/queue/restart` requires view access and `admin.workers.restart`. Workers on all connections exit after their current job. A process manager must start them again.

Run `./artisan admin:openapi` to export the failure and batch endpoints. Use an admin session and include `X-CSRF-TOKEN` on writes. These global operations appear only in the session contract. Grant `admin.failures.view` or `admin.batches.view` and the corresponding action permission for writes.

| Operation | Request | Usage |
| --- | --- | --- |
| Failed jobs | `GET /dashboard/failures?page=1` | Up to 50 per page. Check `data.more` for another page |
| Retry or delete failures | `POST /dashboard/failures/retry` or `POST /dashboard/failures/delete` | Send `{"ids":["job-id"]}` with 1 to 50 distinct string IDs. Check each result in `data.items` |
| Batches | `GET /dashboard/batches` | Up to 50 per page. Pass the last batch ID as `before` for the next page |
| Cancel a batch | `POST /dashboard/batches/{batch}/cancel` | Returns 204 on success and 409 for a completed or cancelled batch |
| Retry failed batch jobs | `POST /dashboard/batches/{batch}/retry` | Returns 409 if no jobs can be retried. A `queued` result only confirms dispatch |

Opening failed jobs or batches from the queue monitor carries over the selected connection and queue. Queries apply before pagination. **Filter this page** searches only the loaded rows. For batches, pass both `connection` and `queue` or omit both. Batches without an explicit destination use the current default connection and the selected connection’s default queue.

For failed jobs, filter by exact `connection`, `queue` or `job` independently. The date picker includes both selected days in your browser’s local time. The API accepts Unix seconds, including `failed_from` and excluding `failed_before`. For example, use `GET /dashboard/failures?connection=database&queue=default&job=blog.review`.

Batch `progress` measures processed jobs. With member tracking enabled, `succeeded` counts successful jobs and excludes skipped jobs. Without tracking, it is `null`. To follow your import, match its `batch` in the task center to the batch list’s `id`. Permission to view batches does not grant access to other users’ import records.

`failed` counts historical failures. `retryable` counts jobs still eligible for retry. The first count can remain positive after a successful retry. If an admin review batch is cancelled before the worker starts processing it, the worker skips the action and the submitter receives a cancellation notice. Cancellation cannot undo work already performed.

Run migrations and opt in with `schedule.command("inspire").hourly().allow_manual_run();`. `POST /dashboard/schedule/{task}/run` takes an empty object and requires view access and `admin.schedule.run`. Environment, maintenance, pause, filters and overlap locks still apply. `GET /dashboard/schedule/{task}/history` shows 30 days of results, durations and sanitized failure reasons. With `admin.system.view`, `GET /dashboard/system` samples CPU, memory and the disk containing storage, and probes the database, cache and queue.

Filter the task table by name and the last recorded result. A task with no recent record has no reported result.

The schedule list shows the latest run in the last 30 days as `last`. History is ordered by descending record ID, with up to 50 entries per page. Pass the last positive ID as `before` to load the next page. A mutex or scheduling policy that blocks a run returns 409. Manual runs leave the scheduler heartbeat unchanged.

Queue `paused` reports the effective state. `global_paused` and `queue_paused` report the two flags separately. Resuming one queue leaves the global pause in effect. `sizes.oldest_pending_seconds` measures time since creation of the oldest pending job. It is null for an empty queue or an unsupported metric.

Optional refresh updates visible pages every 15 seconds. `heartbeat` reports the last daemon worker poll (recent for 60 seconds) or the last `schedule:run` completion (recent for 150 seconds), including command exit code and duration. The exit code does not describe each task. Records expire after 24 hours in the default cache. Web, worker and scheduler processes must share the cache and namespace. `--once` does not emit a daemon poll. Long jobs or long polling can make activity stale. Recent activity does not prove a process is still running.

`./artisan schedule:list --status-json` reports pause state and due times without command arguments. Processes must share the cache and namespace. Pause state is not a heartbeat. Deploy `queue:work` and `schedule:work` or invoke `schedule:run` periodically.

## Business modules {#business-modules}

Install business modules on demand. See [CMS models, drafts and sections](cms.md), [Blog](blog.md), [Forum](forum.md).

### Action forms and permissions {#action-forms}

Each time you open an action, the form uses the same defaults as a new record or child row. `.initial_option("local")` selects the available option and `.checkbox()` starts at `false`. Cancel discards edits. If you hide a field with `.only_when_required()`, the form clears its payload value to `null`. API clients must send required parameters themselves, including a required `false`.

For actions that rewrite the entire form, include their names in `Resource::EDIT_ACTIONS`. Admin checks action permission, update permission and scope, and read and write grants for all editable form fields. The module handles business validation and saves revisions inside the action. Localize the action and input with `actions.restore.label` and `actions.restore.fields.source_revision` under the module translation prefix.

## Personal profile {#profile}

Device management uses the [built-in sign-in settings](#login-methods). Signing out one device uses [conditional database session removal](../the-basics/session.md#conditional-session-removal). Signing out all other devices uses [session invalidation](../security/authentication.md#invalidating-sessions-on-other-devices).

With native database sessions, open the avatar menu → Signed-in devices. Choose **Sign out this device** on the target card and confirm your current password. Your current session and other unselected devices stay signed in. Sessions shared with another Guard have no individual sign-out button.

An independent client reads `device` from the target item in `GET /me/devices` and submits `{"device":"returned handle","current_password":"…"}` with a CSRF token to `DELETE /me/devices`. The handle is valid only in the session that fetched the list. It is not a session ID. Success returns 204, invalid input or password returns 422, and a missing target, mismatched handle or unsupported driver returns 404. Refresh the list after a 404. This operation ends the selected database session. It does not revoke separate API tokens or remember credentials issued by the host.

Select **Personal information** or **Change password** from the avatar menu. After login, read `data.password_update` from `GET /session`. If the value is `me/password`, send `current_password`, `password` and `password_confirmation` to `PUT /me/password` under the admin API prefix. The new password must differ from the current password, meet the configured minimum (6 characters by default) and fit in 72 bytes. A 204 response invalidates the current session. Sign in again. For a same-origin path starting with `/`, follow the host’s `user-password.update` flow instead. Hide the action when the value is null.

With the built-in password form, open the avatar menu → Signed-in devices. `GET /me/devices` returns only your own sessions. The first entry in `items` shows the current request IP and browser string (`agent`). With native database sessions, `listed=true` and other sessions appear in descending `last_activity` order (Unix seconds) after Guard identity and credential fingerprint checks. Other drivers return `listed=false` and only the current device. You can still sign out other devices. Browser strings are client-supplied, not proof of identity.

With the built-in password form, select **Sign out other devices** or send `{"current_password":"…"}` as JSON to `DELETE /me/other-sessions`. A wrong password returns 422. Success returns 204 and keeps the current session. Admin uses `auth.session` to reject stale credential fingerprints. Use the default skeleton’s `with_auth` session configuration or enable `auth.session_fingerprint_on_login` before login to cover devices that have not yet visited an admin page after signing in. This does not revoke API tokens or guarantee physical removal of session files.

Open your profile in the header to see your ID, name, email, roles, and effective permissions. With the default `users` session, call `GET /me/profile` for your profile and `GET /me` for effective permissions. When `editable` is `true`, send `{"name":"Alex"}` to `PATCH /me/profile` and expect 204. Names are limited to 100 characters. If Fortify is enabled or the host registers `user-profile-information.update`, the dashboard shows a read-only profile. Make changes through the host application.

The profile shows your own sign-in identifiers. Add the corresponding columns to the users table before listing `username` or `phone` in `admin.login_fields`. Only the name can be updated through `PATCH /me/profile`. When the host manages profiles and registers the `user.profile` page, follow `profile_url` to make changes there.

If the user model reports verification for the current address, `email_verified` indicates its status. With email verification enabled in the user starter kit, change your email in the host application, then return to your profile and follow `verification_url` to the verification page. Open the link sent to the new address. A link for the previous address will fail. Reopen your profile to check the verified status. Links are omitted when the corresponding pages are unavailable.

## Inspect the database schema {#schema-browser}

Only members with `admin.schema.view` can use this page, and only when `APP_ENV=local`. Add `schema_tables` to the existing settings in the application's `config/admin.rs`. No tables are registered by default. Register only tables whose column names, defaults, comments, indexes and foreign keys developers may inspect. Avoid tables with sensitive defaults or comments.

```json
{
    "schema_tables": {
        "blog": { "table": "blog_articles" },
        "tags": { "connection": "pgsql", "table": "blog_tags" }
    }
}
```

Open **Database schema**, pick a connection and table, and filter by column name. Under the admin API prefix, `GET dashboard/schema` lists registered entries and `GET dashboard/schema/blog` describes a table. Neither endpoint accepts SQL, connection or table query parameters or returns business rows. Foreign key targets are hidden unless registered on the same connection. Rebuild the configuration cache if used and restart long-running processes after editing the registry.

For a default connection entry, set `model` to an existing model and optionally set `module`. Members with `admin.generator.view` can then open the [generator](#generate) with these fields prefilled. Preview still validates the actual model. Writing source requires running the command manually.

## Generate an admin resource {#generate}

With `--module`, the generator joins the snake case module and model names with a dot to form the permission prefix. A `Report` model in `Blog` gets `blog.report`, while one in `Forum` gets `forum.report`. Application models keep the model name alone. The resource path defaults to the table name. Give each module a distinct path. If two resources share a table, write the resources by hand and scope their queries separately.

Resources and pages share one path namespace. Avoid built-in paths such as `branding`, `avatars`, `maintenance` and `pages`. Each resource needs a unique `ABILITY`. If registration fails, fix the declarations and corresponding permissions before rebuilding and restarting the service.

After compiling the `Article` model in `app/models/article.rs` and running migrations, inspect it with `./artisan model:show Article --json`. Run `./artisan make:admin-resource Article --generate` to create `ArticleResource` in `app/admin/resources/article_resource.rs` and register the modules and resource. The command preserves existing files. Omit `--generate` to start with just the ID field.

For a module, compile the Product model and run the Shop migration first. Then run `./artisan make:admin-resource Product --module=Shop --generate`. Edit `modules/shop/src/admin/resources/product_resource.rs` to limit `scope` by owner and declare `OWNER_COLUMN`. Use `before_validate` to trim the title and `before_save` to reject negative stock. Register a `Page` with `DASHBOARD_ORDER` in the module. Its inventory count must apply the same owner filter as the list. Grant access to this statistic separately. Rebuild and restart the application. Repeating the generation command leaves the customized file intact.

The generator supports top-level models with an auto-incrementing `id` on the default connection. Write a custom resource for models with global scopes or soft deletes. The generator compares model fields with database columns and skips hidden fields, common credentials, and unknown types. Writable fields come from `fillable`. Columns ending in `_id`, all columns in declared foreign keys (including composite keys), and status are read-only by default. Review relationships without constraints and configure authorized selectors explicitly. Review `FIELDS` and validation rules, then adapt `scope()` and `creating()` to your application. The generated `scope()` returns 403 until you implement your access rules. Pass `--global` only if users with the corresponding operation permission should have access to the whole table. An empty form disables creation and updates. Deletion has a separate permission.

Check `./artisan model:show Article --json` before generating a resource. If `connection` or `deleted_at` is set or `global_scopes` is nonempty, write `Resource::scope` explicitly and check how it selects the connection, restricts rows and treats deleted records. The generator also refuses these models during preview and with `--global`. It leaves existing files unchanged.

Rebuild and check `/articles` in `./artisan admin:openapi` before granting individual `article.*` permissions. The generated file registers the resource once through `openrust_admin::register_resource!`. Disabling Admin excludes the module from the application build.

Run `./artisan make:admin-resource Article --generate --exclude=author_id,status --dry-run` to preview module registrations and proposed source. Repeat `--exclude` to omit more columns. Unknown columns and the primary key are rejected. Short, printable column comments become labels. Nullable columns accept `null`.

In a local development checkout, enable Admin, set `APP_ENV=local` and grant `admin.generator.view`. Open **Developer tools → CRUD generator**. Enter the top-level model, optionally the module, then preview. The generator needs compiled models, migrated tables and the source tree. It shows eligible columns, the default connection and table, named relations, the permission prefix, files to register and the first conflicting line. Adjust exclusions or search columns and preview again. Clear all search columns to disable search.

The browser can download the candidate `.rs` file or copy the CLI command. The preview never writes the source tree or returns customized source. A downloaded file alone does not register the module. Check the copied command with `--dry-run` before running it locally. Complete the authorization scope and any relationship logic before granting access. The browser cannot select `--global`. Outside `local` the preview endpoint is unavailable. In API mode POST `{"model":"Article","exclude":["status"],"search":["title"]}` to `dashboard/generator` under the authenticated Admin API prefix with the session CSRF token. Run `./artisan make:admin-resource Article --generate --dry-run --json` for the same structured preview at the command line.

With `--generate`, the generated resource searches `title` and `name` when they are included as text fields. Use `--search=title,content` to replace these defaults or `--no-search` to disable search. You can repeat `--search`. Duplicate, hidden, excluded, unsupported and non-text columns cause the command to fail before it writes files. Review `SEARCH` when customizing `grid()`. Each search column must be in the grid.

Both `--generate` and `--global` inspect the live table. It must have a single auto-incrementing integer primary key named `id`. For a composite primary key, provide a separate unique record ID before exposing row actions. The default scaffold without either option still denies access until you implement `scope`.

Remove `--dry-run` to write the files. If the resource exists, the preview reports identical content or the first differing line without printing your existing source. Generation refuses to overwrite it. Merge the proposed changes into your customized resource manually.

### Generate pages, dashboard widgets and actions {#generate-components}

Use one PascalCase name with or without the Page, Widget or Action suffix. Each command works in the application or a business module.

```sh
./artisan make:admin-page Warehouse
./artisan make:admin-widget Restock --module=Shop
./artisan make:admin-action Approve --module=Shop --dry-run
```

The first command writes to `app/admin/pages/`. Module pages, widgets and actions live under `modules/shop/src/admin/{pages,widgets,actions}/`. Pages and widgets both use `Page::blocks`. Scope the data to the current request. After compiling, grant `admin.pages.warehouse-page.view` and `admin.pages.restock-widget.view` separately. A widget starts at position 100. Change `DASHBOARD_ORDER` to move it.

Remove `--dry-run` after reviewing conflicts. The generated action denies execution by default. Implement the handler and add the action to the target Shop resource as shown, keeping existing actions. Recompile and grant the resource’s `approve` permission where appropriate. For application actions the path starts at `crate::app::admin`.

```rust
const ACTIONS: &'static [openrust_admin::Action] = &[
    crate::admin::actions::approve_action::ACTION,
];
```

### Resource write hooks {#write-hooks}

Implement only the hooks you need on `Resource`. For creates, partial updates and Excel imports, the panel checks form fields and permissions before calling `before_validate` once per submitted field in form order. You can change only the current value. Validation and dictionary checks still apply. The blog trims article titles this way.

```rust
fn before_validate(_: &Value, _: Operation, field: &'static Field, value: &mut Value) -> Result<(), HttpError> {
    if field.name == "title" && let Some(title) = value.as_str() {
        *value = Value::String(title.trim().to_owned());
    }
    Ok(())
}
```

The resource connection owns the transaction. On creation, `creating` can set server defaults. The framework assigns the owner last. The async `before_save(actor, id, input)` hook receives read-only validated input and `None` for a new ID. Updates and deletions recheck scope and lock the row. The async `before_delete(actor, id)` hook can veto deletion.

Implement async `Resource::before_update_lock(actor, input)` to coordinate lock order across records. On a single update it receives validated input inside the transaction before locking the target row and checking its revision. Row access has yet to be confirmed. Only lock shared resources within the current account’s scope. An error rolls back the transaction. Creation, deletion and actions without an update skip this hook. See [CMS relations](cms.md#relations).

For a synchronous edit action, implement async `Resource::action_patch(actor, id, action, parameters)` to read an immutable snapshot accessible to the actor. Returning `Ok(Some(json))` before the transaction applies field validation and update locking. After scope and revision checks and `before_action`, Admin saves relations and children before invoking the action handler. Handler errors roll back the entire write. The default `Ok(None)` leaves writes to the action. Tree resources cannot return patches. See [CMS draft restoration](cms.md#restore).

Declare synchronous bulk edits in both `EDIT_ACTIONS` and `BULK_ACTIONS`. Admin requests each patch in primary key order and saves the batch in one transaction. Keep the callback free of side effects such as sending notifications before the transaction. [Move drafts to a category](blog.md#move-category)

Override `Resource::insert_error(error: openrust::database::DatabaseError) -> openrust::http::HttpError` to translate a database error from a parent row insert. The default preserves the error. The CMS model resource returns 409 for a unique key race during creation. The hook does not intercept validation, updates or child writes. The transaction still rolls back, including preceding rows in the same import. Never expose raw database errors.

Use async `after_write(&Change, &mut openrust::database::Transaction)` to record revisions or durable work on the same connection. An error rolls back the entire write, including other rows in an import. Async `after_commit(Change)` runs in write order after the outermost commit. Read `actor`, `id` and `operation` from `openrust_admin::Change`. Use this hook for local refreshes. Interrupted callbacks are not replayed. Tree resources use the same write hooks. Custom actions use a separate transaction managed by the resource dispatcher.

In your provider’s `boot` method, call `openrust::support::facades::Event::listen` with `openrust_admin::ResourceChanged::NAME`, your listener and `openrust::events::Delivery::Sync`. Use `event.downcast_ref::<openrust_admin::ResourceChanged>()` in the listener. Match `resource` against the resource path (for example, `blog-articles`) before reading `change.actor`, `change.id` and `change.operation`. Check authorization when reading the record again.

Admin dispatches each event after that record’s `after_commit` finishes. A rollback emits no event. The framework reports listener errors and keeps the successful response. Slow listeners delay the response and interrupted processes cannot replay these events. For durable work, record the job within the transaction and make retries idempotent.

Row and bulk actions also run the write hooks. After checking every target’s scope, state and version, Admin calls `before_action(actor, id, action, values)` in ID order with the validated parameters. A rejection prevents all handlers from starting. After each successful handler, `after_write` receives `Operation::Action(name)` in the transaction. If a later write fails, the whole batch rolls back and `after_commit` does not run. On success, commit hooks run in the same order.

Keep external effects out of validation and transaction hooks. Capture one revision in one place. Blog’s `restore` handler records its source revision and skips the generic revision capture for that action.

Override `Resource::display` to format a readable column in the list and detail views. It receives only the field definition and its non-null value. Return `None` for the built-in format. The response keeps the original field and includes custom text under `$display`. Do not send this read-only property when saving. Search, sorting, editing and exports keep the original value. Avoid queries inside the callback.

```rust
fn display(field: &openrust_admin::Field, value: &serde_json::Value) -> Option<String> {
    (field.name == "pieces").then(|| format!("× {value}"))
}
```

When Activitylog is enabled, request a record with `?blocks=1` to show its recent operations alongside application blocks. The optional `history` array requires access to this record and `admin.audit.view`. It contains up to 20 successful requests, newest first. Each item includes the event, time, actor ID, status and optional action. Batch operations share one entry without exposing the other IDs. HTTP 202 confirms submission only. Check the batch receipt for completion. Failed attempts stay in the audit log.

### Moving owned resources in trusted processes {#owned-transfer}

`openrust_admin::transfer::export_owned::<R>(actor, id).await` reads the actor’s own form data for creating another record, omitting parent and child IDs. The resource must declare ownership and support export. The actor needs full read access. `openrust_admin::transfer::import_owned::<R>(tx, actor, data).await` returns the new ID and reuses import and create permissions, validation, relation writes and transaction hooks. Call it inside `tx.scope` on the resource connection. Roll back on failure and commit on success. Only trusted commands or jobs should supply the actor. Never accept the actor ID directly from an external request. See [importing drafts](blog.md#archive).

### Queue work in the resource transaction {#durable-resource-jobs}

Borrow the active transaction in your `impl Resource` to queue the article ID on the same database connection. Keep existing hook logic such as saving revisions. The job and the article commit together. An error rolls back both.

```rust
async fn after_write(
    change: &openrust_admin::Change,
    tx: &mut openrust::database::Transaction,
) -> Result<(), openrust::http::HttpError> {
    use openrust::{queue::{DispatchOptions, Payload}, support::facades::Queue};

    if change.operation == openrust_admin::Operation::Create {
        Queue::manager()?
            .dispatch_in_database_transaction(
                Payload::new("articles.index", change.id)?,
                DispatchOptions {
                    connection: Some("database".into()),
                    queue: Some("indexing".into()),
                    ..Default::default()
                },
                tx,
            )
            .await?;
    }
    Ok(())
}
```

Register the `articles.index` handler with `Queue::register` in your provider’s `boot` method. Run `./artisan queue:work database --queue=indexing`. Recheck the article state in the handler and make writes idempotent using a business key. Inspect failures with `./artisan queue:failed`, resolve the cause and run `./artisan queue:retry <uuid>`. This method requires a database queue on the same connection as the business tables. Other drivers return an error. For another database or an external queue, use the [transactional outbox](../digging-deeper/queues.md#transactional-outbox).

## Display related fields {#relations}

Blog drafts and forum topics use this read-only relationship. Lists, detail pages and exports show the permitted author name. Requests that supply `author` or `author_id` on create or update fail with 422. Changes to a user name apply on the next read without creating a new content revision.

To show author names in the list and detail views, replace `author_id` in `FIELDS` with `Field::new("author", "Author")`. Declare the relationship in `impl Resource`. This example lets users see only their own name.

```rust
const BELONGS_TO: &'static [openrust_admin::BelongsTo] = &[openrust_admin::BelongsTo {
    field: "author",
    foreign_key: "author_id",
    display: "name",
    scope: |actor| Ok(Db::table("users")?.r#where("id", "=", actor.as_i64().ok_or_else(|| openrust::abort(403))?)),
}];
```

Each relationship loads distinct integer foreign keys in one query per page. If an author is missing or out of scope, the article remains visible with `author` set to `null`. Related fields are read-only and cannot be searched, sorted, or filtered. Adapt the relationship's `scope` to your application's permissions.

## Choose related records within the current scope {#relation-selects}

Run `./artisan module:migrate Blog --force` and grant authors list access to blog categories and tags. Create entries in each menu before opening a draft. Categories form a tree. A draft takes one category and up to twelve searchable tags. The following declaration belongs inside the `Resource` implementation in `modules/blog/src/admin/resources/articles.rs`.

```rust
const SELECTS: &'static [openrust_admin::RelationSelect] = &[
    openrust_admin::RelationSelect::new::<super::categories::Categories>(
        "category_id", "Category", "name", openrust_admin::Link::BelongsTo,
    ).filterable(),
    openrust_admin::RelationSelect::new::<super::tags::Tags>(
        "tag_ids", "Tags", "name",
        openrust_admin::Link::BelongsToMany {
            table: "blog_article_tag", parent: "article_id", related: "tag_id", max: 12,
        },
    ).filterable(),
    openrust_admin::RelationSelect::media(
        "cover_id", "Cover", openrust_admin::MediaKind::Image, 1,
    ).thumbnail(),
    openrust_admin::RelationSelect::media(
        "attachment_ids", "Attachments", openrust_admin::MediaKind::File, 8,
    ),
];
```

Call `.thumbnail()` on a single image or avatar to show it in paginated lists and trash. Each column loads references and visible, owned media in batches. Missing or inaccessible images have no ID in the response. Files, multiple selections and tree tables reject this option.

For two linked single selections, define the parent first and call `.depends_on("category_id", "parent_id")` on the second `BelongsTo` selector. Both columns on the edited record must hold nullable integer IDs. The second argument names a public integer column in the target grid. For example, selecting a category restricts the subcategory choices to its direct children. Send `?source=42` to the dependent options endpoint. Search, pagination, table selection and ID lookups use the same constraint. The form clears the second value when the parent changes.

The server rechecks the pair inside the write transaction. PATCH may send just one field if the resulting pair is valid. When changing the parent, clear the child with `null` or provide a matching child. The client cannot supply the column name. Linked selectors support one level, without a separate list filter on the second field.

Use `RelationSelect::media` with `MediaKind::Image`, `Avatar` (one round portrait) or `File`. The Blog draft stores `cover_id` as an ID or `null` in the API and `attachment_ids` as up to eight unique IDs in ascending order. Use a limit of 1 for one file or 2–100 for multiple files. These fields use the media library’s reference table and need no columns on the article. Keep the resource path and field name stable. Their combined length must not exceed 76 characters.

Use `RelationSelect::media_snapshot::<R>` in the save transaction to capture the author’s file IDs and names. Lock the entry during review and call `sync_publication::<R>` in the same transaction to replace live references. Pass an empty collection on withdrawal. Check visibility, the current revision and approved file IDs before calling `download_published::<R>` with the original author’s ID. See [CMS downloads](./cms.md#downloads).

[Forum attachments](./forum.md#attachments) follow the current record. For a custom write, authorize the business operation and media selection first. Call the file selector’s `attach_files::<R>` in the transaction that creates the record. Pass up to 100 authorized record and author ID pairs to `linked_files::<R>`. Recheck business permissions on every download before calling `download_linked::<R>`. Keep publication snapshots for resources with separate draft and published versions.

For a `MediaKind::Image` gallery, `RelationSelect::published_image::<R>` returns a PNG up to 1024 pixels on the longest side. Authorize the public revision first. Gallery images and original downloads use separate fields. See [CMS product galleries](./cms.md#catalog).

Grant `admin.media.view` to link the operator’s own files and `admin.media.upload` for new uploads. Uploads enter the private library immediately, even if you cancel the draft. Saving the draft updates its references in the same transaction. Moving the draft to trash preserves them. Removing a link or permanently deleting the draft releases that reference and keeps the file. The brand URL never publishes an image on the strength of a draft reference. Reusing a public branding asset does not make it private.

When the target resource declares a `Tree`, the category picker loads one level at a time.
`GET /blog-articles/options/category_id?parent=0` returns the roots. Pass the ID of a visible
category to load its children. Select the name to assign a category, the arrow to browse its
children, or a breadcrumb to go back. `has_children` counts only visible children. Typing a
search term searches across levels. API clients can omit `parent` for a flat paginated list
or combine it with `search` to filter just one level. Missing and inaccessible parents both
return 404. Tags reject `parent` with 422.

Fetch `GET /blog-articles/options/tag_ids?search=Rust&page=1&per_page=20` to get `id` and `label` in `data` and pagination in `meta`. Editing options require article list access plus create or update access. Article details include selected labels in `related`. When the target list or any selected item is inaccessible, the entire group of IDs and labels is omitted. Leave those fields out of edits.

Call `.filterable()` on a relation selector to let readers filter a flat resource by one target ID per relation. Use `GET /blog-articles?related[category_id]=2&related[tag_ids]=5` to find articles in that exact category with that tag. The list, trash and export apply both conditions together with the current record scopes. An inaccessible or missing target matches nothing. Unknown or unreadable relations and invalid IDs return 422. For filter options, request `GET /blog-articles/options/tag_ids?filter=1&id=5`. Omit `id` to browse. This requires access to both lists and read access to the relation. It grants no editing rights.

Use `.filter_only()` in place of `.filterable()` for a many-to-many relationship managed by dedicated actions. It exposes candidates and a filter. Resource forms cannot update the relation. Deleting the parent leaves the links intact, so the module must enforce its own deletion rules. A tree response keeps the complete visible hierarchy and marks direct matches in `matched_ids`. The client includes ancestors for context. See [filtering by moderator](forum.md#boards).

Send `{"versions":{"7":3},"category_id":2,"tag_ids":[5,9]}` to `PATCH /blog-articles/7`. Omission preserves a link. Use `null` to clear the category and `[]` to detach all tags. Tags form a set. Duplicate, excessive or inaccessible IDs return 422. Missing grants return 403. Detach references before deleting a category or tag. Restoring a text revision keeps current links.

Declare a version column on the parent and use an unprotected text column from the target grid. The foreign key must be nullable. A pivot holds two positive integer keys with a unique pair and a reverse index. Writes share one connection and apply only the differences. Use [ordered child rows](#child-rows) for line items carrying prices or other attributes.

Use **Choose from table** next to a selector to compare names and IDs. Search across levels or select across pages. The dialog shows the selection count and limit. Cancel discards the selection changes. Confirm updates only the form. Save the record to persist the links. If loading fails, retry in place.

### Use a resource from another module {#cross-module-select}

To reuse Blog tags in Shop, add `module-blog = { path = "../blog" }` to `[dependencies]` in `modules/shop/Cargo.toml`. Include `"blog"` in the root `shop` feature alongside `"admin-api"` and `"dep:module-shop"`. Keep the dependency in that direction. In the product resource, use `RelationSelect::new::<module_blog::TagResource>` with `tag_ids`, the display column `name` and `Link::BelongsToMany`. The selector uses the Blog owner scope and `blog.tag.view_any`. Register the resource only once in Blog.

Let Shop own the `shop_product_tag` migration. Migrate products and tags first. Reference `products.id` and `blog_tags.id` through `product_id` and `tag_id` with immediate foreign keys and no cascading deletes. Make the pair unique and index the reverse order. Keep foreign key enforcement enabled. Deleting a referenced tag returns 409. Remove the link before retrying. Deleting a product removes its links and keeps the tags. A failed physical delete rolls back changes to child rows and links in the same transaction.

## Search multiple columns {#column-search}

Use `const SEARCH: &'static [&'static str] = &["title", "summary"];` inside `impl Resource`. The default empty slice disables keyword search. Declare each text column once and include it in the grid. Trees can only search their label. Relation display names cannot be search columns.

`GET /blog-articles?search=Rust` matches the title or summary. The server groups those alternatives inside the current user's record scope, then applies filters and pagination. The trash and spreadsheet export use the same search rule. Hidden fields cannot affect matches or totals. If no searchable column remains, omit `search` or the endpoint returns 422. The keyword accepts up to 512 bytes and uses the database's LIKE pattern semantics for `%` and `_`.

Use `GET /blog-articles?match[title]=Rust&match[summary]=Guide` to require both a title containing Rust and a summary containing Guide. Each term follows the same LIKE and 512-byte rules as `search`. These conditions combine with global search, filters and ranges. Unlisted or unreadable search columns return 422. The non-tree grid shows individual inputs when two or more search columns are visible.

Column keywords must all match by default. Append `&match_mode=any` for titles containing Rust **or** summaries containing Guide. Global search, category filters, ranges and account scope still apply together. Switching modes clears the selection across pages. Exports use the same criteria. Supply `match_mode` (`all` or `any`) only with at least one column keyword.

With view permission, double-click a table cell or focus **View** and press Enter or Space to open the record. On narrow screens, **View** appears before the data columns. Press Esc to close the drawer without losing filters or pagination. The trash has no detail action.

Declare `const INLINE_EDIT: &'static [&'static str] = &["title"];` to edit an article title in the grid. Forum topics use the same editor for the topic type. Use a versioned, non-tree resource and fields present in both the grid and form. Text areas and conditionally required targets are excluded. The schema lists fields under `inline_edit` only for users with view, update and field read/write access. Click the pencil to edit, or press Esc to cancel. Saving submits only that field and the row version. Validation errors appear beside the input. On a version conflict, copy the draft before refreshing and comparing the new value.

For a non-nullable boolean, use `Field::new("priority", "Priority").checkbox().writable("required|boolean:strict")` and explicitly add `"priority"` to `INLINE_EDIT`. The grid switch sends the field and current row version through the update endpoint. It keeps showing the saved state while the request is in flight. If validation fails or someone else has edited the record, review the form or refresh before retrying. The trash and read-only grids do not expose the switch.

While an input method is composing text, Enter and Esc do not submit the resource form, advance a step or cancel an inline edit. After composition ends, press Enter to save the inline edit or Esc to discard it.

Declare `const RANGE_FILTERS: &'static [&'static str] = &["id"];` in `impl Resource`. Use `GET /blog-articles?min[id]=20&max[id]=40&search=Rust` to match IDs 20 through 40 inclusive. Either bound can be omitted. Equal bounds select one value. Non-tree grids support readable integer and date columns. Use signed 64-bit decimal integers without extra leading zeros. For dates, declare `visited_on` as `FieldType::Date` and add it to `RANGE_FILTERS`. Supply `YYYY-MM-DD` bounds. For example, `min[visited_on]=2024-02-01&max[visited_on]=2024-02-29` includes all of February. Undeclared or inaccessible columns, overflow and reversed bounds return 422. The list, trash and export share the same conditions. Saved filters retain the bounds.

Drag the divider at the end of a resource column heading to resize it. You can also
focus the divider with Tab and use the arrow keys in 16-pixel steps. Double-click
the divider or press Delete to reset that column. Custom widths are limited to 80–800
pixels and saved in this browser per admin path, account, and resource. They are
not included in shared links.

## Restrict an action by record state {#action-states}

Inside `impl Resource`, restrict a registered publish action to drafts. Use a publicly readable text column in the grid. Declare at most one condition per action. Any listed value qualifies. The built-in UI hides unavailable row actions and requires every selected row across pages to qualify for a bulk action. After checking permissions and scope, the API locks each record and checks its current state. A mismatch returns 404 and cancels the whole batch. Version checks, field permissions and business validation still apply.

```rust
const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
    action: "publish",
    field: "status",
    values: &["draft"],
}];
```

For independent clients, `admin:openapi` exports `x-admin-action-state` on both operations. Read `field` and `values` without requesting a UI schema.

Row and detail actions use the same checks. Deleting the last record on a page returns to the last available page.

Use **Saved filters** to name up to ten searches, filters or sort orders. The browser stores them separately for each account, admin path, resource and trash view. Avoid saving sensitive terms on shared devices. Applying a saved filter starts at the first page. Unavailable fields disable the entry. Delete obsolete entries with the trash button.

## Presenting a record action {#action-display}

For a registered `restore` action, add the following to `impl Resource`. The grid and detail view use the same description. With parameters it appears above the action form. For actions without parameters it appears in the confirmation prompt. When the resource has a translation prefix, use `actions.restore.confirmation` under that prefix. Use a built-in icon key such as `history` or `tags`.

`on_edit` offers the action for a saved record until the editor changes. Save or discard your edits before restoring a revision. `EDIT_ACTIONS` separately enforces write access. The API still checks permissions, state, version and input. Add `BULK_ACTIONS` to offer the action for selected records in the toolbar.

```rust
const ACTION_DISPLAY: &'static [openrust_admin::ActionDisplay] = &[
    openrust_admin::ActionDisplay {
        action: "restore",
        icon: Some("history"),
        confirmation: Some("Restore the title, summary and body from this revision."),
        on_edit: true,
    },
];
```

Implement `action_destination` to open another resource list after a successful synchronous action on one record. Blog drafts use the example below for review submissions. Return a registered resource’s `PATH`. The default is `None`. A session request receives the optional `data.redirect_resource` only if the user has the destination’s `view_any` permission. The panel keeps the current prefix and locale and checks access again on the destination page. Failed, bulk and queued actions do not navigate.

```rust
fn action_destination(action: &str) -> Option<&'static str> {
    (action == "submit").then_some(super::Reviews::PATH)
}
```

## Form sections {#form-sections}

Group fields, selectors and child tables by name in `impl Resource`. Ungrouped controls follow the sections in their original order.

```rust
const FORM_SECTIONS: &'static [openrust_admin::FormSection] = &[
    openrust_admin::FormSection::new("basics", "Article details", &["title", "summary"]).columns(2),
    openrust_admin::FormSection::new("organize", "Categories and tags", &["category_id", "tag_ids"])
        .columns(2)
        .collapsible(),
];
```

Details reuse form sections by default, keeping fields, relations and child tables that the current account can read. Read-only values can appear in details even when absent from the editor. Override `DETAIL_SECTIONS` for a different arrangement or use `Some(&[])` for a flat view. The example requires `id` and `title` in `detail()`. Ungrouped fields remain visible. Use field permissions to restrict access.

```rust
const DETAIL_SECTIONS: Option<&'static [openrust_admin::FormSection]> = Some(&[
    openrust_admin::FormSection::new("identity", "Record information", &["id", "title"]).columns(2),
]);
```

`columns` accepts 1 through 4. Narrow forms use fewer columns. The `collapsible()` option provides a keyboard toggle. Focusing a validation error opens its section. Section names and control references must be unique and controls must exist on the form. Empty sections disappear after permission checks. Set `TRANSLATIONS` and use relative keys such as `sections.basics` to localize titles.

Choose a layout for each operation. The default is `Sections`. For a lighter separator, use `Dividers` as in the forum. If omitted, `EDIT_LAYOUT` follows `CREATE_LAYOUT`.

```rust
const CREATE_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Steps;
const EDIT_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Tabs;
```

`Steps` checks the current group before moving forward. It keeps changes in memory until you save the entire form. Ungrouped controls appear on the last step. `Tabs` keeps all inputs mounted and selects the tab containing the first error when you submit. These layouts require two visible groups. The server validates the full request regardless of layout. Confirm before leaving a modified drawer. Browser prompts for unsaved pages depend on the browser and user interaction.

Use **Full screen** on a standalone editor to hide navigation while keeping your draft. Toggle it again to return to the workspace.

## Require a field conditionally {#linked-fields}

Declare the delivery method and address in the same form. Shipping and courier delivery require an address. For pickup, send `null` to clear it.

```rust
Field::new("delivery", "Delivery").writable("required|string|in:pickup,ship,courier"),
Field::new("address", "Address").writable("nullable|required_if:delivery,ship,courier|string|max:255"),
```

When `PATCH` includes only `delivery`, Admin reads the stored address while locking the record. If the new method requires an address and the stored value is empty, the response is 422 with `errors.address`. Clearing only the address also checks the stored method. Values read for validation stay out of the write and save callbacks. Both fields must belong to the same form and neither can be a protected column. Child rows evaluate their own conditions.

Independent clients can read `x-admin-required-if` on write properties. Each pair names a field and one matching value. Any match makes the input mandatory. Create schemas also include `allOf`. Partial updates depend on the current record on the server.

## JSON and plain code {#code-controls}

Use a text column. Send JSON as a string containing the document, including its quotes where applicable. An object or array passed directly as the field value is rejected. The server checks syntax without interpreting the document. Code is displayed as text. The editor has no execution, template or HTML preview step.

The editor keeps the source text. The read view only indents small JSON documents if the formatter can preserve their tokens. Long documents, duplicate keys, large numbers that would round and malformed stored text fall back to the source. Set length limits and field permissions explicitly. Do not put credentials in these fields.

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("formatted", "Description").rich_text().writable("nullable"),
    Field::new("settings_text", "Settings").json().writable("nullable|max:3000"),
    Field::new("snippet", "Snippet").code().writable("nullable|max:2000"),
];
```

Use a text column for `.rich_text()`. The editor loads on demand. Store a JSON string containing a complete Quill Delta such as `{"ops":[{"insert":"OpenRust","attributes":{"bold":true}},{"insert":"\n"}]}`. Only text, bold, italic, underline and strike are supported. End with an unformatted newline. Paste inserts plain text. Use the media picker for files. The server rejects blank documents, embeds, links and edit instructions. The limits are 65,535 UTF-8 bytes and 1,024 operations. Send `null` to clear a nullable field.

For two date columns, use `Field::new("leaving_on", "Departure").kind(FieldType::Date).after_or_equal("visited_on").writable("nullable")` on the end. Choose two writable fields of the same type within a form or child row. Use `Date` for dates, `Time` for clocks on the same day (`HH:mm:ss`), or `UtcDateTime` for UTC instants. Use UTC instants for periods spanning midnight. Use a plain, always visible start field. Neither field can be permission-restricted individually. The end picker follows the start without changing existing input. An end requires a start and can equal it. Clear a nullable end before clearing the start, or submit both as `null` when allowed. A single-field PATCH checks the other column under lock. OpenAPI exposes the start key as `x-admin-after-or-equal`.

Use `Field::new("keywords", "Keywords").tags(8).writable("nullable")` for free tags or `.multi_select(2, &[("pdf", "PDF"), ("epub", "EPUB")])` for fixed choices. Both use an ordered array of unique strings. Use `.key_value(8)` for ordered pairs such as `[["lang","en"],["note",""]]`. Repeated keys fail validation even if their values differ. Use a related resource for database records.

For a sequence of short instructions, use `Field::new("instructions", "Steps").repeater(8).writable("nullable")`. Each row holds one line of up to 500 characters. Add, edit, move or delete a row and save the list in display order. Blank rows, duplicate lines and control characters fail validation. Case matters. Store multiple columns or independently identified records in a child table with `HAS_MANY`.

For two searchable lists, use `Field::new("formats", "Formats").transfer(2, &[("pdf", "PDF"), ("epub", "EPUB"), ("txt", "TXT")]).writable("nullable")`. Move up to two items to the selected side. The API accepts the same array of unique keys as `multi_select()` and rejects unknown or duplicate keys.

Choose a limit from 1 to 100. By default HTTP input is trimmed before validation and empty strings become `null`. Keys and tags must be non-empty, case-sensitive and at most 100 characters without surrounding whitespace or control characters. Pair values accept `null` or up to 500 characters. Use a text column. Compact JSON is limited to 16,000 bytes. HTTP and hooks use arrays directly. Excel cells hold JSON text. Omit a field to keep it, send `[]` to empty it, or `null` for a nullable column. Keep search, sorting and scalar filters off these fields.

Use `Field::new("origin_code", "Source").hidden("backoffice")` for a constant on create. The server supplies a missing value and rejects different values or any attempt to patch it. Metadata exposes this value. Never use it for secrets or authorization. Use 1 to 255 bytes of trimmed text without control characters. Keep it in the parent form only, outside sections, conditions, grids and details.

For an optional write-only business password use `Field::new("password", "Password").password()`. Include it in `PROTECTED_FIELDS` and the form, omit it from custom grids and detail views, and keep spreadsheet import disabled. The form omits a blank input to preserve the stored hash on edit. The API rejects explicit empty values. Admin applies its password policy and a 72-byte limit, then uses the framework `Hash` service. The password stays out of input hooks, lists and detail responses. Size the column for a password hash. Use account endpoints for account password changes, recovery and session revocation.

Use `Field::new("mobile", "Mobile").mobile().writable("nullable")` for a telephone number and `.id_card()` for an 18-character Chinese resident ID. Declare both in `PROTECTED_FIELDS` and keep them in the form and detail view. The default grid and export exclude these fields. Custom `grid()` implementations must exclude them too. Grant read and write access separately. Users without read access receive no detail value. A phone number takes an optional `+` and 7 to 15 digits. The ID control checks syntax, birth date and check digit (uppercase `X`). It does not verify geography or identity. These controls do not encrypt stored values. Collect only what you need and review storage, history, logging and backups.

Use `Field::new("shade", "Color").color().writable("nullable")` for an RGB color in a seven-character column. Choose a color or type a value such as `#fF12ab`. The text keeps its original case. Clearing an optional color sends `null`. A required brand color cannot be cleared. The API rejects short codes and alpha channels.

## Integer sliders and ratings {#integer-controls}

`slider(-10, 10)` accepts integers from −10 through 10. Set the lower bound below the upper one. Use the number input for an exact value, including zero. A blank input means no selection even when the slider rests at its lower bound. `rating()` accepts one through five stars. Select the same rating again to clear it. Set `nullable` to allow clearing or `required` to require a selection. Both controls use integer columns and reject strings, fractions and out-of-range numbers.

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("weighting", "Weighting").slider(-10, 10).writable("nullable"),
    Field::new("stars", "Rating").rating().writable("nullable"),
];
```

## Exact amounts and percentages {#decimal-controls}

Use text columns for exact input. Supply decimal strings with the declared number of places, for example `"900719925474099312345.60"`. Sending a JSON number, scientific notation or an incorrect number of places fails validation. Percentages run from `"0.00"` to `"100.00"` for two places. Money uses a fixed three-letter uppercase code. Neither the currency nor the percent sign is part of the value.

The same inputs work on child records. Choose a column length and validation rules suitable for the business limit. The API describes scale, unit and bounds through `x-decimal-places`, `x-currency` and `x-percent`. Plain text sorts lexically, so these controls reject `.sortable()`. Use a separate numeric projection for ordering or arithmetic.

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("weight", "Weight").decimal(5).writable("nullable"),
    Field::new("cost", "Price").money("CNY", 2).writable("nullable"),
    Field::new("progress", "Completion").percent(2).writable("nullable"),
];
```

## Dates, times and UTC instants {#temporal-controls}

Pick the field type by meaning. `Date` stores a calendar day (`2024-02-29`), `Time` a clock reading (`09:30:00`) and `UtcDateTime` an instant in UTC (`2024-02-29T09:30:00Z`). The UTC editor shows UTC explicitly. Changing the browser time zone never shifts the entered value. For this control, supply seconds and a literal `Z`. Convert other offsets before submitting. Fractional seconds are rejected.

In a browser with native Temporal support, choose the globe beside UTC to enter a date and time in your local zone or another IANA zone. Confirm the UTC preview or cancel without changing the field. A skipped time cannot be confirmed. Choose an offset for a repeated time. Direct UTC input remains available. The field stores only the UTC instant. Store the zone separately for recurring schedules.

Use string columns of lengths 10, 8 and 20 respectively. The same controls work in child rows. Clearing a nullable field sends `null`. These controls validate their formats on the server.

```rust
use openrust_admin::{Field, FieldType};

const FIELDS: &[Field] = &[
    Field::new("visited_on", "Day").kind(FieldType::Date).writable("nullable"),
    Field::new("alert_time", "Reminder").kind(FieldType::Time).writable("nullable"),
    Field::new("verified_at", "Verified at").kind(FieldType::UtcDateTime).writable("nullable"),
];
```

## Radio buttons and checkboxes {#field-controls}

Use `Field::new("glyph", "Icon").options(&[("roles", "Roles"), ("settings", "Settings")]).icon_picker().writable("nullable")` to pick a workspace icon. Users search by label. The form submits the option key or `null` when cleared. Declared keys without a matching icon use a generic symbol. The server rejects undeclared keys.

Use `tree_select()` for a searchable tree or `cascader()` to choose one level at a time. Declare the fixed text options first, then pass pairs of child and parent keys. Every key without a parent is a root. The tree can have up to 32 levels. The registry rejects unknown keys, repeated parents for a child, cycles and dynamic dictionary bindings. Users can choose any node. Requests and stored records contain one option key, such as `design`. Use `RelationSelect` for choices that require record permissions.

For a service region, replace `.cascader(...)` below with `.region(...)`. Supply a maintained list of codes, labels and child-to-parent pairs. Only leaf codes are valid for initial values, submissions and exact filters. Keep leading zeroes by using strings. OpenAPI lists accepted codes in `enum` and includes the full hierarchy in `x-admin-region-options` and `x-admin-control.region`. The package ships no geography dataset.

```rust
use openrust_admin::Field;

const CATALOG: Field = Field::new("catalog", "Catalog")
    .options(&[("books", "Books"), ("art", "Art"), ("design", "Design")])
    .tree_select(&[("art", "books"), ("design", "art")])
    .writable("required");

const MARKET: Field = Field::new("market", "Market")
    .options(&[("cn", "China"), ("zj", "Zhejiang"), ("hz", "Hangzhou")])
    .cascader(&[("zj", "cn"), ("hz", "zj")])
    .writable("nullable");
```

Use `radio()` for a short set of fixed text choices. The form shows their translated labels and submits the original keys. Existing dictionaries can disable a choice without changing its stored value. Use `checkbox()` for a two-state boolean. A new record or child row starts unchecked. An unchecked box submits `false` when the form is saved.

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("kind", "Source")
        .options(&[("web", "Web"), ("book", "Book")])
        .radio()
        .initial_option("web")
        .writable("required|string"),
    Field::new("visible", "Visible").checkbox().writable("required|boolean"),
];
```

The default controls remain a dropdown for choices and a switch for booleans. An empty option list, a radio group without choices or a nullable checkbox fails registration. The control changes presentation only. Independent clients can keep sending the same JSON keys and booleans. See the Blog reference source and the Admin appearance settings for examples.

## Edit child rows in the parent form {#child-rows}

For articles and topics sharing a child table, set `foreign_key: "parent_id"` on both `HasMany` declarations. Set `morph: Some(("parent_type", "article"))` for articles and `morph: Some(("parent_type", "topic"))` for topics. Use stable tags that are distinct under the database collation. Include `parent_type, parent_id, position` in the unique index.

The server scopes reads and writes by type and parent ID. Send only declared fields and include the child `id` when editing an existing row. The type, parent ID, position and ID columns are reserved even if the field name uses different capitalization. Soft deletes keep the rows. Permanent deletion removes only rows for that parent and type.

Adding a row moves focus to its first visible control. Details and expanded rows show child records in saved order, with labels beside each value on narrow screens. More than ten records are paged locally. Paging makes no extra requests and does not limit the rows submitted by the editor.

Drag the handle beside a row number to change the order. With the keyboard, focus the handle, press Space, move with Up or Down and press Space again to drop. You can also use the move buttons. The child ID, values and temporarily hidden inputs move together. The order is persisted when you save the parent.

Use a big integer for the position column. Saved positions start at zero and have no gaps. You can add a unique index on the parent key and position. Include the type column for a polymorphic relation. Reordering temporarily uses higher positions in the same transaction, so allow values beyond the form limit. If stored rows exceed `max`, reading details or replacing the array, even with `[]`, returns 409. Review all rows or adjust the limit before editing.

Declare `HAS_MANY` on a versioned resource for a small ordered set of rows owned entirely by the parent. After enabling Blog, run `./artisan module:migrate Blog --force` and open the draft editor. The examples show the resource declaration and a `PATCH /blog-articles/7` payload.

```rust
const HAS_MANY: &'static [openrust_admin::HasMany] = &[openrust_admin::HasMany {
    name: "references",
    label: "References",
    table: "blog_references",
    foreign_key: "article_id",
    position: "position",
    morph: None,
    max: 20,
    fields: &[
        openrust_admin::Field::new("title", "Name").writable("required|string|max:160"),
        openrust_admin::Field::new("kind", "Source")
            .writable("required|string")
            .options(&[("web", "Web"), ("book", "Book")]),
        openrust_admin::Field::new("url", "URL")
            .kind(openrust_admin::FieldType::Url)
            .only_when_required()
            .copyable()
            .writable("nullable|required_if:kind,web|max:1024"),
    ],
}];
```

Blog references use `.only_when_required()` with `required_if:kind,web` to show the URL only
for web sources. Switching to a book and back preserves unsaved input. Saving a book sends
`url: null`. Independent clients should also clear the value when switching types. An
inapplicable URL returns 422. When a PATCH includes only one side of a parent form condition,
the server validates against the other value on the locked row without clearing it.
Using `required_if` alone keeps the field optional in other cases.

Use this on a nullable field with no initial value in a parent, child or action form. Reference a writable text or textarea field on the same form. Any matching `required_if` rule shows the field and makes it required. With `nullable|required_if:delivery,ship,courier|required_if:urgent,yes|string`, shipping or urgency requires an address. Partial updates read omitted sources and targets under lock without passing their stored values to write hooks. List each value only once per source. Visibility does not grant or revoke access.

For boolean or integer triggers, set the source type and use `boolean:strict` or `integer:strict`. For example, declare `Field::new("priority", "Priority").checkbox().writable("required|boolean:strict")` and an integer `pieces` field. With `.only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string")`, a note is required for a priority order or exactly 10 or 20 pieces. Send JSON booleans and integers. Use `true` or `false` and canonical decimal integers in rules, without leading zeros, within the JavaScript safe integer range. The OpenAPI conditions use the same JSON types.

Set `FieldType::Email` or `FieldType::Url` on a form or child field. The type adds server-side
string and format validation. Use `.writable("required|max:254")` for presence and length.
URLs must be absolute HTTP or HTTPS addresses. Add `.copyable()` to show a copy button in
the list and details, for example `Field::new("title", "Title").copyable()`. Copy uses the
authorized display value. Plain text fields do not generate links.

```json
{
  "versions": { "7": 3 },
  "references": [
    { "id": 9, "title": "Handbook", "kind": "book" },
    { "title": "Manual", "kind": "web", "url": "https://example.test/guide" }
  ]
}
```

The list omits children. The detail endpoint returns them in order. Omit `references` to keep the collection, send an empty array to clear it, or submit the full replacement. Keep the `id` on existing rows and omit it on new ones. The server assigns the parent and order and rejects duplicate IDs, foreign rows and undeclared fields. Send complete rows. A web source requires an HTTP or HTTPS URL. Errors on the second URL use `references.1.url`. Any failed row rolls back the parent, revision and children together.

Set `max` between 1 and 100. For a fixed polymorphic owner, use `morph: Some(("owner_type", "product"))` to scope every read and write. Add the collection name to `PROTECTED_FIELDS` for separate collection read and write permissions. Use only for children without independent authorization. Only permanent deletion of the parent removes its children. Restoring a blog draft keeps the current references because text snapshots exclude them. The owner type is case-sensitive even on a case-insensitive column.

Use `Field::new("status", "Status").writable("required|string").options(&[("enabled", "Enabled"), ("disabled", "Disabled")]).initial_option("enabled")` to preselect a fixed option on a new form or child row. Existing rows keep stored values. An API client must still supply required fields. Read `x-admin-initial` in the create contract.

## Keep editing or start another record {#editor-navigation}

With view access, expand a row to check its current fields, relation labels and ordered child rows. Opening the grid does not fetch every record. Only one preview stays open. Collapse and reopen to reload, or retry a failed request in place. Tree rows still expand their branches. Trash rows have no preview. Open the full detail view for custom blocks and actions.

In a resource list, select **View** or double-click a row. The address includes `record` so you can refresh the details or share the link with another authorized user. Closing details keeps the list filters. In the editor, **Save** returns to the list. Use the adjacent menu to keep editing the saved version or start a blank record. These choices require the corresponding permissions. Failed validation keeps your input.

When a resource provides bulk actions, select up to 100 rows across pages. Changing a filter, search term or sort order clears your selection. Versioned resources submit the revisions you selected, even after you change pages.

## Prevent overwriting another editor’s changes {#record-version}

Add a non-null integer column named `revision` with a default of 1. Set `const VERSION_COLUMN: Option<&'static str> = Some("revision");` on the resource and declare `Field::new("revision", "Version").kind(FieldType::Integer)` in `FIELDS`. Include the read-only column in both grid and detail for every authorized reader. Other writers must also increment this column in the same transaction as their changes.

The UI submits the version seen when reading the record. Independent clients read the column name from `version_column` and include `versions` in the JSON body for updates, deletes and actions. For example, to delete record 5 at revision 3 send `{"versions":{"5":3}}`. For updates put the changed fields alongside `versions`. Bulk actions require one entry per selected ID. Reserve `versions` for this purpose.

New records start at 1. Read again after a successful update or action, which increments the version. Missing or extra versions return 422. A stale version returns 409 and rolls back the entire batch. The editor keeps the input so you can compare and merge before submitting again.

## Restore a deleted record {#resource-trash}

Blog drafts and forum topics support trash. After upgrading, run `./artisan module:migrate Blog --force` and `./artisan module:migrate Forum --force` for the modules you use. Grant the new permissions to the appropriate roles. Open **Trash** from a list to restore records or confirm permanent deletion. Drafts keep their tags, references and revision history until permanent deletion. Restoring a record and restoring a previous text revision are separate actions.

For a review queue or another resource that only accepts named actions, declare `const DELETABLE: bool = false;` and leave the form empty. This removes the generic delete route, ability, Schema action and OpenAPI operation, even when the host grants broad permissions. Named actions keep their own authorization and scope. Deletion is enabled by default. Do not combine this switch with a trash column.

For a flat resource with a version column, declare `const DELETED_AT: Option<&'static str> = Some("deleted_at");` and provide a nullable integer column for Unix seconds. Omit this declaration to keep physical deletion. Use `before_delete` for checks on both removal steps, `before_restore` to veto a restore, and `after_write` to handle each operation in the transaction.

For article 7 at revision 3, `DELETE /blog-articles/7` with `{"versions":{"7":3}}` moves the record to trash. Read the new version from `GET /blog-articles/trash`. Use it with either `POST /blog-articles/7/restore` or `DELETE /blog-articles/7/force`. Each transition checks the version. Trash requires `view_any` and `view_trashed` on the resource. Restoration also requires `restore_deleted`. Permanent deletion additionally requires `delete` and `force_delete`. A stale version returns 409 and an inaccessible record or invalid state returns 404.

## Bulk actions {#bulk}

For versioned resources that allow deletion, opt in with `const BULK_DELETE: bool = true;`. Blog articles and forum topics enable this. Submit `{"ids":[3,7],"versions":{"3":1,"7":4}}` to `POST /blog-articles/bulk/delete`. Send 1–100 unique IDs with exactly the versions shown at selection. The server uses the single-record delete permission, scope and hooks for each item. One conflict rolls back the entire transaction. Soft deletes only move records to trash. Without `DELETED_AT`, deletion is permanent.

Row and bulk actions share `openrust_admin::Action`. Declare parameters and a handler in the resource's `ACTIONS` list. Use `fields: &[]` for a parameterless action. The handler receives the authorized query scoped to one ID and an `ActionInput` containing the current `actor`, the record `id` and validated `values`. This example requires the rename permission.

Send `{"new_title":"Supplies"}` to `POST /shelves/1/actions/rename`. With bulk support enabled, send `{"ids":[1,2],"new_title":"Supplies"}` to `POST /shelves/bulk/rename`. Declare action fields separately. The names `id` and `ids` are reserved. Undeclared fields are rejected. The form stays open on validation errors. The first handler runs only after all records have been locked and checked in primary key order.

```rust
openrust_admin::Action {
    name: "rename",
    label: "Rename",
    fields: &[openrust_admin::Field::new("new_title", "Title")
        .writable("required|string|max:32")],
    handle: |query, input| Box::pin(async move {
        let title = input.values["new_title"].as_str()
            .ok_or_else(|| openrust::abort(422))?;
        query.update(openrust::database::query::Values::new()
            .set("title", title.to_owned())).await?;
        Ok(())
    }),
}
```

After registering `publish` in `ACTIONS`, add `const BULK_ACTIONS: &'static [&'static str] = &["publish"];` to the same `impl Resource`. Users with publishing permission can select rows and confirm publication. Separate clients can post `{"ids":[2,3]}` to `POST /articles/bulk/publish`. A successful response returns the IDs in ascending order in `data.ids`.

Send 1 to 100 distinct positive integer IDs. The server checks `article.publish`, applies `scope()` to each ID, and runs the original action. If any record fails, the database rolls back all changes on the same connection. Schedule email, notifications, and other external effects after the transaction commits.

### Run bulk actions in a Worker {#queued-actions}

On a resource with a `VERSION_COLUMN`, opt an existing bulk action into background execution with `const QUEUED_ACTIONS: &'static [&'static str] = &["publish"];`. Keep it out of `EDIT_ACTIONS`. The grid offers both synchronous execution and **Run in background**. Configure a directly consumable asynchronous queue such as the database driver, migrate the queue and batch tables, and start `./artisan queue:work`. Use the same application code, guard, connections and batch store for HTTP and Workers. Restart long-running processes after changes and drain work before disabling modules.

Send the bulk parameters, `ids` and a `versions` map to `POST /api/admin/v1/articles/bulk/publish/batches`. HTTP 202 acknowledges submission with a batch ID in `data.id`. Only the submitter can check `data.status` at `GET /api/admin/v1/articles/bulk/publish/batches/{batch}`. Values are `pending`, `completed`, `failed` and `cancelled`. The page polls while open. Retry after a polling error only reads the status again. A synchronous queue returns 503. Adapt the API prefix and resource path to your application.

After resolving a temporary problem such as a missing permission, an operator can run `./artisan queue:retry-batch <batch-id>`. The job has no automatic retries. A retry checks the original submitter’s current permissions and the original record versions. Success updates the original failure receipt and marks it unread. Check the records before retrying. If a version has changed, refresh the list and select the records again. Retrying cannot resume a cancelled batch.

After the Worker records success or failure, the submitter can open Notifications to see the outcome and batch ID, even after leaving the page. This uses database notifications. The message omits record IDs, input and failure details. If delivery fails, check the batch ID and Worker log before taking further action. A notification failure does not roll back or repeat the operation.

One job processes up to 100 records in one transaction. Submission and execution both check list and action permissions, record scope, state and versions. The Worker reloads the account and checks for suspension. Replaying committed versions cannot apply the changes again. Keep credentials out of parameters because jobs and failures may persist them. Make external effects idempotent. If you lose a receipt, check the batch and the records before resubmitting.

## Check extensions and runtime switches {#extension-status}

Members with `admin.packages.view` can filter `/admin?tab=packages` by name, type and compiled status. The default selection comes from Cargo.toml at the application root. The running process reports the features compiled into its binary. Both use the same catalog and dependency resolution as `./artisan install:list`. Without a manifest, the default selection and dependencies are unknown. A malformed manifest, a symlink or a file larger than 1 MiB returns 503.

Details include discovered packages, versions, required features and whether the matching configuration group is loaded. Configuration values stay private. Members with `admin.system.view` can also check the default database, cache and queue. This check does not validate external provider credentials. Preview installation or removal in a terminal. Review dependencies and outstanding jobs before removing `--dry-run`, then rebuild and restart long-running processes. The page leaves Cargo.toml unchanged.

Select a group in `/admin/settings?tab=features` to review scope, current values and defaults. Filter by switch state. For example, changing the PDF switch affects new private media uploads. Resetting the field restores its default. The panel uses existing group permissions, revisions, locks and preflight checks. With activity logging enabled, check the group update and field reset events for changes.

For a custom [settings group](#settings), add `const RUNTIME_SWITCHES: &'static [&'static str] = &["enabled"];` to its `SettingsPage` implementation. Select registered writable booleans, set `RESETTABLE = true` and describe the scope in `PARAMETER_SCOPE`. Duplicate, undeclared or non-boolean keys fail registration. Your application must read the setting to apply it.

### Search index maintenance {#search-indexes}

With Admin and either `search` or `scout` enabled, implement `openrust_admin::SearchIndexes` for the host's signed-in model and register it with `openrust_admin::register_search_indexes!`. Only list models that operators may import. Use the full Artisan registration name in each entry, prefixed with `search:` for the framework index or `scout:` for Scout.

Open `/admin/search-indexes` with `admin.pages.search-indexes.view`. Submitting an import also requires `admin.pages.search-indexes.submit`. You can import eligible records or clear the selected index before reimporting. During a rebuild, search results for that model may be incomplete. A Worker rechecks account and page permissions before it invokes the matching Artisan command. The form returns a batch ID. Follow the batch in the queues page and retry failures there. If the import command schedules further work through its own queue configuration, follow that queue for indexing completion. The model's indexing rules determine which fields and records the engine receives.

### Realtime broadcast and Chat {#realtime-status}

With Admin and `reverb` enabled, register `openrust_admin::RealtimeStatus` using `openrust_admin::register_page!`. Users with `admin.pages.realtime-status.view` can open `/admin/realtime-status`. Point the default broadcast connection at the running [Reverb service](./reverb.md). The page shows how many connections have at least one active subscription. It distinguishes a missing configuration, an unreachable service, and a healthy service with zero subscriptions.

When `chat` registers its route, signed-in Admin users can open Chat from the dashboard or system page. The destination uses the signed-in application account. Private channels authorize their own recipients, and the chat history API scopes a direct conversation to the account making the request. Messages saved during a connection outage are available from history after reconnecting.

### Application translations {#language-lines}

With `admin-api` and `localization-database`, publish and run the [language table migration](../digging-deeper/localization.md#database-translation-loader). For a small group of plain-text messages, implement `openrust_admin::EditableMessages` with a group, editable keys, and canonical language tags. Seed one `language_lines` row for each editable key with its existing locale map or an empty JSON object. Register `LanguageLines<YourMessages>` with `openrust_admin::register_page!`. Request handlers that need these live values call `LanguageLines::<YourMessages>::load(&locale).await?` once and read from the returned localizer. The loader reads from the primary connection and keeps the application's file and language fallback.

Open `/admin/language-lines` with `admin.pages.language-lines.view`. Publishing or restoring a value also requires `admin.pages.language-lines.submit`. Select the key and language, enter the currently stored override if present, and submit the corrected text or restore the file and fallback lookup. Refresh on a conflict before applying an edit. Other languages in the same row keep their values.

Enable `translate` to register `openrust_admin::TranslationPreview` with the same page macro. Use `/admin/translation-preview` with `admin.pages.translation-preview.view` and `admin.pages.translation-preview.submit`. The form sends the supplied text to the application's [configured default translation service](./translate.md), which may incur charges. Review the result before publishing it through the language editor. Use public text only.

### Try a feature on your own account {#personal-features}

A settings switch affects its entire configuration scope. To let members try an authorized feature on their own account, enable `admin` or `admin-api` and register a personal trial page. First define a Boolean flag with `openrust_pennant::Feature::define_value("article-preview", serde_json::json!(false))?;` in the application provider’s `boot` method. List only options that members can control themselves. Keep billing and authorization rules out of this list.

```rust
use crate::app::models::User;
use openrust_admin::{FeatureSwitches, PersonalFeatures};

impl PersonalFeatures for User {
    const SWITCHES: &'static [(&'static str, &'static str)] =
        &[("article-preview", "Article editor preview")];
}

openrust_admin::register_page!(FeatureSwitches<User>);
```

Use the [Pennant database store](./pennant.md#installation) and run migrations. Grant `admin.access` and `admin.pages.personal-features.view` to see current values. Changes also require `admin.pages.personal-features.submit`. At `/admin/personal-features`, enable or disable a feature, or remove your own value to evaluate the application rule on the next read. Reading a flag can persist its default. Use the same authenticated model scope in the consuming code. A flag cannot install extensions or grant access.

## Find API documentation from a route {#api-catalog}

Grant `admin.routes.view` to list application URI templates and HTTP methods. Members with the additional `admin.routes.inspect` permission can see route names and short handler and middleware identifiers only when `APP_ENV=local`. Anonymous routes may have no name. Filter by method, module and path before copying a URI template.

In local development, members with `admin.docs.view` can follow a route to its admin API documentation to inspect parameters, request bodies, responses and error definitions. The page uses the [Artisan export](#openapi) and filters operations by the current member's permissions. Routes without a matching operation have no link. Download the current `admin.json` and run the command copied from the page in your separate client project to generate TypeScript types. Download again when switching accounts. The server checks permissions and data access on every request.

## Try endpoints locally {#api-console}

Grant both `admin.docs.view` and `admin.console.view` in the local environment and open **API console**. Filter by resource and method, open an endpoint and supply path and query parameters as a JSON object. For example, leave `{}` for `GET /roles`. Enter a JSON body separately where applicable. The console checks parameter names, path segments, JSON objects and required keys. The endpoint enforces business rules. The direct panel URL uses `?tab=api-console`. The `?tab=page-T05` catalog alias requires menu management permission.

The console uses your current session and same-origin admin API. Confirming a write changes real data. The console checks available operations again before sending. The response and elapsed time stay on the page. Copying an example includes only the method, path template and an empty body where applicable. Arbitrary URLs, custom headers and file uploads are unavailable. Production disables the console.

## Export resource endpoints {#openapi}

Run `./artisan admin:openapi > admin.json` to export registered resources, actions and the Web session endpoints as OpenAPI 3.1. Even with no resources registered, clients can discover the session and current permissions.

With settings enabled, call `GET /settings` to list the [settings groups](#settings) visible to the signed-in user. For example, `GET /settings/website` returns current field values, the revision and the scope of a reset. Send the complete `original` snapshot, its `revision` and only the changed fields in `values` to `PATCH /settings/website`. Include the session cookie and `X-CSRF-TOKEN`. A successful update returns 204. On 409, reload the group and review the changes. To restore the site name, send the latest `original` and `revision` to `POST /settings/website/reset/name`.

The export includes the operations supported by each registered group. Personal token exports omit settings. Local API documentation filters operations by the current user's permissions. Writes require both view and update permissions. Clients can inspect `x-required-abilities`. The server checks permissions on each request.

For JSON errors, use the HTTP status and `ApiError.code` to decide how to recover. Show `message` to the user. When `errors` is present, its keys identify fields and its values are lists of messages. For example, `errors?.["references.0.url"]?.[0]` selects the first URL error on the first child row. Refresh a stale snapshot before retrying a conflicting write.

Read `GET /session` first. Keep the session cookie, then send `data.csrf_token` in `X-CSRF-TOKEN` for writes. If the host handles login, follow `data.login`. The export omits direct `POST /login`, `POST /login/code` and `POST /login/captcha` routes in this mode. Otherwise use `login_methods` to choose an enabled method. After login, use the renewed cookie and token to fetch `GET /me` and call `POST /logout`. A successful logout returns 204. Check access on the server for every request.

Read `GET /menus` for the current user. To move one entry, send `PUT /menus` with the original row in `original` and its edited copy in `items`. Keep both arrays in their respective order and include the same resources in each. On 409, reload before editing again. The first folder is `group` and the remaining folders go in `subgroups` in order. The top-level response field `menu_depth` limits the total number of folders including the first. Set `admin.menu_depth` to an integer from 2 to 32. The default is 4. Move deeper entries before lowering this limit.

Menu managers can use `GET /dashboard/pages` or `GET /dashboard/pages/{page}` to check the catalog. A disconnected page has a null `target`. Always check access again on the destination route.

Read `GET /roles` with `GET /permissions` to build the role editor. When editing or copying a role, include the saved `name`, `code`, `description` and `abilities` in `original`. Copying a role does not copy members. Reload after a 409. The `original` array on `POST /roles/{role}/permissions/sync` is different. Send the original permission keys and the inactive subset from a fresh preview, together with the role name.

For private files, check `GET /media/policy` for allowed extensions and the KiB limit. Send a `file` part to `POST /media` with a multipart body. Use the returned ID for downloads, thumbnails, crops and temporary links. A signed link still requires a session and read access. Keep its original query parameters intact.

Deletion returns 409 when a file is referenced, 204 after removal or 202 with `data.pending` if storage cleanup remains. Use `GET /media/cleanup` to review pending IDs and `POST /media/cleanup` with `{"ids":[42]}` to retry cleanup. A batch accepts 1–100 distinct IDs.

In your frontend project, run `npx openapi-typescript@7.13.0 admin.json -o schema.d.ts` and install `openapi-fetch@0.17.0`. A signed-in user on a same-origin page can query articles using the generated types. Set `baseUrl` to `servers[0].url` from the exported document.

```ts
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const client = createClient<paths>({ baseUrl: '/api/admin/v1', headers: { Accept: 'application/json' } })
const { data, error } = await client.GET('/articles', { params: { query: { page: 1, per_page: 20 } } })
```

### Manage your OAuth clients {#passport-clients}

Set up [Passport clients](./passport.md#managing-clients) first. Enable `admin` or `admin-api` and register the page in your application with the actual user model for your web guard.

```rust
use crate::app::models::User;

openrust_admin::register_page!(openrust_admin::PassportClients<User>);
```

Set `"passport_redirects": ["https://reader.example.com/callback"]` in your Admin configuration. List trusted, complete HTTPS callback URLs only. An empty list prevents registration. Rebuild, refresh the configuration cache and restart the application. Grant `admin.access` and `admin.pages.passport-clients.view` to list active clients owned by the member, available scopes and lifetimes for new tokens. Registration and revocation also require `admin.pages.passport-clients.submit`.

Open `/admin/passport-clients` in the default UI. To register a public client, enter a name and an exact match for an approved callback. Use the authorization code flow with PKCE. Passport and user consent determine the granted scopes. Check the ID before revoking a client. Revocation invalidates its access and refresh tokens, including those for other users. The page never displays client secrets.

Independent clients should request `GET /me/profile` only when `GET /session` returns `data.profile_available` set to true. A user signing in with a column such as `subject` can still manage their clients without the built-in profile page.

### Access resources with a personal token {#resource-token}

With the [full starter kit](../getting-started/starter-kits.md#token-management-page), members with admin access can open **Personal access tokens** in the account menu. Admin uses the host’s `user.api-tokens.index`, `user.api-tokens.store` and `user.api-tokens.destroy` routes. The link stays hidden in the API-only preset, when any route is missing or when the Sanctum adapter is disabled. Independent clients can read the same-origin path from `data.host_methods.api_tokens` in `GET /session`.

Confirm your password and select the allowed abilities. Copy the token when issued. You cannot display it again. Revocation takes effect on the next token request and leaves your browser signed in. The host checks account permissions separately from admin access. Hiding the admin link does not revoke site tokens.

For the stock user model, run `./artisan install:api --without-migration-prompt`, review the generated files, rebuild and run `./artisan migrate`. For a custom model, check the installer’s integration instructions. When calling from a browser, set `credentials: "omit"` so the browser sends no session cookies. Use HTTPS in production.

Mobile clients and service accounts can use [Sanctum personal tokens](./sanctum.md). Register a token-capable session user model and install the token table first. Set `const BEARER: bool = true;` on each resource you want to expose and rebuild. This is off by default. Session URLs and CSRF validation remain unchanged.

Run `./artisan admin:openapi --bearer > admin-token.json` to export only opted-in resources. With the default prefix, send `Authorization: Bearer <token>` to `/api/admin/token/v1/articles` without cookies. For a resource with the ability prefix `article`, both the account and token need `admin.access` and `article.view_any` to list records. Both also need `article.fields.secret.read` to read a protected secret field. Tokens cannot expand account permissions or record visibility.

Use a dedicated service account backed by the same user model. Manage token issuance, expiry and revocation in the host. Session login, account administration and queued batches are excluded from this endpoint. Submit queued batches through the session API so jobs cannot outlive token restrictions by running as the account alone.

### Build an independent editor {#independent-editor}

With Blog and Forum enabled, you can host a separate editor without installing the Admin UI. Use the session contract to generate the client. Start with `GET /session`. For a site that handles login itself, follow the supplied login URL. For password login, let the browser retain the same-origin cookie. Read the new CSRF token after authentication and send it with each write. A same-origin browser may pass the [CSRF check](../the-basics/csrf.md) through Fetch Metadata. Clients without a trusted origin signal must provide the token.

Load `GET /me` and `GET /menus` for the signed-in author. Show the article editor for `blog-articles` with `blog.article.create`, and the topic editor for `forum-topics` with `forum.topic.create`. Submit `title` and `content` to the corresponding collection. For a discussion, include `kind: "discussion"`. Read the saved draft through the ID returned by the API. Neither editor needs the built-in page assets or UI schema.

On 422, display the field errors and keep the input. If the author loses access, stop submitting and refresh the session and permissions before offering another action. Use `POST /logout` to sign out. A different administrator cannot read the author's drafts through their own resource lists.

### Compare API contracts across versions {#openapi-diff}

Use the same resources, prefix, login mode and features in both builds. Save the output of `./artisan admin:openapi` as `before/browser.json` and `after/browser.json`, respectively. If you expose resources to personal tokens, also export `token.json` in each directory with `--bearer`. Compare files for the same authentication mode only after both exports succeed.

Install [oasdiff 1.46.0](https://github.com/oasdiff/oasdiff/releases/tag/v1.46.0) on your development machine or CI runner and run both checks independently.

```sh
oasdiff breaking before/browser.json after/browser.json --fail-on ERR --format json
oasdiff diff before/browser.json after/browser.json --fail-on-diff --format json
```

Repeat with `token.json` on both sides for token clients. The first check exits nonzero for breaking changes such as removing an operation or requiring a new parameter. The second exits nonzero for any detected difference, including new endpoints. Keep both reports. Review `servers`, `x-ability` and `x-required-abilities` separately. A change to permissions or a prefix alone can prevent existing clients from making requests. After reviewing the changes, regenerate the client and verify both allowed and denied requests with real roles.

## Separate clients {#api}

The following endpoints are relative to `/api/admin/v1`. The `/api` portion follows the host application’s API prefix. Send `Accept: application/json` and keep the session cookie. Use JSON for writes and send the current token in the `X-CSRF-TOKEN` header.

For a first-party SPA on a sibling subdomain, enable `middleware.stateful_api()` in `bootstrap/app.rs`. List the client host and port in `SANCTUM_STATEFUL_DOMAINS`. In `config/cors.rs`, set `allowed_origins` to the exact client origin, including its scheme, and enable `supports_credentials`. Cover `sanctum/csrf-cookie` and the actual API prefix. Share `SESSION_DOMAIN` only across trusted subdomains. Use HTTPS and secure cookies in production.

Use `credentials: 'include'` on each fetch. First request `GET /sanctum/csrf-cookie`, then read the Admin session. Send the URL-decoded `XSRF-TOKEN` cookie in `X-XSRF-TOKEN` when signing in. After login, use the new `data.csrf_token` in `X-CSRF-TOKEN` for writes. Discard the old token and do not retry a failed write automatically.

1. Call `GET /session` and read `data.csrf_token`. If `data.login` is set, follow the host application’s sign-in URL and verification flow.
2. By default, send `email` and `password` to `POST /login`. Keep the new cookie and call `/session` again for the rotated token and `data.allowed`.
3. `GET /me` returns the user ID and abilities. `GET /menus` returns visible entries. `GET /roles` requires permission to manage roles. `GET /roles/{role}/users` requires permission to assign members.
4. Call `POST /logout` and expect 204. Start a new session before signing in again.

For example, once the application registers an articles resource, clients can call `GET /articles?page=1&per_page=20` directly. `GET /schemas/articles` describes fields and actions for the UI. Expect 401 for a missing identity, 403 for insufficient permissions, 404 for a record outside the authorized scope, and 422 for invalid fields. See [authentication](../security/authentication.md) and [authorization](../security/authorization.md).
