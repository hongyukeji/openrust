# Admin R7 macOS 逐页验收

[产品规格](../plans/admin-product.md#4-逐页功能设计) · [R7 待办](../todo.md#module-items) · [Admin 验收账本](admin.md)

<a id="r7-windows-module-consumers"></a>
## 2026-12-23 Windows 四模块消费者复核

隔离源码固定为 `e605d8f19`，使用 Windows x64、Rust 1.99.0、独立 SQLite 文件和本机 Docker 中的 MySQL、PostgreSQL。与下方 macOS 候选 `40ae65b8c` 核对应用、框架、四模块、配置、路由、资源和两份 Cargo 锁文件，无产品差异。本机结果与原 66 页、13 个用户故事及分角色流程证据一并使用，各证据保留原平台和范围。

首轮 Windows 的 `admin_modes` 在 MySQL、PostgreSQL 进入纯 API 冷编译后达到用例的 300 秒进程上限。改为先用构建守卫在同一缓存编译纯 API 宿主，实际 600.53 秒，再由原用例运行。CMS 浏览器首轮缺少 Playwright 模块路径，复跑使用本机固定 Playwright 与 Chromium 路径。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test admin_modes -- --exact mysql postgres sqlite --test-threads=1 --nocapture` 通过 3 项，合计 230.73 秒。三库均用内置后台与纯 API 两个实际应用进程共享隔离数据库，核对 Blog 与 Forum 路由、后台授权、跨作者拒绝、撤权、数据读写及版本冲突。日志见 `target/tmp/r7native/admin-retry.log`。
- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test cms_portal -- --exact portal_uses_only_active_public_sources --nocapture` 通过 3 项。SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别耗时 121.67、93.17、96.10 秒。实际 Chromium 在 390 和 1440 像素宽度验证公开聚合和原站跳转。双进程 HTTP 验证撤稿与成员可见性收紧，CMS 单开、加 Blog、加 Forum 和四模块组合各验证未加载入口与数据恢复。日志见 `target/tmp/r7native/cms-retry.log`。
- R7-10.03 本机证据包含同产品候选的投稿、审核、撤稿、举报、申诉和 13 个用户故事，以及本批 Windows 三库交叉复验。已有 19 步装配矩阵保留 R4 原验收基线。最终候选的完整安装和平台组合仍走 R7-10.01，实体设备及用户现场按 R7-10.02 的[外部条件](../todo.md#external-acceptance)验收。

## 候选与范围

2026-12-22，冻结的产品源码为 `40ae65b8cf261067493a7a0bd89b87032f679c6e`。在 macOS 27.3 ARM64、Rust 1.100.0、Node 24.20.0、Playwright 1.63.0 下，通过 `admin-forum-final` 守卫运行隔离源码 `target/tmp/admin-relations/catalog315`。根应用和验收包分别使用下列 SHA-256 的锁文件。另逐字节核对产品目录、应用清单和锁文件中的 5,935 个受控文件。

- `Cargo.lock` 为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。
- `tests/acceptance/Cargo.lock` 为 `d356a0e742077b58e8e4eec1801a8d2ecbd9697fde647989e316f67925557270`。

交付前快进合入 `dd8a0194a`，远端变更为扩展生命周期测试的 Rust 迁移及相关文档。产品源码、锁文件和相关 Admin 测试与冻结候选一致，合入后重跑全仓及受影响验收目标的严格检查。本轮逐页和权限回归位于 `981d80e1f`。

目录和权限由包含 Admin、Blog、CMS、Forum 的应用验证。按操作另启对应 feature 的实际宿主，纯 API、Fortify、生成资源和 Pennant 使用同一候选源码并记录夹具改动。每个夹具通过 Artisan 迁移独立的 SQLite 或容器内的 MySQL 8.4、PostgreSQL 18。多个进程只在对应测试内共享库，通知使用隔离 SMTP、站内信或测试渠道。账号、数据和服务凭据均由本地测试夹具提供。

## 逐页实测

两个视口各有 66 条唯一记录，共 132 条。56 个目录入口与 7 个个人入口加载后检查实际内容及横向溢出，登录、会话失效和未知入口分别检查表单与错误结果。三身份矩阵验证 55 个读取入口，管理员全部为 200，访客全部为 401，仅具备后台准入的账号有 50 个为 403，另 5 个返回授权后的数据。生成器另验 POST 的权限和异常。目录、权限矩阵和重启三项退出 0。36 个操作回归中，35 个首轮通过，扩展清单修正夹具后定向复跑退出 0。暗色对 54 个菜单页各跑一次 390px 和 1440px。18 种登录语言同时检查方向、资源版本和缓存。

| 编号 | 操作者与操作 | 权限和异常路径 | 证据入口 |
| --- | --- | --- | --- |
| L01 | 两账号密码登录轮换 CSRF，Fortify 完成挑战，浏览器验通行密钥 | 错密码 401，失效的恢复码拒绝 | INSTALL、MATRIX、LINKS captcha |
| L02 | 退出、重新登录并回到获准的书签 | 旧会话 401，撤权后不能恢复旧页面，写请求不重放 | MATRIX、LINKS login |
| L03 | 管理员访问未知编号，模拟一次读取中断后浏览器重试 | 未知编号 404，局部错误保留工作区 | MATRIX、LINKS resource_links、personal_tasks |
| W01 | 站长看开站引导、待办和未读，标读后回查时间 | 仅准入账号仅得授权数据，媒体卡片单次 503 可独立重试 | MATRIX、LINKS personal_tasks |
| W02 | 管理员切换概览口径，打开对应明细核对统计 | 空样本显示空态，普通账号仅见许可范围 | MATRIX、LINKS personal_tasks |
| P01 | 本人更新允许修改的资料，刷新后读取 | 访客 401，宿主接管的字段不可经后台覆盖 | MATRIX、LINKS personal_profile、INSTALL |
| P02 | 本人通过当前密码校验，改密后用新密码登录 | 错误口令 422 且会话有效，成功后旧会话和旧密码失效 | MATRIX、LINKS personal_profile |
| P03 | 本人查看设备并撤销另一台，Fortify 启用二次验证 | 访客 401，恢复码用过后拒绝 | MATRIX、INSTALL |
| P04 | 本人新建、预览、编辑、完成、重开和删除待办 | 另一位同权限管理员访问和写入 404，空标题不能提交 | MATRIX、LINKS personal_tasks |
| P05 | 本人按活动类型查询和查看记录，切换账号重新读取 | 访客 401，不能读取对方活动 | MATRIX、LINKS account_preferences |
| P06 | 两账号切换外观、布局和标签，刷新后读回个人偏好 | 账号间偏好隔离，禁用会话存储仍能使用页面 | LINKS account_preferences、resource_links |
| P07 | 收件人标读和恢复未读，独立 Worker 投递后刷新已登录会话 | 访客 401，其他账号无此通知，只重试失败项 | MATRIX、INSTALL、LINKS delivery_workers |
| B01 | 作者保存草稿、自动恢复、重读原文及版本 | 另一作者写入 404，并发冲突保留本地未送出的正文 | MATRIX、LINKS blog_autosave、REVIEWS |
| B02 | 审核员拒稿、重提审核、发布和撤稿，读回公开版本 | 权限不足或快照过时拒绝，批审失败回滚 | MATRIX、REVIEWS |
| B03 | 审核员读评论树、处理评论及相关举报，检查公开计数 | 无管理权 403，隐藏评论不公开，重复举报处理拒绝 | MATRIX、LINKS blog_comments、blog_reports |
| B04 | 作者批量移动可编辑草稿并复核分类和目标 | 不修改其他作者的草稿，目标范围受校验 | MATRIX、LINKS blog_categories |
| B05 | 有权管理员合并标签，回读文章关联 | 无权限 403，重复关联去重，注入写入失败时回滚 | MATRIX、LINKS blog_tag_merge |
| B06 | 版主按版块处理层级、受限及锁定版块 | 版块外用户、锁版违规发帖受限 | MATRIX、FORUM |
| B07 | 版主审核、移动和合并主题，查公开计数 | 跨版权限不符及旧审核结果被拒绝 | MATRIX、FORUM |
| B08 | 版主查看回复上下文、审核和隐藏恢复 | 锁帖拒绝新回复，无授权不能改正文或读私有附件 | MATRIX、FORUM |
| B09 | 版主查看举报、结案并读审计 | 版块外版主受限，重复操作不二次处罚 | MATRIX、FORUM |
| B10 | 版主处分和复核申诉，读回有效结果 | 越权申诉拒绝，迟到决定不覆盖新结果 | MATRIX、FORUM |
| U01 | 站长按成员标识查找，编辑登录信息并读回 | 无成员管理权 403，末位站长和本人受保护 | MATRIX、INSTALL、LINKS member_identifiers、ROLES |
| U02 | 站长创建、迁移前台分组成员，核对后台角色 | 分组不授予后台身份，撤权后分组读写拒绝 | MATRIX、INSTALL、ROLES |
| U03 | 角色管理员建角色，再为成员分配和撤销授权 | 仅后台准入 403，受保护角色及超出可委派范围的变更受限 | MATRIX、INSTALL、ROLES |
| U04 | 角色管理员读取权限矩阵并变更能力，复查旧入口 | 仅准入账号 403，撤权后重查受当前 Gate 约束 | MATRIX、INSTALL、ROLES |
| U05 | 菜单管理员查看树、同步和保存，切换账号重读 | 普通角色仅见自己的导航投影，写入 403，非法外链和旧书签受限 | MATRIX、INSTALL、MENUS |
| U06 | 站长按部门、岗位和前台分组预览数据范围 | 仅持委派角色无权写入全局范围，错配范围不放宽 | MATRIX、INSTALL、ROLES |
| U07 | 站长查看默认组织并维护下级列表 | 无组织管理权 403，默认组织及非空上级有保护 | MATRIX、INSTALL、LINKS organization_tree |
| U08 | 站长调整部门层级和顺序 | 上级成环与不匹配的组织约束拒绝 | MATRIX、INSTALL、LINKS organization_tree |
| U09 | 站长按部门维护岗位后查任职 | 无管理权 403，岗位不赋予后台角色，组织关系错配拒绝 | MATRIX、INSTALL、LINKS organization_tree |
| U10 | 站长用三级联动配置主职与兼任，变更后回读 | 换父级清除下级，错误组合拒绝，生效任职保持 | MATRIX、INSTALL、LINKS organization_tree |
| S01 | 站长改站名和描述，选公开 Logo 并在重启后读取 | 仅后台准入 403，未发布媒体不进入公开投影 | MATRIX、LINKS website_and_brand、RESTART |
| S02 | 站长发布品牌图片并核对登录及工作区展示 | 普通角色 403，未发布的私有媒体不可直接公开 | MATRIX、LINKS website_and_brand |
| S03 | 安全管理员更改登录标识、验证码和登录策略 | 过期快照 409，限流 429，不能关闭最后一种可用登录方式 | MATRIX、INSTALL、LINKS security_settings、captcha |
| S04 | 管理员测试磁盘读写、切换格式并读取既有图片 | 非法路径 422，探测失败 503 不改配置，旧快照 409 | MATRIX、INSTALL |
| S05 | 管理员配置发件人并通过本地隔离 SMTP 试发，短信使用 HTTP 夹具 | 无权限 403，错误值 422，拒信服务实际失败 | MATRIX、INSTALL、SMS |
| S06 | 设置管理员修改、恢复登记参数并比对场景状态 | 普通角色目录为空，错误类型或旧版本拒绝 | MATRIX、INSTALL、LINKS security_settings |
| S07 | 字典管理员管理类型并查看历史及当前修订 | 无字典权限 403，旧修订不能覆盖 | MATRIX、LINKS dictionary_order |
| S08 | 字典管理员重排项目，两进程回读顺序和历史 | 旧修订失败，非授权账号不能编辑 | MATRIX、LINKS dictionary_order |
| S09 | 媒体管理员上传、裁剪、迁移目录后读回引用 | 在用媒体不能删，无权限不可读和下载 | MATRIX、INSTALL、LINKS media_folders |
| S10 | 运营预览受众、发布及撤回公告，核对两进程工作台和历史 | 非收件账号不可见，陈旧修订被拒绝 | MATRIX、LINKS announcements |
| S11 | 模板管理员预览变量、发布与保存新草稿，两进程回读发布版 | 未登记变量或旧修订拒绝，仅准入 403 | MATRIX、LINKS message_templates |
| S12 | 运营员预览去重受众、确认派发，真实 Worker 发送测试通知 | 空受众或未授权的目标拒绝，重复提交不重发 | MATRIX、LINKS delivery_workers |
| S13 | 运营员定位失败项并重试，对照尝试数和实际收件 | 成功项不可重试，敏感地址不出现在公共投影 | MATRIX、LINKS delivery_workers |
| S14 | 派发人派发、改派，负责人完成并重读 | 普通成员只看本人收到的任务，发出列表和派发 403，改派后旧负责人受限 | MATRIX、LINKS team_tasks |
| S15 | 管理员排队导出，独立 Worker 执行，下载并核对字段 | 提交后撤权导致执行或下载拒绝，其他账号不能偷读 | MATRIX、LINKS queued_exports、batch_progress |
| J01 | 审计员按状态、时间、登录动作筛选并关联会话 | 普通账号 403，失败记录不回显凭据 | MATRIX、INSTALL、LINKS audit_links |
| J02 | 审计员查看同会话操作、请求结果及业务对象 | 普通账号 403，响应不含秘密、查不到他人会话 | MATRIX、LINKS audit_links |
| J03 | 处置人确认并处理风险，核对原始记录和处置审计 | 仅查看权的账号不能处置，普通账号 403 | MATRIX、LINKS security_events |
| J04 | 异常管理员选当前样本、看聚合并标记处理 | 普通账号 403，过期样本拒绝，输出脱敏 | MATRIX、LINKS exception_groups |
| M01 | 站长展开成员设备，单台及批量撤销并从第二进程复核 | 旧会话 401，口令错误 422，越权拒绝 | MATRIX、CATALOG、LINKS member_sessions |
| M02 | 运维员看 Worker 心跳，暂停再恢复指定队列 | 观察员不能暂停，未知队列 404，无心跳与零积压分开 | MATRIX、INSTALL、LINKS monitor |
| M03 | 运维员查失败任务、重试和批量移除，读回审计 | 失败载荷脱敏，重复标识和未授权操作拒绝 | MATRIX、INSTALL、LINKS monitor、queue_filters |
| M04 | 运维员核对批次进度、重试和取消，并定位实际 CSV 批次 | 非法游标 422，无权 403，未知成功数保持未知 | MATRIX、INSTALL、LINKS batch_progress、queue_filters |
| M05 | 运维员触发登记任务，第二进程读同次历史 | 互斥期间与未登记任务拒绝，不接受任意命令 | MATRIX、LINKS manual_schedule |
| M06 | 运维员探测缓存和锁后失效登记范围 | 无授权和无效范围拒绝，另一应用前缀的键保留 | MATRIX、LINKS cache_invalidation |
| M07 | 运维员查看运行时、版本和资源使用 | 普通账号 403，诊断不泄露内部路径及完整配置 | MATRIX、LINKS service_probes |
| M08 | 运维员查看数据库、缓存、队列探测及获准的扩展链接 | 区分未配置、故障和零积压，撤权 403 | MATRIX、LINKS service_probes |
| T01 | 开发者预览、生成、重编资源并用客户端打开新资源 | 仅准入 403，未知模型 422，生产 404，已有定制不覆盖 | MATRIX、GENERATE |
| T02 | 开发者读取已登记表的结构和外键 | 未登记 404，无权限 403，生产不可打开 | MATRIX、CATALOG、LINKS registered_schema |
| T03 | 开发者查看和搜索路由元数据，核对实际登记端点 | 普通账号 403，只投影该环境能公开的契约 | MATRIX、LINKS route_metadata |
| T04 | 开发者读和导出 OpenAPI，生成并运行客户端 | 无权 403，生产 404，内部元数据不外泄 | MATRIX、CATALOG、LINKS route_metadata、GENERATE |
| T05 | 开发者从页面发送允许的真实同源调试请求 | 按当前身份鉴权，非法路径拒绝，生产 404 | MATRIX、CATALOG、LINKS route_metadata |
| T06 | 获准账号对照 Artisan 和双副本的扩展清单、按名称筛选及查看详情 | 普通账号 403，损坏清单 503，查看或预览不修改清单 | MATRIX、EXTENSIONS |
| T07 | 设置管理员停用与恢复登记的 PNG、PDF，核对第二副本的上传及审计 | 普通角色写入 403，旧快照 409，未知恢复项 404，停用后上传 422 | MATRIX、EXTENSIONS、PENNANT |

## 复跑和原始证据

所有下列验收使用同一守卫工作流。日志目录为 `target/tmp/admin-relations/r7-pages/`。除原始目录汇总外，每页可在 `catalog.log` 凭页号查到对应视口和 HTTP 或界面结果。在 `catalog.log` 的 `R7 检查` 与 `R7 通过` 可核对实际 GET 路径及三种身份的返回码。业务回归经真实 HTTP 或独立 Worker 验证，按需要检查数据库和浏览器。

```sh
./scripts/check --workflow admin-forum-final --source target/tmp/admin-relations/catalog315 --disposable -- \
  cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client \
  --test admin_install -- --exact --test-threads=1 --nocapture \
  variants::complete_page_catalog page_checks::page_authorization_matrix \
  variants::site_keeps_settings_and_private_work_after_restart
```

| 证据 | 验收入口及日志 |
| --- | --- |
| CATALOG、MATRIX、RESTART | 上述三个目标函数，见 `catalog.log`。初次权限矩阵把仅有准入的角色当作具备待办读取能力，实际返回 403。调整为先验 403，再用同权限的第二位管理员验所有权 404，保留两条断言。见 `matrix-a.log`、`matrix-b.log`。 |
| INSTALL | 同一测试目标选 `variants::browser_fortify`、`variants::browser_sync`、`variants::database_queue`、`variants::passkeys` 和首次 `variants::complete_page_catalog`，5/5，见 `install.log`。另跑 `variants::api_only` 和 `variants::bundled_ui`，2/2，见 `startup.log`。纯 API 的界面和静态资源均为 404，内置界面与发布资产逐字节一致。 |
| LINKS | 将目标换为 `--test admin_links`，用 `--exact --test-threads=1 --nocapture` 选择下列用例。见 `actions.log`。上表按用例名片段定位。 |
| MENUS、ROLES、GENERATE | 分别运行 `--test admin_menus`、`--test admin_roles` 和 `--test admin_generate`，4/4、5/5、3/3，均退出 0。各有同名日志。ROLES 包含 SQLite、MySQL、PostgreSQL 的 TypeScript 客户端。GENERATE 在独立宿主预览、生成及重编资源，核对纯 API 和内置后台两种模式的定制保护。 |
| REVIEWS、FORUM | `--test blog_reviews` 5/5 与 `--test forum_moderation` 9/9，均退出 0。三库、两应用进程及适用的独立 Worker、客户端。分别见 `blog_reviews.log`、`forum_moderation.log`。 |
| EXTENSIONS | `--test admin_links -- --exact package_catalog_matches_artisan_and_does_not_activate_features --nocapture` 首轮因共用邮件夹具设置了 `ADMIN_MAILER`，使 Provider 加载 `admin` 配置组。将邮件变量限于相应用例，保留配置组缺失与显式加载两个分支。定向复跑退出 0。见 `actions.log`、`extension-catalog.log`。 |
| SMS | `--test admin_sms -- --test-threads=1 --nocapture`，4/4，退出 0。使用本地协议夹具和独立 Worker。见 `admin_sms.log`。 |
| PENNANT | `--test admin_databases -- --exact pennant::personal_switches --nocapture`，1/1，退出 0。隔离应用在 Provider 登记个人试用，浏览器切换后从宿主入口读到新值，检查本人范围。上传格式的站点开关由 MATRIX 和 EXTENSIONS 验收。见 `pennant.log`。 |
| 性能与跨引擎 | `--test admin_query_profile -- --test-threads=1 --nocapture`，3/3，退出 0。SQLite 页长 1、20、100，各取样 6 次，文章、主题、成员、分类和标签候选查询数分别保持 8、6、20、5、5，两组文章详情均为 13 次。见 `admin_query_profile.log`。另用 `--test admin_preview -- --exact preview --nocapture`，1/1，退出 0。Chromium 模拟 Pixel 5、WebKit 模拟 iPhone 13、Firefox 桌面通过文章工作流、键盘与撤权测试。见 `preview.log`。 |
| 格式与静态检查 | 根 `--final-checks`，验收包 `cargo fmt --manifest-path tests/acceptance/Cargo.toml --check` 与 `cargo clippy --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client --test admin_install --test admin_links -- -D warnings` 均退出 0。见 `strict.log`、`nested.log`。 |

页面操作选用以下 36 个回归。

```sh
./scripts/check --workflow admin-forum-final --source target/tmp/admin-relations/catalog315 --disposable -- \
  cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel,admin-client \
  --test admin_links -- --exact --test-threads=1 --nocapture \
  login_restores_only_authorized_pages_without_replaying_writes \
  personal_tasks_remain_private_across_browser_and_api \
  personal_profile_and_password_require_the_current_identity \
  account_preferences_and_activity_follow_the_signed_in_member \
  organization_tree_and_assignments_follow_current_parents \
  member_identifiers_are_editable_only_for_authorized_accounts \
  queued_exports_recheck_permissions_and_projection_before_download \
  member_sessions_end_on_the_other_replica_after_one_or_bulk_revocation \
  website_and_brand_share_only_published_media \
  security_settings_preserve_access_and_reject_stale_changes \
  media_folders_preserve_referenced_files_across_replicas \
  dictionary_order_and_history_follow_current_revision \
  message_templates_keep_published_content_across_replicas \
  announcements_preserve_audience_and_history_across_replicas \
  delivery_workers_keep_the_audience_and_version_and_retry_only_failures \
  team_tasks_follow_the_current_assignee_only \
  audit_links_one_session_without_credentials_or_cross_account_disclosure \
  security_events_keep_originals_and_require_a_response_grant \
  exception_groups_hide_secrets_and_only_resolve_current_samples \
  monitor_separates_empty_queues_from_worker_presence_and_audits_each_result \
  service_probes_distinguish_failed_and_unconfigured_queues \
  registered_schema_is_local_read_only_and_reports_foreign_keys \
  route_metadata_and_api_documentation_follow_developer_permissions \
  resource_links_respect_identity_and_current_permissions \
  captcha_refresh_and_login_follow_security_settings \
  batch_progress_pages_distinguish_success_skips_and_unknown_counts \
  queue_filters_apply_before_pagination_and_links_preserve_destination \
  manual_schedule_enforces_locks_and_records_the_last_result_on_both_replicas \
  cache_invalidation_respects_registered_scopes_and_application_prefixes \
  package_catalog_matches_artisan_and_does_not_activate_features \
  blog_autosave_protects_unsent_text_after_conflict \
  blog_categories_move_only_visible_editable_drafts \
  blog_tag_merge_is_scoped_and_atomic \
  blog_tag_merge_rolls_back_a_failed_pivot_write \
  blog_comments_preserve_tree_and_check_moderation \
  blog_reports_limit_access_and_moderate_once
```

## 发布接续

- 本候选在 macOS 通过隔离的 `docker compose config --quiet`。Rust 1.99.0 的 `cargo tree --locked -p openrust --target x86_64-unknown-linux-gnu --edges normal,build` 分别加 `--features standalone`、`--features standalone,admin,blog,cms,forum`，两组合的锁定依赖图均解析成功。见 `preflight.log`，退出 0。本机 Docker 引擎为 Linux ARM64。实际 Linux x64 Release、完整安装预设和容器需到已核实的原生隔离主机及 Docker 权限可用后复验。
- 使用 [REL-V01 候选矩阵](../todo.md#rel-v01-candidate-matrix) 固定最终提交、两份锁文件、Rust 1.99.0 和安装后真实 features，再分别运行默认及完整安装组合。按 [P0-09 与 P0-10](rel-v01-msrv.md) 记录平台原生独立制品、容器、HTTP、Artisan、Worker、迁移重跑、原位重装和优雅关停。
- 实机与用户现场使用同一最终候选。实体触屏、屏幕阅读器、人工视觉体验、真实通行密钥和用户签收独立留证。Windows 在最终候选确定后再开始。三浏览器的代表用例、尺寸模拟、协议夹具和本机双进程的适用范围见上述日志。
