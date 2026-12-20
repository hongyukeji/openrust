# 论坛

按[模块安装步骤](modules.md#installation)执行 `./artisan install:forum`，重新编译、迁移并授权。管理页面为 `/admin/forum-topics`。下文的后台路径相对[会话 API](admin.md#api) 前缀 `/api/admin/v1`。

作者通过 `POST /forum-topics` 创建自己的草稿，提供 `title`、`content` 和类型 `kind`，例如 `discussion`。编辑时提交当前[版本号](admin.md#record-version)。论坛使用版本号检测并发修改。

## 版块和版主 {#boards}

在 `forum-boards` 维护版块树。把 `forum.board.assign` 和 `forum.board.remove` 分配给版块管理员。版主需要明确的版块授权和 `forum.moderation.view_any`，父版授权不传递给子版。作者使用 `forum.topic.post`，携带 `board_id` 和草稿版本发帖。已关闭版块拒绝新帖。发帖后不能通过编辑或删除草稿绕过版主管理。在 `forum-moderation` 分别授予 `lock`、`unlock`、`move`。移动时需同时具备来源和目标版块权限，移动后保留锁定状态。勾选了无权操作的主题会整批回滚。

## 主题回复 {#replies}

网页接口 `GET /forum/topics/{topic}/replies?after=0` 和 `POST /forum/topics/{topic}/replies` 共用应用会话。访客可读公开版，会员可读会员版并携带 CSRF 令牌回复。提交 `content`、稳定的 `request_id`（16 至 64 个小写英文字母、数字或连字符）和可选的 `quoted_floor`。首次写入返回 201，同一作者在同一主题重复相同请求返回 200 和原楼层，复用标识但更换内容返回 409。每次最多读取 30 条可见回复，使用最后一个楼层号继续。版主按实际授权版块使用 `forum.reply.hide` 和 `forum.reply.show_reply` 隐藏或恢复回复，隐藏后保留楼层号。
