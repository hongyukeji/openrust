# Forum

Follow [module installation](modules.md#installation) with `./artisan install:forum`, rebuild, migrate and grant access. Manage records at `/admin/forum-topics`. Management paths below are relative to the [session API](admin.md#api) prefix `/api/admin/v1`.

Use `POST /forum-topics` to create your own draft. Supply `title`, `content` and a `kind` such as `discussion`. Submit the current [revision](admin.md#record-version) on edits to detect concurrent changes.

## Forum boards and moderators {#boards}

Use `forum-boards` to manage the board tree. Grant `forum.board.assign` and `forum.board.remove` to administrators. A moderator also needs an explicit assignment on the board and `forum.moderation.view_any`. Parent assignments do not grant access to child boards. Authors use `forum.topic.post` with `board_id` and the draft version to open a discussion. Closed boards reject new topics. After posting, authors cannot bypass moderation through draft editing or deletion. In `forum-moderation`, grant `lock`, `unlock` and `move` separately. Moving a topic requires access to both boards and preserves the lock. If any selected topic is outside the current scope, the batch rolls back.

## Browse boards and topics {#reading}

Run `./artisan module:migrate Forum --force` after upgrading an existing forum. Existing boards start unlocked. Open `/forum` to browse sections, `/forum/boards/{board}` for child boards and topics, and `/forum/topics/{topic}` to read a thread. These pages work without JavaScript. Follow the page links to see more boards (30 per page by position and ID), topics (20 per page by descending ID), and replies (30 per page by floor number).

Guests can read a thread only when the board and every ancestor are `public`. A `members` board anywhere on that path requires sign-in. A `closed` board on the path makes both the pages and replies endpoint return 404. Moving a board changes its audience. Moderator grants stay local to each board.

Enable `locked` in the board editor to keep the board readable while rejecting new topics, incoming moves and new replies with 409. Child boards have their own locks. Unlocking a board leaves individually locked topics locked.

## Topic replies {#replies}

The Web endpoints `GET /forum/topics/{topic}/replies?after=0` and `POST /forum/topics/{topic}/replies` share the application session. Public boards accept guest reads. Members can read members-only boards and post with a CSRF token. Send `content`, a stable `request_id` of 16 to 64 lowercase ASCII letters, digits or hyphens, and an optional `quoted_floor`. The first write returns 201. Repeating the same request as the same author in the same topic returns 200 with the original floor. Reusing the ID with different content returns 409. Read up to 30 visible replies per page. Continue after the last floor. Moderators with `forum.reply.hide` or `forum.reply.show_reply` can hide or restore a reply within their assigned boards. Hidden floors stay reserved.
