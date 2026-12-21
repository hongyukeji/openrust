# Forum

Follow [module installation](modules.md#installation) with `./artisan install:forum`, rebuild, migrate and grant access. Manage records at `/admin/forum-topics`. Management paths below are relative to the [session API](admin.md#api) prefix `/api/admin/v1`.

Use `POST /forum-topics` to create your own draft. Supply `title`, `content` and a `kind` such as `discussion`. Submit the current [revision](admin.md#record-version) on edits to detect concurrent changes.

## Forum boards and moderators {#boards}

Use `forum-boards` to manage the board tree. Grant `forum.board.assign` and `forum.board.remove` to administrators. A moderator also needs an explicit assignment on the board and `forum.moderation.view_any`. Parent assignments do not grant access to child boards. Authors use `forum.topic.post` with `board_id` and the draft version to open a discussion. Closed boards reject new topics. After posting, authors cannot bypass moderation through draft editing or deletion. In `forum-moderation`, grant `lock`, `unlock` and `move` separately. Moving a topic requires access to both boards and preserves the lock. If any selected topic is outside the current scope, the batch rolls back.

Grant `forum.board.view_any` and `forum.board.fields.moderator_ids.read` to filter boards by serving moderators. Look up candidates with `GET /forum-boards/options/moderator_ids?filter=1&search=Lee`. Use `GET /forum-boards?related[moderator_ids]=2` for boards assigned directly to member 2. Add `tree=1` to keep the full visible hierarchy in `data` and get direct matches in `matched_ids`. Ancestors provide context and imply no permissions. Change assignments through the assign and remove actions.

## Browse boards and topics {#reading}

Run `./artisan module:migrate Forum --force` after upgrading an existing forum. Existing boards start unlocked. Open `/forum` to browse sections, `/forum/boards/{board}` for child boards and topics, and `/forum/topics/{topic}` to read a thread. These pages work without JavaScript. Follow the page links to see more boards (30 per page by position and ID), topics (20 per page, pinned first and descending ID within each group), and replies (30 per page by floor number).

Guests can read a thread only when the board and every ancestor are `public`. A `members` board anywhere on that path requires sign-in. A `closed` board on the path makes both the pages and replies endpoint return 404. Moving a board changes its audience. Moderator grants stay local to each board.

Enable `locked` in the board editor to keep the board readable while rejecting new topics, incoming moves and new replies with 409. Child boards have their own locks. Unlocking a board leaves individually locked topics locked.

## Follow and bookmark topics {#marks}

Run `./artisan module:migrate Forum --force` after rebuilding. Signed-in members can follow a discussion or save a bookmark from the topic page. Open `/forum/marks/follow` or `/forum/marks/bookmark` to review your own lists. Removing a bookmark leaves the follow intact.

Submit a session form with CSRF protection to `POST /forum/topics/{topic}/marks/{kind}`, where `kind` is `follow` or `bookmark`. Set `enabled` to `1` to add or `0` to remove. Repeating the request keeps that state. A successful request redirects to the topic. Each page checks up to 20 records in reverse insertion order and hides inaccessible topics. Follow the next link even if a page has no visible results. Merging discussions transfers both lists to the destination and combines duplicate entries.

## Mentions and notifications {#inbox}

Mention a member in a topic body or reply with the handle shown next to their post, such as `@#2`. Separate the handle from words with spaces. The first ten distinct positive member IDs are considered. Authors do not notify themselves. A mention and a follow produce one notification for the same reply. Bookmarking alone sends no alerts.

Notifications are saved when content becomes visible for the first time. Pending, rejected or replayed submissions do not send alerts. Edits and restoring a hidden reply do not repeat the notification. The message contains no copy of the post. Open `/forum/inbox?unread=1` to see unread messages. Opening a link checks current access. Marking it as read updates the same `forum.interaction` entry in the [Admin inbox](admin.md).

## Send a private message {#direct}

The standard `forum` preset includes Chat through `admin-api`. Run `./artisan migrate --force` to create the chat tables. Configure [Reverb](reverb.md) for live updates. Signed-in members can message other authors from topics and replies. A custom host without Chat omits these links.

Select **Block direct messages** in a conversation to stop new messages in both directions. Both participants keep their history. Only the person who set the block can remove it. It does not change access to public rooms.

Chat uses the current session and CSRF token. Submit `{"blocked":true}` or `{"blocked":false}` to `POST /chat/blocks/{id}`. For `POST /chat/messages/direct/{id}`, include `body` and reuse the same `request_id` for retries. Use 16 to 64 lowercase ASCII letters, digits or hyphens. An identical retry returns the existing message with HTTP 200. A different recipient or body with the same key returns 409. The private channel only signals a refresh. The browser retrieves history again after reconnecting and merges by message ID.

## Topic replies {#replies}

The Web endpoints `GET /forum/topics/{topic}/replies?after=0` and `POST /forum/topics/{topic}/replies` share the application session. Public boards accept guest reads. Members can read members-only boards and post with a CSRF token. Send `content`, a stable `request_id` of 16 to 64 lowercase ASCII letters, digits or hyphens, and an optional `quoted_floor`. The first write returns 201. Repeating the same request as the same author in the same topic returns 200 with the original floor. Reusing the ID with different content returns 409. Read up to 30 visible replies per page. Continue after the last floor. Moderators with `forum.reply.hide` or `forum.reply.show_reply` can hide or restore a reply within their assigned boards. Hidden floors stay reserved.

## Report and review content {#reports}

After upgrading, run `./artisan module:migrate Forum --force`. Signed-in members can expand Report on a topic or reply and enter a reason of 1–500 characters. The form sends the CSRF token and `reason` to `POST /forum/topics/{topic}/reports/{floor}`. Floor 0 identifies the topic. The first report saves the original board and text. Repeating the same reason for the same target creates no additional case. Changing the reason returns 409. Members cannot report their own or inaccessible content.

Open `/admin/forum-reports` to search reasons or filter by the original board, topic or progress. Reviewers need a moderator grant on the current board, `forum.report.view_any` and `forum.report.view`. Neither the reporter nor the author can review their own case. After a move only moderators of the destination board can handle it.

Grant actions under `forum.report.` individually. Use `accept` then `refer`, or `dismiss` before closure. Each action takes the current record version and a `decision`. Closing with `close_topic` requires the list, view and lock abilities under `forum.moderation`. Closing with `close_reply` requires the list, view and hide abilities under `forum.reply`. If the target version changed, closure returns 409. Review the current content before proceeding. The case records the final reviewer, decision, outcome and time.

## Pin, feature and search topics {#highlights}

At `/admin/forum-moderation`, filter topics by author, lock status, pin or featured status. Grant `forum.moderation.pin` and `forum.moderation.feature` separately to board moderators. Select one or more topics to toggle the corresponding flag. The action API expects an `enabled` boolean and the current record versions. A stale version or an unchanged flag returns 409.

Board search matches literal substrings of up to 100 characters in titles, bodies and visible replies. It accepts Chinese text and treats `%` and `_` literally. Select Featured to narrow the results. Try `/forum/boards/7?search=Rust&featured=1`. Follow the page links to keep the filters.

## Merge topics and repair counts {#merge}

Run `./artisan module:migrate Forum --force` after upgrading. In Moderation, use `merge` on the source topic with its current revision, the destination `target_id` and the destination revision `target_version`. Reviewers must moderate both boards and have `forum.moderation.merge`, permission to view and move topics, list and view replies, and list reports. Check the destination audience first. Merging a members-only topic into a public board exposes its visible content to guests.

The original title and body become a reply, followed by the original replies with their authors, quotes and hidden states preserved. Old web links redirect when the destination is readable and return 404 otherwise. There is no undo action. A locked destination, unresolved source reports, stale revisions or duplicate request IDs from the same author return 409. Rolling back the redirect migration fails when merged topics exist to protect their mappings.

Grant `forum.moderation.recount` to run `recount` and rebuild the allocated floor count and the timestamp of the final reply. Hidden replies keep their floor numbers. Board search reads current records, so searching for the original text finds the destination topic.

## Edit replies and inspect history {#edits}

Run `./artisan module:migrate Forum --force` after upgrading. Authors can expand Edit reply under their own visible replies on an unlocked board and topic. The form posts the CSRF token, current `version` and `content` of 1–20,000 characters to `POST /forum/topics/{topic}/replies/{floor}/edit`. Saving returns you to the same floor. A stale version returns 409. Reload and check the current text before editing again. Locks prevent edits. Hidden replies and attempts to edit another member's reply return 404.

In the Replies detail view, moderators can inspect the contents before the last ten edits. Access follows the current board when a topic moves. Public pages and the replies endpoint show only current text. Retrying the original post requires the original content and quote and preserves subsequent edits.

## Topic and reply attachments {#attachments}

Select up to eight files from your own media library in a topic draft. Selecting files requires `admin.media.view`. Uploading also requires `admin.media.upload`. Check the audience before posting or moving a topic. Guests can download attachments on public boards.

When posting a reply, optionally include `"attachment_ids": [12, 23]`. Each ID must be unique and belong to you. Retrying requires the same set of attachments. Changing the set returns 409. The `attachments` array on each listed reply contains only IDs and names. Editing the text preserves the attachments.

Select a file name under a post to download it. `GET /forum/topics/{topic}/files/{floor}/{media}` uses floor 0 for the topic. Each download checks access to the current board and its ancestors. Hiding a reply disables downloads until it is restored. After a merge, use the new link on the destination floor. Linked files cannot be deleted from the media library.

## Review before publishing {#review}

Run `./artisan module:migrate Forum --force`. Enable **Review before publishing** on the board that receives new posts. This setting is off by default and applies to that board only. It covers new topics, replies and changes to reply text. Existing posts stay visible when you enable the setting. Turning it off does not release pending posts.

Filter the moderation desk or the replies list by **Pending review**. Assign moderators to the current board and grant the relevant `forum.moderation.approve`, `forum.moderation.reject`, `forum.reply.approve` or `forum.reply.reject` permission. A moderator cannot review their own post. A decision requires the current revision. Refresh after a 409 and inspect the latest content before retrying.

Pending and rejected posts are excluded from public reading, search and downloads. A pending reply reserves its floor and returns `state: "pending"` alongside `floor`. Editing a visible reply on a moderated board hides it until another approval. Restoring a hidden reply cannot bypass review.

## Post limits and spam review {#posting}

Set these values in the application environment. To customize the configuration, run `./artisan vendor:publish --tag=forum-config` and edit `config/forum.rs`. Rebuild after changing Rust configuration, refresh the configuration cache and restart workers and HTTP processes.

- `FORUM_POSTS_PER_MINUTE` defaults to 60 per account across boards. Topic submissions, new replies and edits that change a reply share the allowance. Set 0 to turn off the limit. A full allowance returns 429. Identical reply retries do not consume another slot. Once reserved, a slot can remain in use even if the database write later fails.
- `FORUM_MAX_LINKS` defaults to 8. More occurrences of `http://` or `https://` in the title and text send the post to [review](#review). With 0, any such link triggers review.
- `FORUM_REVIEW_TERMS` defaults to empty. Separate up to 100 literal phrases with commas. Each phrase can take up to 256 bytes. Matching ignores case. A match requests review even on a board with automatic publishing.

The rate limiter uses the configured cache. Replicas need a common store with atomic locks to enforce a shared limit. Cache failures during reservation return 503. Clearing counters resets the allowance.

## Queue moderator decisions {#queued-review}

Use the standard Admin batch endpoints on `forum-moderation` and `forum-replies`. Choose `approve` or `reject`. For example, send `{"ids":[11,12],"versions":{"11":2,"12":3}}` to `POST /api/admin/v1/forum-moderation/bulk/approve/batches`. This queues the moderator’s decision. It does not send the content to another service.

Use an asynchronous queue with the batch migrations applied. With the database queue, start `./artisan queue:work database --queue=default`. The sync connection returns 503 for this endpoint. A 202 response means the job was queued. Append `/{batch}` to the same endpoint and use GET to check the result. The worker checks the current permissions, board, pending status and versions again. A stale decision, a lost permission or an intervening edit fails the whole batch. Refresh and review the current text before submitting a new decision.

## Screen pending text {#screening}

In the root application, Forum includes [content moderation](./content-moderation.md) through the Admin API. Configure a default driver that supports text, rebuild and run `./artisan module:migrate Forum --force`. Use the record ID and revision from the moderation desk or reply manager. Run the command only if you can share the original text with that driver. It sends the title and body for topics and the body for replies. Attachments are excluded.

```sh
./artisan forum:screen topic 11 2
./artisan forum:screen reply 35 1
```

The command waits for a response. The screening advice column suggests approval, review or rejection. A moderator [decides whether to publish](#review) and the decision clears the advice. The command fails if the revision changed, advice already exists or a moderator acted first. Refresh the record before retrying. Driver failures and partial text coverage never authorize publication. Concurrent calls may incur multiple charges even though only one suggestion is stored per revision.

## Board restrictions and appeals {#appeals}

Run `./artisan module:migrate Forum --force`. In [Reports](#reports), open a case closed by locking a topic or hiding a reply. Choose **Mute** or **Ban** and specify a reason visible to the member and a duration of 1 to 525600 minutes. The moderator needs a board assignment, report access, `forum.report.mute` or `forum.report.ban`, and both `forum.appeal.view_any` and `forum.appeal.view`. Recheck the record if its revision changed, the content was restored, this report already led to a restriction or the member already has an active restriction on this board.

- Muted members can read and report content. They cannot post topics, reply or edit their replies on this board.
- A ban also prevents that account from accessing the board's topics, search, replies and files. Other boards are unaffected. Signed-out visitors can still read public boards.
- Signed-in members can follow the link on the forum home page to `/forum/appeals` to see their own restrictions and UTC deadlines. They can submit one appeal of up to 1000 characters before expiry. The restriction stays in effect during review.

Filter **Appeals** by member, board, kind, decision status or expiry time in Unix seconds. Use `forum.appeal.release` to lift a restriction early or `forum.appeal.uphold` to uphold a decision. Once appealed, only another moderator assigned to that board can review the case. Provide a reason and the current revision. Stale submissions return 409. Access resumes on the next request after expiry without a worker. The status retains the decision history. Lifting or expiring a restriction does not unlock topics or restore hidden replies.

## Recover reviews and forum data {#recovery}

If a review worker stops, check the batch status. Set the database queue reservation period `DB_QUEUE_RETRY_AFTER` longer than the worker timeout. Restart the worker and let it process expired reservations. Review jobs have one automatic attempt. For a failed batch, check publication state, audit records, pending revisions and moderator permissions. Use `./artisan queue:retry-batch <batch-id>` only after confirming the action did not take effect and the original decision still applies. Reconcile completed or uncertain outcomes before submitting anything else.

The database determines topic and reply visibility. Keep the origin's `no-store` response directive at reverse proxies. Never share pages or attachments across members. Posting limits use separate cache counters.

1. Pause writes and scheduled jobs. Drain active jobs and stop workers. Record the application version, protect keys and configuration, and back up the entire site database and private files at the same point in time. Local files default to `storage/app/private`. Keep matching object versions when using remote storage. Exporting only `forum_*` tables loses users, permissions, notifications and media references.
2. Create a new SQLite copy with `VACUUM INTO`, use `mysqldump --single-transaction --quick --hex-blob` for MySQL InnoDB, or run `pg_dump -Fc` for PostgreSQL. Store backups outside public directories and restrict access. Restore to an empty database and separate files directory. Run `PRAGMA integrity_check` on SQLite, import with `mysql` on MySQL or use `pg_restore --single-transaction` on PostgreSQL. Retain the original database and files.
3. Start the same application version with isolated cache, queues and outbound delivery. Check migration records, permissions, reply order, references and attachment bytes. Try a private download both as a guest and as a member. Stop if any file is missing or access is incorrect. Switch database and file settings together and restart processes. You can switch back before reopening writes. If the new site has accepted writes, pause them and reconcile changes before rolling back.
