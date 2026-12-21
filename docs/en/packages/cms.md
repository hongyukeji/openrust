# CMS models, drafts and sections

Enable `cms` to define models, organize sections, draft entries and review submissions. You can enable a read-only endpoint for published entries. [Enable public pages](#site) separately for news and standalone pages.

## Installation {#installation}

Follow [module installation](modules.md#installation) with `./artisan install:cms`, rebuild and migrate. Install Admin for the built-in UI at `/admin/cms-sections`. On an existing application, use `./artisan module:migrate Cms --force` to run the module migrations. The paths below are relative to `/api/admin/v1` in the [session API](admin.md#api).

## Define a content model {#models}

Open `/admin/cms-models` or send the following to `POST /cms-models`. Grant `cms.model.view_any`, `cms.model.view`, `cms.model.create` and `cms.model.update` as needed. Each account manages its own models. A model defines fields without creating a table for each type.

```json
{
  "handle": "news",
  "title": "News",
  "attributes": [
    {"handle": "title", "label": "Title", "kind": "text"},
    {"handle": "weight", "label": "Weight", "kind": "integer"},
    {"handle": "starts", "label": "Starts", "kind": "datetime"}
  ]
}
```

Use a unique handle per account for models and per model for fields. Start with a lowercase ASCII letter and use only lowercase ASCII letters, digits and underscores, up to 48 characters. System keys such as `id`, `owner_id` and `revision` are reserved. Add up to 100 fields of type `text`, `integer` `datetime` or [a registered type](#custom-fields).

Read the ordered fields with `GET /cms-models/7`. To rename the model, send `{"title":"Updates","versions":{"7":1}}` to `PATCH /cms-models/7`, substituting the current ID and revision. Omit `attributes` to leave fields intact. To reorder, relabel or append fields, send the full array with the existing field IDs. Saved handles and field types are fixed. Deleting saved fields or the model is unavailable. A 422 identifies invalid input. After a 409, reload before editing.

## Register a field type {#custom-fields}

Run `./artisan module:migrate Cms --force` and register the field in the host provider’s `boot` method. Each application owns its registry. The following field accepts six ASCII digits. Its public summary contains only the last two.

```rust
fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
    Box::pin(async move {
        use module_cms::extensions::{FieldType, Registry};

        struct Ticket;
        impl FieldType for Ticket {
            fn validate(&self, value: &str) -> bool {
                value.len() == 6 && value.bytes().all(|b| b.is_ascii_digit())
            }

            fn public_value(&self, value: &str) -> Option<String> {
                Some(format!("****{}", value.get(4..)?))
            }
        }

        app.make::<Registry>().await?.register_field("ticket", Ticket)?;
        Ok(())
    })
}
```

In the model editor, choose **Custom**, set the field handle to `serial`, and enter `ticket` as the custom type key. The same definition in `attributes` is `{"handle":"serial","label":"Ticket","kind":"custom","extension":"ticket"}`. Save `{"handle":"serial","field_value":"123456"}` in the draft. Invalid values return 422. After review and publication, the public API returns `data.fields.serial` as `****56`. Render it as plain text.

Type keys start with a lowercase ASCII letter and use up to 32 lowercase letters, digits or underscores. Built-in type names are reserved. Avoid the handles `email`, `phone`, `address`, `location`, `opens_at`, `closes_at` and the prefix `public_spec_`. These layouts use raw values. Duplicate registration fails. Use `replace_field` to override an existing type. Keep callbacks free of side effects. Omitting `public_value` keeps the field private. Summaries are limited to 4,000 characters and cannot contain NUL.

Rebuild and restart all processes after changing a provider. Removing a registration hides the summary and blocks draft saves for the model. It preserves stored values. Registering the same key restores the reviewed summary. To change that summary, save a new draft and publish it after review.

## Draft hooks and revision events {#draft-hooks}

Import `Registry`, `DraftHook`, `DraftField`, `Draft` and `RevisionSaved` from `module_cms::extensions`. In your [provider](#custom-fields), register a `DraftHook` implementation with `app.make::<Registry>().await?.register_hook("editorial", 10, policy)?`. Each key must be unique. Lower order values run first. Ties use ascending key order.

- `normalize(&self, editor_id: i64, field: DraftField, value: &mut String)` receives only submitted titles and body text. Match on `DraftField::Title` or `DraftField::Content`. The form validates the resulting text.
- `validate(&self, draft: &Draft<'_>)` checks the full title and body, entry ID, editor, revision and source revision inside the write transaction. A partial update also checks retained text. Both methods return `Result<(), openrust::http::HttpError>`. An error stops the operation and rolls back writes. Keep external calls out of hooks.

Creating, updating, restoring or submitting a draft dispatches `openrust::event::Event<RevisionSaved>` after commit. The payload contains only `entry_id`, `revision`, `editor_id` and `restored_from`. Use a [queued listener](../digging-deeper/events.md) and a unique constraint on the entry ID and revision in your consumer table. A worker may exit after writing but before acknowledging a job. Reuse the same key on retries. A listener failure leaves the revision committed. Reconcile against saved revisions if the process exits between commit and enqueue.

## Configure field rules {#rules}

Set rules on the model’s field rows or send this definition to `POST /cms-models`. Supply the draft title and body separately.

```json
{
  "handle": "brief",
  "title": "Brief",
  "attributes": [
    {"handle": "headline", "label": "Headline", "kind": "text", "is_required": true, "max_length": 3},
    {"handle": "source", "label": "Source", "kind": "text", "required_with": "rank"},
    {"handle": "rank", "label": "Rank", "kind": "integer"}
  ]
}
```

- `is_required` requires the field in every draft. Use `max_length` on text fields to limit the value to 1–4000 Unicode characters.
- Set `required_with` to another field’s handle in the same model. Providing `rank`, even as the string `"0"`, makes `source` mandatory. Do not combine this option with unconditional `is_required`.
- Sending `attributes` when editing a model replaces the complete set. Include any rules you want to keep. Tightening a rule preserves previous revisions. The next draft save checks every value against the new rules even if only the title has changed.

For missing rows, `errors.attributes` names the missing handles. For excessive length, a key such as `errors["attributes.1.field_value"]` identifies the affected row. Correct the input and retry with the same revision.

## Save a draft {#drafts}

Open `/admin/cms-entries`, choose one of your models and enter a title and body. Each account manages its own drafts. Grant `cms.entry.view_any`, `cms.entry.view`, `cms.entry.create` and `cms.entry.update` as needed. The model picker also requires `cms.model.view_any`. Replace 7 with the model ID from the previous example and send the following to `POST /cms-entries`.

```json
{
  "model_id": 7,
  "title": "Updates",
  "content": "Newsroom",
  "attributes": [
    {"handle": "weight", "field_value": "3"},
    {"handle": "starts", "field_value": "2026-12-20T23:00:00Z"}
  ]
}
```

Use the model’s field handles and submit values as strings. Integers must fit a signed 64-bit number. Use UTC timestamps with second precision. Unknown handles, duplicate rows and invalid types return 422. For example, `errors["attributes.0.field_value"]` identifies the first row’s value.

Once saved, a draft keeps its model. To update draft 12 at revision 1, send `{"content":"Revised","versions":{"12":1}}` to `PATCH /cms-entries/12`. Omit `attributes` to keep existing values. Sending an array replaces all rows, so include the original IDs for rows you keep. On a 409, reload and compare changes before saving.

Each save captures the model definition and field values at the time. Use `GET /cms-entries/12?blocks=1` to see the last 20 draft revisions and their model versions. Saving a draft keeps it private.

## Link sections and entries {#relations}

A draft can belong to one section and link to one other entry. For example, a case study can reference a product description. The pickers show records accessible to the current account. Grant `cms.section.view_any` for sections and `cms.entry.view_any` for entries.

To link case study 12 at revision 2 to section 4 and product description 9, send the following to `PATCH /cms-entries/12`.

```json
{"section_id":4,"related_id":9,"versions":{"12":2}}
```

Use `GET /cms-entries/12` to read the IDs and their labels under `related`. Use `GET /cms-entries?related[related_id]=9` to find entries referencing that product or `GET /cms-entries?related[section_id]=4` to list drafts in the section.

Omit a link to keep it or pass `null` to remove it. Direct and indirect self-references are rejected. Deleting a section with linked drafts returns 409. Move those drafts first.

## Restore a draft {#restore}

Select up to eight of your own private files with `attachment_ids`. Revisions keep media IDs only. Removing the last reference and deleting a file prevents restoration of a revision that uses it. Back up private files separately.

Open a saved draft, save or discard pending edits, choose **Restore draft** and enter an earlier revision number from the same draft. Along with draft read and write permissions, grant `cms.entry.restore`, `cms.model.view_any`, `cms.section.view_any`, `cms.entry.view_any` and `admin.media.view`.

For example, restore revision 1 of draft 12 as revision 3 while the current revision is 2.

```http
POST /cms-entries/12/actions/restore
Content-Type: application/json

{"source_revision":1,"versions":{"12":2}}
```

The service checks the title, body and fields against current rules and verifies the section, linked entry and attachments. Success appends a revision with a source marker such as `← #1` on the timeline. Earlier revisions stay intact. Expect 403 for missing permissions, 404 for a source outside this account’s draft history, 409 for a stale revision or incomplete snapshot, and 422 for invalid references or values.

## Review and publish {#review}

Choose **Submit for review** in the draft list. Each submission saves a new revision. Only one review can be pending per entry. Authors may keep editing. Reviewers open `/admin/cms-reviews` to read the submitted title and body, then publish or return the entry with a reason. Authors can see the result in draft details, edit and resubmit. Reviewers cannot approve their own entries.

In addition to draft editing permissions, grant authors `cms.entry.submit` and read access to models, sections, linked entries and media. Reviewers need `cms.review.view_any` and `cms.review.view`. Grant `cms.review.reject`, `cms.review.publish` and `cms.review.withdraw` by role. Only grant these permissions to trusted reviewers as the queue includes submissions from other authors.

For example, submit revision 3 of draft 12. Read the review record’s `id` and `review_version` from the review list. The examples assume 25 and 1. Choose either publish or return. Provide a reason of 1 to 500 characters when returning an entry. Use the latest review version for withdrawal. Refresh and compare on a 409 conflict.

| HTTP | JSON |
| --- | --- |
| `POST /cms-entries/12/actions/submit` | `{"versions":{"12":3}}` |
| `GET /cms-reviews` | — |
| `POST /cms-reviews/25/actions/reject` | `{"versions":{"25":1},"reason":"Check the date"}` |
| `POST /cms-reviews/25/actions/publish` | `{"versions":{"25":1}}` |
| `POST /cms-reviews/25/actions/withdraw` | `{"versions":{"25":2}}` |

The public endpoint defaults to off. Set `CMS_PUBLIC_API=true`, rebuild cached configuration with `./artisan config:cache` if used, and restart long-running processes. Visitors can read `id`, `revision`, `title`, `content` and `published_at` under `data` via `GET /api/v1/cms/entries/12`. Render the body as plain text. Edits and submissions leave the previous publication live until the next approval. Unpublished or withdrawn entries return 404. The [job layout](#jobs) also exposes a `job` object. [Approved field summaries](#custom-fields) appear under `data.fields`. Other custom fields, attachments, authors and review details stay private.

The v1 entry endpoint has its own quota of 60 requests per client, refilling at one request per second. The key uses the resolved user ID or the guest IP. On 429, wait for the interval in `Retry-After`. The website, Blog and admin API do not consume this quota. Replicas must share the default cache store and key prefix.

## Create and publish translations {#languages}

Select `zh-Hans`, `zh-Hant` or `en` for `content_locale` when creating the original. Leave it blank for language-neutral content. The language and source are fixed at creation. Content language is independent of the interface language.

To translate English entry 12 into Simplified Chinese, create a draft with the same author and model. Select **Translation of** and enter the translation. For the Admin API, send this example to `POST /cms-entries` with your own model and original entry IDs.

```json
{"model_id":3,"translation_of":12,"content_locale":"zh-Hans","title":"发布说明","content":"本次更新内容","url_slug":"release-cn"}
```

For pages, supply a distinct `page_slug`. Each language can appear once in a group. Always select the original as the source. [Review](#review), [schedule](#schedule), [restore](#restore) and withdraw each version separately. Detail pages link only to currently public versions. Missing translations never expose drafts. Withdrawing the original leaves published translations available.

## Read content through the public API {#reader}

Enable [CMS_PUBLIC_API](#review) to serve content independently of the website. The following request filters published summaries by section, language and current slug. All filters are optional.

```http
GET /api/v1/cms/entries?section=4&content_locale=zh-Hans&slug=release-cn&page=1
```

`data` contains up to 20 items per page, newest publication and highest ID first. The `meta` object includes `page`, `per_page`, `total` and `total_pages`. Use an ID from the list to fetch `GET /api/v1/cms/entries/12`. Localized entries also expose `locale` and `translations` with visible IDs and languages. Filter by `content_locale`. The interface uses `locale`.

Render the title and body as plain text. Correct invalid filters before retrying. When a withdrawn item returns 404, clear stale content and refresh the list. For a separate origin, use GET without credentials and allow the reading site in [CORS settings](../the-basics/routing.md).

## Schedule publication {#schedule}

In **Entry reviews**, choose **Schedule or reschedule**. Reviewers need both `cms.review.schedule` and `cms.review.publish`. Cancellation requires `cms.review.cancel`. Authors may edit a scheduled draft but cannot submit it again. Cancellation returns the submitted revision to pending review.

Provide a future UTC timestamp with whole seconds. Reschedule through the same endpoint. Use the latest `review_version` for each action. These requests schedule review 25 and then cancel it.

| HTTP | JSON |
| --- | --- |
| `POST /cms-reviews/25/actions/schedule` | `{"versions":{"25":1},"publish_at":"2099-04-05T12:22:00Z"}` |
| `POST /cms-reviews/25/actions/cancel` | `{"versions":{"25":2}}` |

Run the application and CMS migrations so that the reviews, queue and notifications have storage. Run `./artisan schedule:run` every minute. For a database queue, set `QUEUE_CONNECTION=database` and keep the following command running separately. Use the same code, configuration and shared database across the web server, scheduler and workers. Restart long-running processes after deployment.

```sh
./artisan queue:work database --memory=256
```

When publication is due, the scheduler queues the review ID and version. The worker checks the reviewer’s permissions, the state and the time again. Rescheduling or cancellation invalidates older jobs. Publication and the author’s inbox notification commit together. Future scheduler runs can rediscover due reviews in the database if jobs are lost. If publication stalls, check reviewer permissions, scheduler logs, the queue and the notifications table.

## Publish news and standalone pages {#site}

After migrating, set `CMS_WEB=true` in `.env`. Both the website and `CMS_PUBLIC_API` default to off. Enable them independently. If you published `config/cms.rs`, check that it reads the `web` setting. Refresh cached configuration with `./artisan config:cache` if applicable and restart long-running processes.

- **News** Leave `page_slug` empty when creating a draft, select a section and [submit for review](#review). After publication, visit `/cms`, `/cms/sections/4` and `/cms/entries/12`. Substitute your section and entry IDs. Lists show 20 entries per page, newest publication first. Use `?page=2` for the next page. A section with no public news returns 404.
- **Standalone pages** Include `"page_slug":"about-us"` when creating a draft. After publication visit `/cms/pages/about-us`. News lists exclude these pages. Use a unique site-wide slug of up to 80 lowercase ASCII letters and digits with single hyphens between segments. Saving fixes the slug and page type permanently. Duplicate slugs return 422. Concurrent writes can return 409.
- **Section layout** Choose the list (default) or cards in the section editor. For the API send `{"layout":"cards","versions":{"4":1}}` with the actual ID and revision. Only `list` and `cards` are valid names. Template paths are rejected. Moving a draft keeps its published section until the next publication. Pending, scheduled and published revisions prevent section deletion. Create and publish a new revision to include entries from before the section snapshot migration in section lists.

Pages show only published revisions and escape body text. Override a single view by placing the following in `resources/views/vendor/cms/page.blade.html`. Remove it to restore the bundled view. The list, cards and news detail use `index.blade.html`, `cards.blade.html` and `article.blade.html` respectively.

```html
<main>Host override {{ $title }}</main>
```

## Reuse content cards across pages {#blocks}

Run `./artisan module:migrate Cms --force`. Add page blocks in display order in the editor or send the following body to `POST /cms-entries`. Replace the model ID and use the ID of a published article you own in place of `42`. A page accepts up to 100 blocks. A `heading` accepts up to 160 characters and `text` up to 4,000.

```json
{
  "model_id": 3,
  "page_slug": "highlights",
  "title": "Highlights",
  "content": "New releases",
  "page_blocks": [
    {"block_kind": "heading", "block_input": "Collection"},
    {"block_kind": "feature", "block_input": "42"},
    {"block_kind": "text", "block_input": "Available this week"}
  ]
}
```

After review and publication, visit `/cms/pages/highlights`. Use the same `feature` on several pages. Each card reads the current public title, the first 320 characters of the article and up to two gallery images. Draft edits leave the card unchanged. Republishing updates it. Withdrawal or expiry hides it. Pages cannot reference themselves or other pages. Invalid references prevent saving or publishing. With the [public API](#reader) enabled, entry details include `data.blocks` only when there are visible blocks.

Register a block type in the host provider’s `boot` method. This example accepts a single internal identifier and shows a membership tier to visitors.

```rust
fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
    Box::pin(async move {
        use module_cms::extensions::{BlockType, Registry};

        struct Badge;
        impl BlockType for Badge {
            fn project(&self, input: &str) -> Option<String> {
                (input == "private-42").then(|| "Gold tier".to_owned())
            }
        }

        app.make::<Registry>().await?.register_block("badge", Badge)?;
        Ok(())
    })
}
```

Add `{"block_kind":"badge","block_input":"private-42"}`. Use the identifier rules for [custom fields](#custom-fields). The names `heading`, `text` and `feature` are reserved. Use `replace_block` to override a registration. Keep `project` free of external side effects as it runs inside the save transaction. Returning `None`, blank text, angle brackets, control characters or more than 4,000 characters rejects the save. Public readers get the reviewed summary as plain text. Removing the registration, rebuilding and restarting hides the block from visitors while preserving draft input.

### Reorder blocks and preview a draft {#page-preview}

Drag a block by its handle. With the keyboard, focus the handle, press Space, use the arrow keys and press Space again to drop the block. On narrow screens use Move up and Move down. Save and reopen the editor to check the order. API clients send the entire `page_blocks` array. Keep each existing row’s `id` and omit it for new rows. A concurrent edit returns 409. Reload the current revision before saving again.

After [enabling the site](#site), save the draft and open the page details. Copy the preview path and open it on the same site in the same browser. Independent clients can read this text from `blocks` in `GET /cms-entries/{id}?blocks=1`. The preview renders the saved revision in the current theme. Content cards use published sources only. The author must stay signed in and retain view permission. Get a new path after five minutes or whenever the revision changes.

## Display timed banners on a page {#placements}

Run `./artisan module:migrate Cms --force`. In Ad placements, select images you own and explicitly authorize for display. Give each banner an image ID from that selection, alternative text, a site path or HTTPS URL, and a UTC interval. For example, replace 15 in both places with your media ID and send the following to `POST /cms-placements` using your Admin session.

```json
{
  "handle": "hero",
  "title": "Highlights",
  "visible": true,
  "image_ids": [15],
  "banners": [
    {
      "image_id": 15,
      "alt_text": "Spring collection",
      "destination": "/cms/pages/spring",
      "starts_at": "2027-03-01T00:00:00Z",
      "ends_at": "2027-04-01T00:00:00Z"
    }
  ]
}
```

Add `{"block_kind":"placement","block_input":"hero"}` to the same author's page blocks, then submit and publish the page. The key is unique per owner and cannot be renamed. Limit editing to trusted operators with the relevant `cms.placement.*` abilities. Changes to a placement apply on the next request to every page using it, without another page review.

Each placement takes up to ten banners in editor order. The start is inclusive and the end exclusive, to the second. Disabling a placement or ending its interval also blocks new requests to the image endpoint. CMS serves a resized PNG. An empty placement is hidden. One banner is a link. Multiple banners support arrow keys and playback controls. Focus and hover pause playback. Reduced motion starts paused. Without JavaScript, all active links remain readable.

## Collect messages, inquiries and registrations {#forms}

Run `./artisan module:migrate Cms --force` and enable `CMS_WEB=true`. Create a dedicated model with a required text field named `note`. In Visitor forms, select this model and choose Message. Alternatively send the following to `POST /cms-forms` with an authorized Admin session, replacing 8 with your model ID.

```json
{
  "title": "Feedback",
  "model_id": 8,
  "kind": "message",
  "visible": true
}
```

Open `/cms/forms/{id}` using the returned form ID. The page posts to the same URL with the session CSRF token, form revision, receipt token and `answers[note]`. Use HTTPS and keep the page out of shared caches. Each form accepts a receipt token once. The submission route is limited to ten requests per minute. The receipt does not echo answers. Enable only fields intended for visitors.

| Purpose | Settings and behavior |
|---|---|
| `message`, `custom` | Each save with submissions enabled snapshots the field labels, types, limits and conditional requirements. To publish an edited model, save the open form again. Previous submissions retain their own definitions. |
| `inquiry` | Set `product_id` to your own published product. The server checks the source again on submission. Withdrawal stops new inquiries. |
| `signup` | Set a positive `capacity` and a UTC `deadline` such as `2027-03-01T00:00:00Z`. The form closes when full or at the deadline. Increasing capacity preserves all registrations. |

The purpose cannot change. A stale revision or duplicate receipt returns 409. Reload before editing a stale form. After a network interruption, avoid generating a fresh submission until you have checked whether the first one arrived. Receipt protection covers a replay of the same submission, not separate registrations by the same person.

Grant operators the appropriate `cms.form.*` and `cms.submission.*` abilities. The inbox list omits answers. Open a record to read it or request `GET /cms-submissions/{id}?blocks=1`. Only the owner can assign an inquiry. Choose an active colleague in the same department with inbox access. The assignment and private notification are committed together. If the notification fails, retry the assignment on the saved record. A colleague who leaves the department loses access.

## Switch site themes {#themes}

After migrating the module and [enabling public pages](#site), open **Site theme**, choose **Switch theme** and select Journal or Studio. Journal uses a single-column news list. Studio uses a responsive grid. The theme also applies to pages and articles.

For the Admin API, read the current revision from `GET /cms-themes/1`, then send the following to `POST /cms-themes/1/actions/activate`. Replace 1 in the revision value with the value you read.

```json
{"theme":"studio","versions":{"1":1}}
```

Grant `cms.theme.activate` only to site administrators. Switching back to `journal` uses the same action with the latest revision. A denied action returns 403. Reload on a 409 conflict. A 422 response leaves the previous theme in place. Check the name and make sure the selected template renders.

To customize Studio, override `resources/views/vendor/cms/themes/studio.blade.html` with a self-contained style block. Keep the shared `cms::head` include in custom pages. Deploy templates to every instance and rebuild any precompiled views before switching. The next page request reads the active theme from the database.

## Back up and restore a CMS site {#site-recovery}

Take a database backup, a copy of the private file store and a copy of the site's configuration and theme overrides while application writes and background jobs are paused. Keep encryption keys in the deployment's secret store. A database backup contains media references. The referenced bytes live on the configured private disk.

1. Restore into a clean database and a separate application instance. Use the same application version and database engine as the backup. Use SQLite's backup tooling, `mysqldump` and `mysql`, or `pg_dump` and `pg_restore` as appropriate. Verify the backup checksum before restoring it.
2. Restore the private disk with the original paths, the saved configuration and any overrides under `resources/views/vendor/cms`. Load the original application key from the secret store. Rebuild the application's configuration and caches for the restored instance.
3. Check published pages and translations, revision history, download bytes, drafts and author permissions. Try the site with an anonymous session and a separate reviewer account. Verify that referenced files exist and that the migration ledger matches the backup. Rerun `./artisan module:migrate Cms --force` on the restored instance to verify the ledger before resuming scheduled jobs and workers.

[Restore a draft](#restore) when only one entry needs an earlier revision. This creates a new draft that can go through review again.

## Custom URLs and search snippets {#seo}

After enabling [public pages](#site), set these optional fields on a news or page draft. Changes take effect on publication.

- Set `url_slug` to `team` to publish at `/cms/team`. Use up to 80 lowercase ASCII letters or digits with single hyphens between segments. Avoid full URLs, paths and reserved names such as `pages` and `entries`. Conflicts return 422. A concurrent claim may return 409.
- Set `seo_title` (up to 160 characters) and `seo_description` (up to 320). They default to the title and the first 320 characters of the body. Keep `{!! head() !!}` inside `<head>` in custom detail templates to render the escaped title, description and canonical link.

Set `APP_URL` to the public site URL. The default path and previous slugs redirect to the current address in one 301 response. Clear the slug and publish again to restore the default path. Published slugs stay reserved for the original entry. Withdrawing the entry makes all its addresses return 404.

Submit `/cms/sitemap.xml` to search engines. It lists only the canonical URLs of currently public entries. Above 1,000 entries it returns an index of sitemaps with up to 1,000 URLs each.

## Publish contact details {#contact}

[Define a model](#models) with text fields named `email`, `phone` and `address`. Create a standalone page and select **Public contact details**. For example, send this to `POST /cms-entries` using the actual model ID.

```json
{
  "model_id": 7,
  "page_slug": "contact",
  "page_layout": "contact",
  "title": "Contact",
  "content": "Office hours 09:00–17:00",
  "attributes": [
    {"handle":"email","field_value":"help+web@example.test"},
    {"handle":"phone","field_value":"+12025550123"},
    {"handle":"address","field_value":"10 Main Street"}
  ]
}
```

Include at least one contact field. Use a single email address without query parameters, a phone number with 3–15 digits and an optional leading `+`, and a single-line address of up to 500 characters. Enter the values without URL schemes. Other custom fields stay private.

Check the public contact preview on the saved draft and on the submitted revision. After approval open `/cms/pages/contact`. The bundled view creates `mailto:` and `tel:` links and escapes the postal address. The read-only public API omits contact details. If you override the page template, check how it displays these values. Switch to `standard` and publish again to remove the contact information from the page.

## Show products and link case studies {#catalog}

Enable `CMS_WEB=true`. Add a text field called `public_spec_size` with the label “Size”. Choose the product layout and leave the page slug blank. Fields with the prefix `public_spec_` and a nonempty suffix become public in the order and with the labels submitted for review. Fill in at least one. Keep that prefix off internal fields. Select one to eight of your own images for the gallery. Exclude private attachments.

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "product",
  "title": "North",
  "content": "Oak chair",
  "gallery_ids": [21, 22],
  "attributes": [{ "handle": "public_spec_size", "field_value": "65 cm" }]
}
```

Check the public specifications and image selection in the author and reviewer previews. Once published, the article shows resized PNG images without original file names or internal attributes. The public read API omits specifications, galleries and related links. In the next example, product 36 is already published by the same author. Both saving and publishing a case study require a published product.

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "case",
  "title": "Reading room",
  "content": "A quiet space",
  "related_id": 36
}
```

Case studies link to the current public product title. Draft edits stay private. Withdrawing the product or changing its published layout hides the link and leaves the case study intact. Publishing the product again restores the link.

## Publish job openings {#jobs}

Run `./artisan module:migrate Cms --force`. Add a text field named `location` and two datetime fields named `opens_at` and `closes_at` to your model. Use the title for the position and the body for responsibilities. Select the public job layout and leave the page slug blank. Use a single line of up to 160 characters for the location. This example uses model 3 and UTC times.

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "job",
  "title": "Designer",
  "content": "Design new sites",
  "attributes": [
    { "handle": "location", "field_value": "Shanghai" },
    { "handle": "opens_at", "field_value": "2030-07-01T00:00:00Z" },
    { "handle": "closes_at", "field_value": "2030-07-31T16:00:00Z" }
  ]
}
```

Authors and reviewers can preview the location and both times on the record. Once approved and published, the job appears in the site and section lists at the opening time. At the closing time it disappears and both the detail page and public endpoint return 404. Use second precision and set the closing time after the opening time. While the listing is active, `data.job` exposes only the three fields above. Keep these responses out of reverse proxy caches.

## Publish downloadable files {#downloads}

Set `CMS_WEB=true`. Upload files to the [media library](./admin.md), select the download layout and leave the page slug blank. Select one to eight of your files in `download_ids`. Keep internal documents in `attachment_ids`. The two selections must be disjoint. This example uses model 3 and files owned by the author.

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "download",
  "title": "Release notes",
  "content": "Documentation",
  "download_ids": [21],
  "attachment_ids": [22]
}
```

The author and reviewer can check file names and IDs in the preview. After approval, visitors can download files from the article. The URL `/cms/entries/{entry}/revisions/{revision}/downloads/{file}` accepts only approved files on the current public revision. The public API omits the files. Draft edits leave published downloads intact. Deleting a file used by a live revision returns 409. Replacing or withdrawing that revision makes old URLs return 404. Restoring a previous revision requires the originals and a new review. Copies already downloaded cannot be recalled.

## Header and footer navigation {#navigation}

[Publish an entry](#review) and [enable public pages](#site). Manage the two trees at `/admin/cms-header` and `/admin/cms-footer`. Grant individual abilities under `cms.header.*` and `cms.footer.*`. Selecting an entry also requires `cms.entry.view_any`. Navigation changes affect public links immediately, so reserve write access for site editors.

Send `{"title":"Company","visible":true}` to `POST /cms-header` to create a group. Send the following link to the same endpoint, replacing 7 with the group ID and 12 with one of your currently published entries. Create footer items separately with `POST /cms-footer`. Parents must belong to the same area.

```json
{"title":"About","parent_id":7,"entry_id":12,"visible":true}
```

Only internal entries are supported. Named routes generate the page or article URL. Groups without visible links disappear. Hiding a parent or withdrawing its destination hides the whole branch. Follow [sibling ordering](#ordering) and send all sibling IDs and versions to `/cms-header/reorder` or `/cms-footer/reorder`. Use Enter or Space to toggle a group.

## Display public content from other modules {#public-sources}

With `CMS_WEB=true`, the CMS home page links to the active public content sources. Blog lists the latest published revisions. Forum ranks visible public topics by reply count. Each listing links back to the original module. The summaries reflect changes to publication and board visibility on the next request.

With `CMS_PUBLIC_API=true`, use `GET /api/v1/cms/sources/blog` or `GET /api/v1/cms/sources/forum` for up to 20 entries. The response includes ID, title, summary, canonical path and publication time where the source has recorded it. A disabled or unknown source returns 404. Blog's own API has a separate switch.

An application or module can register a source with `openrust_admin::PublicContentSources` in its Provider. Return a `PublicContentSource` with a unique key and a reader that applies the same permissions as the source's anonymous pages. Use a canonical same-origin path. CMS consumes the projections through the application's container.

## Create and move sections {#sections}

Grant `cms.section.view_any`, `view`, `create`, `update` and `delete` as needed, prefixing each with `cms.section.`. Accounts manage only their own sections. Send the following to `POST /cms-sections`. A title is required and may contain up to 100 characters. The optional description accepts up to 500 characters.

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

Use `parent_id: 0` for a root section. Use the returned ID as the parent of a child. Read the tree with `GET /cms-sections?tree=1`. Move a branch with `PATCH /cms-sections/7` and `{"parent_id":2,"versions":{"7":1}}`, substituting actual IDs and the current revision. A parent cannot be the section itself, a descendant, or another account’s section. Move or delete children before deleting their parent.

## Order siblings {#ordering}

Use the [tree controls](admin.md#category-tree) to reorder sections under one parent. Send `parent`, all sibling `ids` in the desired order and their `versions` to `POST /cms-sections/reorder`. On a 409 response, reload and review the changes before trying again.
