# Blog

Follow [module installation](modules.md#installation) with `./artisan install:blog`, rebuild, migrate and grant access. Manage records at `/admin/blog-articles`. Management paths below are relative to the [session API](admin.md#api) prefix `/api/admin/v1`.

## Drafts and revisions {#drafts}

Authors manage their own drafts. Update the first revision with `PATCH /blog-articles/7` and `{"title":"News","versions":{"7":1}}`. Use the new [revision](admin.md#record-version) for subsequent changes.

After enabling Blog, run `./artisan module:migrate Blog --force` to create `blog_article_revisions`. Admin saves the title, summary, body, editor and timestamp in the same transaction as the draft. Existing articles start accumulating history on their next save. Request `?blocks=1` to see the numbers, timestamps and restore sources of up to 20 revisions per page, newest first. Select **Load more** for older entries. When the API returns `next_block_cursor`, use its value in `?blocks=1&block_cursor=value` on the same record. Admin reloads the first page if the version has changed. Only permanent deletion removes the revisions.

For example, at revision 3, choose **Restore draft** and enter 1 as the source revision. API clients can send `{"source_revision":1,"versions":{"7":3}}` to `POST /blog-articles/7/actions/restore`. The result is revision 4. Revisions 2 and 3 and the original author stay intact. The source must be an earlier saved revision of this article. A stale current revision returns 409. Grant both `blog.article.restore` and `blog.article.update` along with full form access. Review the new permission for existing roles.

### Recover unsaved text {#autosave}

On a standalone create or edit page, pause for about 900 ms after changing the title, summary or body. The editor caches only the text fields you changed. This creates no article or revision and leaves categories, attachments and tags out. If another editor saves first, submission returns 409. Wait for the autosave confirmation, reload in the same tab and review the new version. Choose **Restore text** to fill in the fields you changed or **Discard autosave**. Review the restored text and save to commit it. A successful save clears the autosave.

Autosaves last up to 24 hours. Closing the tab, flushing the cache or evicting the entry can prevent recovery. Copy your text if autosave is unavailable. Use a shared cache across replicas.

### Maintain and merge tags {#tags}

Run `./artisan module:migrate Blog --force`, then visit `/admin/blog-tags` to search by name and filter by status. The optional `slug` is unique per author. Use up to 80 lowercase English letters, digits, underscores or hyphens. Descriptions accept up to 500 characters. New tags are active. A referenced tag cannot be disabled or deleted directly. Disabled tags cannot be assigned to drafts.

Tag viewers with `blog.article.view_any` and `blog.article.view` can see the count, IDs and titles of their visible articles on the detail page. Load more references as needed. Merging also requires `blog.tag.view_any`, `blog.tag.view`, `blog.tag.update`, `blog.tag.merge` and `blog.article.update`. Choose **Merge tags** on the source and enter the active target ID and revision.

```http
POST /api/admin/v1/blog-tags/7/actions/merge
Content-Type: application/json

{"target_id":8,"target_revision":3,"versions":{"7":2}}
```

The merge disables the source, advances the target revision and keeps one target link on each affected article. Each affected draft gets a new revision. Published tag snapshots stay unchanged. A stale revision, a pending or scheduled review, or a reference outside the write scope rolls back the entire merge. Reactivating the source does not restore old links.

### Move drafts to a category {#move-category}

Grant the author `blog.article.move_category`, `blog.article.update` and full form access, including read access to related categories and tags. Select drafts and choose **Move to category** under **Selected records**. Expand the category tree to select a destination.

`POST /blog-articles/bulk/move_category`

```json
{"ids":[7,9],"versions":{"7":3,"9":1},"category_id":12}
```

Each draft gains one revision and keeps its author, tags, references and body. A stale revision or a pending review returns 409. A draft owned by another author returns 404 and an invalid destination returns 422. Any failure rolls back the batch.

## Review and publication {#review}

Give authors `blog.article.submit` along with `blog.article.update` and write access to the entire form. Submit a saved draft with `POST /blog-articles/7/actions/submit` and `{"versions":{"7":3}}`. The review uses its own immutable copy of the submitted text in the revision history. Editing, restoring and deleting a pending draft are blocked.

Give reviewers `blog.review.view_any`, `blog.review.view` and `blog.review.reject`. Read `GET /blog-reviews` and `GET /blog-reviews/81`. An author cannot review their own submission. To return it for changes, send `{"versions":{"81":1},"reason":"Check the last paragraph"}` to `POST /blog-reviews/81/actions/reject`. Use the review record ID and `review_version`. A batch request to `POST /blog-reviews/bulk/reject` also requires `ids` and all corresponding versions. If one item fails, the entire batch rolls back. The author can read the reason in the draft details, edit and save before submitting again.

Grant `blog.review.publish` or `blog.review.withdraw` separately. To publish a pending revision, send `{"versions":{"81":1}}` to `POST /blog-reviews/81/actions/publish`. Use its current `review_version` to withdraw it at `POST /blog-reviews/81/actions/withdraw`. Bulk actions take review IDs and versions. A conflicting version cancels the entire batch. Withdraw the public revision before deleting an article.

## Scheduling and notifications {#schedule}

Grant `blog.review.schedule` and `blog.review.publish` to schedule a review. Send `{"versions":{"81":1},"publish_at":"2030-04-19T07:30:00Z"}` to `POST /blog-reviews/81/actions/schedule` with a future UTC time. Reschedule with the latest review version. An editor with `blog.review.cancel` can submit that version to `actions/cancel` to return the revision to pending review. Scheduling locks the draft and keeps the previous publication visible.

Run `./artisan module:migrate Blog --force` on deployment and `./artisan schedule:run` every minute. The `blog.publish` task rechecks the original reviewer's account, publication permission, record scope and version. Missing permissions leave the schedule in place and report an error. The next run retries after access returns. Cancel the schedule to prevent publication. Modules can use `openrust_admin::ScheduledAction` with `capture` and `execute` for versioned, parameterless actions that do not edit fields. Store the context in a protected server-side column. Never accept it from a request.

Authors receive a private `blog.review` database notification when a submission is returned, published or withdrawn. It contains the article and revision numbers. The review and message commit together. Schedule changes and repeated runs do not send extra messages.

To [run a review in a Worker](admin.md#queued-actions), use a reviewer session and send `{"ids":[81,82],"versions":{"81":1,"82":1},"reason":"Please cite sources"}` to `POST /blog-reviews/bulk/reject/batches`. For publication or withdrawal, replace `reject` with `publish` or `withdraw` and omit `reason`. Use the review IDs and versions. If any submission has changed or is outside the reviewer’s scope, the entire batch rolls back. Authors receive one message per review and the submitter receives one receipt per batch.

## Visitor pages and read-only API {#public}

Enable the read-only API explicitly with `BLOG_PUBLIC_API=true` and refresh cached configuration. It is off by default. Publish the settings with `./artisan vendor:publish --tag=blog-config` to customize `blog.public_api` independently of the web pages and review workflow.

The v1 list and detail endpoints share a quota per client. A burst of 60 requests uses the full quota, which refills by one request per second. The framework uses the resolved user ID or, for guests, the client IP. A 429 response includes `Retry-After`. Blog pages, CMS and the admin API have separate scopes. Replicas must share the default cache store and key prefix to enforce a common quota.

Visitors use `/blog` and `/blog/7` or, with the default API prefix, `/api/v1/articles?page=1` and `/api/v1/articles/7`. The list shows 20 excerpts per page. The public version remains unchanged while the author edits or resubmits. Publishing a replacement retires the previous version. Withdrawal removes the article from the list and returns 404 on both detail endpoints. These responses use `no-store`. Review notes, account IDs and private attachments stay out of public responses.

Submission records the current category and tag names. Reviewers can request `?blocks=1` to inspect them. The public list and detail return `category` (nullable) and `tags` (an array of names). Renaming a term does not alter an existing submission or the live article. Save and submit a new revision to publish those changes.

### Permalinks, translations and feeds {#permalinks}

Set `APP_URL` in `.env` to the public site URL. A published article keeps its address, such as `/blog/7`, even when its title changes. The detail page uses [Head](head.md) to render a canonical URL and `BlogPosting` structured data. Search, locale and comment parameters do not affect the canonical URL.

To preserve a previous slug or link translated articles, add the following settings to `.env`. Refresh cached configuration and restart long-running processes after changes.

```dotenv
BLOG_ALIASES='{"first-post":7}'
BLOG_TRANSLATIONS='[{"en":7,"zh-Hans":8}]'
```

- While article 7 is public, `/blog/first-post` redirects to `/blog/7` with HTTP 301. Slugs may contain up to 160 ASCII letters, digits, hyphens and underscores, including at least one letter. External URLs are invalid.
- Map 2 to 64 canonical language tags per group to distinct articles. Each article can appear only once. When two or more articles are public, each lists all public members of the group, including itself, with `hreflang`. Write and publish each translation separately.
- Submit `/blog/sitemap.xml` to search engines. Above 1,000 articles it returns an index with up to 50,000 pages of 1,000 entries each. Subscribe to `/blog/feed.xml` for the latest 20 published articles and their available summaries in RSS 2.0.

These endpoints read published revisions directly and send `Cache-Control: no-store`. After withdrawal, both the numeric address and the old slug return 404. The article disappears from the sitemap, language links and feed. Copies already downloaded by external readers cannot be recalled.

### Search published articles {#search}

Enter a phrase on `/blog` or request `/blog?search=camera&page=1`. With the public API enabled, `/api/v1/articles?search=camera&page=1` uses the same filter and pagination. Results match a substring of the title, summary or body and appear newest first. A blank term clears the filter. Both `%` and `_` match literally. Arrays and terms longer than 100 characters return 422.

Search reads the published revision from the primary database. Results contain summary fields only. Unpublished edits remain private and withdrawn articles disappear on the next request. No separate indexing service is required. For large sites, benchmark substring searches with representative content and traffic.

### Bookmarks and likes {#reactions}

After enabling Blog, run `./artisan module:migrate Blog --force` to create `blog_reactions`. Readers signed in through the default application session can bookmark or like a published article and undo either action. Guests see only the like count. Readers can browse and search their own bookmarks at `/blog/reading/bookmarks`. Withdrawing an article hides it from that list.

Custom pages can submit a form with a CSRF token to `POST /blog/7/reactions`. Set `kind` to `bookmark` or `like`, and `enabled` to `1` to add or `0` to remove. The session identifies the reader. Repeating the request keeps the same state. Success redirects to the article with 303. Unpublished articles return 404. These web routes work with the read-only API disabled.

### Comments and replies {#comments}

Run `./artisan module:migrate Blog --force` to create `blog_comments`. Signed-in readers can comment on published articles and reply to visible comments. Submissions await moderation. Each comment allows up to 4,000 characters. Threads allow up to 16 levels. Guests see 30 approved comments per page. Hiding a comment removes its entire branch from public counts and pages. Restoring it leaves individually hidden replies hidden.

Open `/admin/blog-comments` to filter by article, user or status. Grant `blog.comment.view_any` and the required `view`, `approve`, `reject`, `reply`, `hide` and `show_comment` permissions under the `blog.comment.` prefix. Rejection requires a reason. Replies from Admin also await review. Users cannot approve or reject their own submissions.

Custom forms submit a CSRF token, `content` and a 32-character alphanumeric `request_id` to `POST /blog/7/comments`. Include `parent_id` for replies. Reuse the same case-insensitive identifier for retries by the same user on that article. Changing the content or parent while reusing it returns 409.

### Review comment reports {#reports}

Run `./artisan module:migrate Blog --force` to create `blog_comment_reports`. Signed-in readers can report a visible comment written by someone else. Reasons allow up to 500 characters. Only the first report per reader and comment is stored. Repeating a submission cannot reopen a closed case.

Review cases at `/admin/blog-comment-reports`. Neither the reporter nor the comment author can access the case. Grant reviewers `blog.report.view_any`, `blog.report.view`, `blog.comment.view_any` and `blog.comment.view`. Grant `blog.report.dismiss` to dismiss reports, or both `blog.report.uphold` and `blog.comment.hide` to uphold them. A decision requires an explanation. Upholding hides the comment and its replies. Dismissing leaves the comment unchanged.

### Subscribe to replies and read notifications {#notifications}

Sign in and select **Subscribe** on an article. When a new comment first passes review, you receive a notification if you wrote the article or the comment replies directly to you. You receive only one notification if both apply. Your own comments and restored comments do not trigger new alerts. Select **Unsubscribe** to stop future alerts.

Visit `/blog/reading/notifications` to read your notifications and mark them as read. Each entry shows only the article and comment numbers. Its link opens the correct page of the thread. Hidden comments and withdrawn articles return 404. Readers do not need Admin access. Readers with Admin access share read status between the two inboxes.

## Backing up and importing drafts {#archive}

Use a trusted shell. Run the module migrations, then back up article 7 owned by account 1 to a new file in a private directory. The last command restores the draft on a target site where the referenced records already exist.

```sh
./artisan module:migrate Blog --force
./artisan blog:backup 7 /private/backups/7.json --author=1
./artisan blog:import /private/backups/7.json --author=1
```

The backup contains current text, references and the IDs of categories, tags, cover and attachments. Files are limited to 2 MiB and existing files are never overwritten. Back up private files separately. Before moving between sites, prepare taxonomy and media on the destination and check or replace the IDs in `draft`. This example maps source author 72 to local account 1.

```json
{
  "version": 1,
  "author": 72,
  "slug": "previous-post",
  "draft": {
    "title": "First post",
    "content": "Hello",
    "cover_id": 1,
    "attachment_ids": [2]
  }
}
```

```sh
./artisan blog:import /private/backups/previous.json --author=1 --from-author=72
```

- Always supply `--author`. The account needs panel access and article listing permission. Backups require view, export and read access to all related fields. Imports require import, create and access to the selected relations. The file must identify the target author unless you explicitly map a different source with `--from-author`.
- Use the [legacy slug rules](#permalinks) with lowercase letters for `slug`. If no slug exists, a backup uses a value such as `article-7`. Check existing slugs and `BLOG_ALIASES` first. Duplicate slugs including trashed articles, another author's attachments or invalid children fail the entire import.
- Each successful import creates a new draft and its first revision. Existing records remain untouched. The old address redirects with HTTP 301 only after publication. Historical revisions, moderation logs, comments and account credentials are outside the transfer.
