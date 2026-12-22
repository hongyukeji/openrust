# CMS 验收账本

## 2026-12-22 CMS-05／07 页面预览与广告位联验 {#preview-placements}

基于 `870804a3c` 的产品源码加本批回归。macOS ARM，守卫工作流 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/catalog315`。复用现有签名预览入口和广告位用例。

- 同一页面使用两处活动广告位和一个空位。作者的签名预览显示自己的投放，另一位已授权作者使用同一签名仍返回 404。同名的另一个所有者广告位不出现在预览或公开页。
- 停用主位后，原签名预览和公开页均立即移除主位及轮播脚本，侧位继续展示。旧广告媒体返回 404，过期版本提交返回 409。保留预览禁止索引与实际媒体、链接及转义原有断言。
- `cargo test --locked -p module-cms --features openrust-admin/ui --test sections -- delivery::placement_scope_media_and_unsafe_destinations --exact --nocapture` 通过。SQLite 直接运行，MySQL 8.4.13 和 PostgreSQL 18.7 分别由仓库的临时数据库夹具运行，各 1/1。全仓格式及受影响目标严格 Clippy 通过。日志 `target/tmp/admin-relations/cms-ad-preview315.log`。框架更新至 `2bdb5a213` 后，SQLite 同入口复验 1/1，针对性严格 Clippy 再次通过，见 `r7-products315.log`、`cms-ad-lint315.log`。本批通过测试宿主 HTTP 入口核验组合，实体设备和正式部署继续按发布矩阵验收。

## 2026-12-22 CMS-PERF 三库发布构建基线 {#performance-baseline}

应用、框架和 CMS 源码与 `1c5cb33c1` 一致。隔离源码在 `target/tmp/admin-relations/perf312`，工作流 `cms-perf-final`。应用按 `--release --no-default-features --features admin-api,cms` 构建，Rust 1.100.0，发布夹具二进制 332,719,200 字节。宿主为 macOS 27.3、Mac16,5、16 个物理核、64 GiB，开始负载 5.21/6.83/10.94。Docker Linux ARM64 16 vCPU、7.65 GiB。SQLite 进程内使用临时库，MySQL 8.4.13、PostgreSQL 18.7 使用各自的独立容器，数据库及连接池沿用同一夹具默认值。

```sh
./scripts/check --workflow cms-perf-final --source target/tmp/admin-relations/perf312 --disposable -- cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test cms_performance -- --test-threads=1 --nocapture
```

真实 Artisan 迁移、HTTP、调度和 Worker 验证六个场景。随机种子 20261220，10 次预热，每轮 100 次，取三轮 p95 的中位数。SQL 监听与 EXPLAIN 在独立诊断请求上运行，计时请求不启用监听。下表单位为毫秒，双列分别为所示数据规模。争用列是单轮全部请求（包括预期 409）的 p95。

| 数据库 | 列表 10／50 条 | 公开块 1／100 个 | 树深 8／128 层 | 拒绝环 8／128 层 | 32 客户端争用 |
|---|---:|---:|---:|---:|---:|
| SQLite | 4.882／4.863 | 4.420／49.183 | 18.494／18.776 | 6.525／7.199 | 149.378 |
| MySQL 8.4.13 | 8.340／10.527 | 6.697／59.399 | 28.345／28.316 | 12.952／12.816 | 72.106 |
| PostgreSQL 18.7 | 7.513／7.709 | 6.056／59.144 | 28.497／28.674 | 14.200／14.692 | 73.580 |

- 列表使用 100,000 条内容、1,000 个栏目和三种语言，两种分页每次都是 2 条 CMS 数据查询，响应 2,053／9,787 字节。对实际 SQL 和绑定做 EXPLAIN，三库均使用栏目关系索引。比较不包含固定认证查询。
- 一到一百个首页区块共享 10 个实际上传媒体和 5 篇文章。正文数据均为 2 次查询，算入主题和导航为 4 次。响应体 4,198／50,552 字节，核对顺序、转义和文章输出。
- 树包含 10,000 个测试节点加 1 个常规种子。深度增长时读取仍为 1 条查询，构造环返回 422，使用 4 条查询，原父节点和修订保持原值。两个所有者同时移树，三库均提交并且没有孤儿，单次 10～26 毫秒。
- 同库两副本、两种语言逐次验证 100 次更新、20 次撤稿。每次提交后另一副本读到当前结果。通过 Artisan 清空应用缓存后再次核对。
- 每库 100 个争用组，每组 32 个客户端，均恰好一写入成功。每库 100 次成功、3,100 次明确冲突、零 5xx，核对两副本读回和修订记录。两个调度进程扫描 100 篇到期任务，强制终止已领取任务的测试 Worker，再由两个独立 Worker 恢复。100 篇均发布，各有一个业务通知，未处理任务和失败任务均为零。

独立验收清单格式、目标严格 Clippy 和最终组合 8/8 退出 0。日志见 `target/tmp/admin-relations/cmsperf312final.log`。MySQL 列表在同一候选上复测为 8.006／8.275 毫秒（10／50 条），查询数、索引和字节数一致，见 `cmsperf312repeat-mysql.log`。冻结本表为首个通过基线 B，同环境同参数复跑超过 1.20B 时调查，查询及一致性约束单独检查。本次覆盖本机回环和同一台机器上的双副本，生产 Linux x64、跨主机时延、发布容量和实际多租户负载另验。

## 2026-12-20 前置调研与范围 {#research}

- 以 `95d452003` 为本地核对点。已通过 GitHub Releases、仓库元数据、固定 tag 的原始文件和官方文档核对版本及许可证。抓取 Laravel Rust 应用 `fbfe53349` 和框架 `e67594d1f` 的源码包，复核包注册、覆盖测试及欢迎页入口。仓库内比对 Provider、迁移前缀、宏、路由、管理表单和独立客户端。链接与采用依据见[计划](../plans/cms.md#research)。调研材料临时存于 `target/tmp/admin-relations/cms-research/`。
- 已验证提案完整性及链接的文档检查与功能验收分开。当时 CMS 尚未进行功能验收，不能由 Admin、博客、论坛既有结果推定通过。按编号补录源码版本、操作与断言、命令和退出码、实际行为、角色、数据库、界面或消费者、失败及未验项。每项未通过的子能力保留待办。

## 2026-12-22 CMS-00 组合装配与公开来源 {#public-sources}

基线 `5f1e56b22` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。沿用[模块装配和独立安装验收](#sections)。CMS 通过 Admin 宿主注册表消费 Blog 和 Forum 的公开投影。来源不会读取其他模块的表。Blog 沿用公开修订查询，Forum 沿用访客可见性查询并按回复数及编号排序。来源端返回同源规范路径，CMS 保留输出上限和访问开关。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test cms_portal -- portal_uses_only_active_public_sources --exact --nocapture`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 1/1。真实 Artisan 迁移、同库两个 HTTP 进程和 390、1440 宽 Chromium。聚合可进入原文章和主题，草稿及仅成员可见主题不进摘要。博客独立 API 保持关闭，CMS 单开网页时 API 返回 404。现有两进程在博客撤稿和版块改为仅成员可见后返回空列表，原链接也返回 404。诊断阶段调整了 Blade 写法，沿用模块已有数组访问和基址规则。
- 用同一隔离库重编 CMS 单开、CMS 加 Blog、CMS 加 Forum 和四模块组合。未加载来源的网页和 API 均返回 404。恢复原组合后重新访问已保存的内容，Blog 与 Forum 内容和数据均保留。已有 CLI 添加、停用与原位重装证据见[装配与栏目](#sections)。本次组合切换通过真实编译和 HTTP 核对。见 `cmsportal304c.log`、`cmsportal304-mysql.log`、`cmsportal304-postgres.log`，均退出 0。
- Forum 新增发布时刻迁移，发帖和批准通过原事务写入时间。CMS 直接发帖场景实测响应包含时间。论坛全量验收 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- <driver> --exact --nocapture` 三库通过。独立 Worker 中途退出和旧批次被拒时也不会留下发表时间。随后原批次重试并发布一条记录，新状态只包含一次发表时间。未能确认具体发表时刻的既存主题仍可聚合，时间为空。见 `forum304-{sqlite,mysql,postgres}.log`。
- 受影响验收目标严格 Clippy、全仓格式和严格 Clippy，以及三语站点与 390、1440 宽两基址浏览器验收退出 0。见 `cmsportal304checksb.log`、`strict304.log`、`docs304.log`。大数据集排序、完整备份恢复、主题回退及发布制品各按横向编号验收。
- 2026-12-23 在 Windows x64 以 Rust 1.99.0 复跑公开来源。三库的双进程 HTTP、真实 Chromium、组合停用和恢复均通过。[Windows 四模块验收](admin-r7-pages.md#r7-windows-module-consumers)

## 2026-12-22 CMS-EXT 外部字段、区块及语言版本联验 {#extension-consumers}

基线 `81b961b9c` 加本批，macOS ARM，构建守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host296`。验收用宿主 Provider 直接编译三语指南共有的自定义字段和区块代码，单独切换区块登记，复用原数据库、校验、审核和公开投影。模块对外契约见[专项计划](../plans/cms.md#quality)。

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test cms_fields -- --exact custom_fields --nocapture` 退出 0，SQLite、MySQL 8.4.13、PostgreSQL 18.7 各完成 1 项。真实 Artisan 迁移与授予权限，两个宿主进程同库运行，Chromium 390、1280 宽通过字段编辑。
- 作者创建含外部 badge 的简中、繁中和英文独立页面，审核员逐篇审核。作者尝试自审返回 404，无效语言与不合法区块返回 422。两个进程的 HTML 与公开 API 只返回审核后的 `Gold tier`，语言备选完整，未公开内部字段值。关闭登记后各语言页面仍可读，区块消失，现有草稿原值保留，新建及修改含未登记区块的草稿均拒绝。重新登记后不用重建内容，三语投影恢复。两次 `module:migrate Cms --force` 没有改写保留内容。
- 同一用例继续验证字段投影、禁用和重装。独立数据库 Worker 持久化回执后中途退出，两个 Worker 重领并完成保留任务，每个修订只产生一个业务回执。外部模块的跨边界消费者已在 [CMS-00 实际公开来源](#public-sources)联验，钩子、失败回滚与提交后副作用见[字段与事件](#field-types)。
- 受影响目标严格 Clippy 与全仓格式、严格 Clippy 退出 0，日志 `cmsext311a.log`、`final311.log`。当前为本机三库及 Chromium，跨异地主机、体量和正式发布另验。跨库提交与外部通知传输仍依各系统契约，现场无需为本次验收安装任何第三方付费服务。

## 2026-12-22 CMS-SAFE 站点备份、隔离恢复与双副本 {#site-recovery}

基线 `81b961b9c` 加本批，macOS ARM，守卫 `cms-recovery-final`，隔离源码 `target/tmp/admin-relations/cms310`。共享夹具复用 Forum 原来的数据库原生备份路径，保留卷与用户数据，测试只操作临时数据库和服务进程。SQLite 用 `VACUUM INTO`，MySQL 用事务一致的 `mysqldump`，PostgreSQL 用 `pg_dump -Fc` 与单事务恢复。只在暂停业务写入的窗口复制数据库和本地私有磁盘。开发者入口见[站点备份与恢复](../../../docs/zh-Hans/packages/cms.md#site-recovery)。[SQLite](https://sqlite.org/lang_vacuum.html#vacuuminto) · [MySQL 8.4](https://dev.mysql.com/doc/refman/8.4/en/mysqldump.html) · [PostgreSQL 18](https://www.postgresql.org/docs/18/app-pgrestore.html)

- `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test cms_restore -- --exact cms_restore_preserves_publications_and_private_data --nocapture` 退出 0，SQLite、MySQL 8.4.13、PostgreSQL 18.7 各 1 项。真实 Artisan 迁移与授权、真实 HTTP 登录和上传。两位用户创建并审核三种语言版本。用原生工具保存数据库及单独备份私有附件、站点环境和宿主主题。损坏副本在创建目标前拒绝，重用原备份恢复至两个独立空目标，迁移、内容、修订、媒体及引用的计数一致。SQLite 另通过原生完整性和外键检查。
- 恢复后读回公开 API、三语版本与作者私有字段。访客访问管理媒体返回 401，审核员跨作者访问各语言的草稿返回 404。缺文件返回 404，恢复原路径后下载完整字节并保留私有响应。错误应用密钥拒绝已有会话，匿名已发布内容仍可读。
- 改型、删除已有字段和主题缺视图均返回 422，过期编辑返回 409。恢复旧版本创建新草稿，原已审核内容持续公开，宿主模板仍保留。恢复站两个真实进程并发发布同一修订，一个成功、一个冲突，两处读到同一公开版本。第二次从原备份恢复时没有恢复站新增数据，原站也未被修改。恢复实例再次执行 `module:migrate Cms --force` 成功。日志 `cmsrestore310e.log`、`cmsrestore310final-db.log`。
- Forum 使用同一夹具重复原恢复流程。两套宿主的评论和媒体状态独立，丢文件后恢复原字节与权限，原站不会收到恢复站的新增回帖。受影响验收目标严格 Clippy 与原论坛验收通过，三语站点编译、恢复段落锚点和两基址 390、1440 宽 Chromium 通过。异地整站切换、生产对象存储、在线不停写备份和正式制品仍需在对应环境验收。

## 2026-12-20 横向任务 {#horizontal}

- 以 `9341da65b` 核对。CMS-00A 已定边界。当时 CMS-00B 的组合运行、跨模块聚合、停用重装未验，更新见[装配与栏目](#sections)。CMS-PERF 尚无可用延迟基线，CMS-SAFE 数据演练及 CMS-EXT 外部消费者待验。
- 案例及专项调研见[生产案例与专项调研](../plans/cms.md#research-more)。Google、Wagtail、WordPress 官方资料及对应源码已核对，许可核对回到 WordPress 7.0 的 `src/license.txt`。没有将访问量或演示站换算为本项目指标。
- 通过 Python 标准库对照原表拆出 4、4、5、3、3、3、4、4、3、4、4、2、2、5 项，检查三处编号和名称完全一致、前置存在、开发依赖无环、联验目标有效。仅验清单，不计入产品功能通过数。

## 子功能证据 {#items}

2026-12-20 按原表逐项拆分。下表中“待验”表示对应候选、命令、退出码、实际结果或失败路径尚未齐全。每项完成时增加以编号定位的记录，含角色、输入、操作、预期与实际结果、提交或候选、命令和退出码、拒绝路径、权限、跨进程持久化、界面/API/Worker 或外部调用方、未验范围及证据链接。功能要求见[计划](../plans/cms.md#items)。

| 编号 | 子功能 | 状态 | 证据与缺口 |
|---|---|---|---|
| CMS-01.01 | 自定义模型 | 功能通过 | [三库模型与角色](#models)验证并发同名、账号隔离、撤权、重启。 |
| CMS-01.02 | 字段 | 功能通过 | [三类字段](#models)验证换位、追加、重复键、误删、改型和整表回滚，已保存字段一律保护。 |
| CMS-01.03 | 关联 | 功能通过 | [关联实测](#links)覆盖栏目及内容单选、反查、越权、撤权、双副本反向成环及删除竞态。 |
| CMS-01.04 | 验证规则 | 功能通过 | [必填、联动和字符数](#rules)覆盖输入行定位、整行缺失、错误回滚及旧修订保护。 |
| CMS-02.01 | 无限级栏目 | 功能通过 | 根、子、孙移动和重启后回读，非法父级拒绝，10,000 节点与 128 层校验通过。[实测与范围](#sections) |
| CMS-02.02 | 排序 | 功能通过 | 浏览器拖动、键盘与刷新，三库双进程精确集合、跨父及版本冲突通过。[实测与范围](#sections) |
| CMS-02.03 | 权限 | 功能通过 | 独立编辑角色、归属、撤权后旧会话和直达拒绝，重授后可操作。[实测与范围](#sections) |
| CMS-02.04 | 独立模板 | 功能通过 | [前台实测](#site)两种栏目版式、路径拒绝、作者隔离与修订归属。 |
| CMS-03.01 | 新闻 | 功能通过 | [前台实测](#site)新闻列表与详情、21 条翻页及跨进程审核可见性。 |
| CMS-03.02 | 产品 | 功能通过 | [产品及案例](#catalog)核对规格顺序、图像权限、处理后字节、私有字段和版式切换。 |
| CMS-03.03 | 案例 | 功能通过 | [产品及案例](#catalog)核对创建、发布前复查、撤稿隐藏、恢复与目标类型变化。 |
| CMS-03.04 | 招聘 | 功能通过 | [招聘信息](#jobs)核对地区、起止时间、审核、公开时间、缓存与分页前过滤。 |
| CMS-03.05 | 下载等 | 功能通过 | [下载与撤回](#downloads)核验白名单、附件摘要、权限、修订切换、丢失文件回滚和恢复。 |
| CMS-04.01 | 关于我们 | 功能通过 | [前台实测](#site)独立单页、草稿隔离、重复路径及三库并发创建。 |
| CMS-04.02 | 联系方式 | 功能通过 | [联系方式](#contact)核对草稿与审核预览、公开页面、输入拒绝与隐私。 |
| CMS-04.03 | 服务协议 | 功能通过 | [前台实测](#site)服务协议三次发布，越权及过期写拒绝，历史内容与恢复结果回读。 |
| CMS-05.01 | 可复用区块 | 功能通过 | [同一图文来源复用与撤稿](#blocks)。 |
| CMS-05.02 | 拖拽排序 | 功能通过 | [编辑器拖拽、键盘、取消和冲突](#page-preview)。 |
| CMS-05.03 | 页面预览 | 功能通过 | [当前修订签名预览和授权边界](#page-preview)。 |
| CMS-06.01 | 多级导航 | 功能通过 | [导航实测](#navigation)核对三层移动、排序、旧版本冲突、越权、循环和地址白名单。 |
| CMS-06.02 | 页头 | 功能通过 | [导航实测](#navigation)核对移动与桌面键盘操作、单页和文章路由、撤回清空分组。 |
| CMS-06.03 | 页脚 | 功能通过 | [导航实测](#navigation)核对协议单页、独立授权、跨区拒绝和撤下隐藏。 |
| CMS-07.01 | Banner | 功能通过 | [横幅目标与授权媒体](#placements)。 |
| CMS-07.02 | 轮播图 | 功能通过 | [键盘轮播和无脚本阅读](#placements)。 |
| CMS-07.03 | 广告位 | 功能通过 | [独立位置与账号隔离](#placements)。 |
| CMS-07.04 | 定时投放 | 功能通过 | [投放时段和双实例](#placements)。 |
| CMS-08.01 | 在线留言 | 功能通过 | [留言回执、限流和收件授权](#forms)。 |
| CMS-08.02 | 咨询 | 功能通过 | [咨询来源、分派、通知失败恢复](#forms)。 |
| CMS-08.03 | 报名 | 功能通过 | [截止和双实例名额竞争](#forms)。 |
| CMS-08.04 | 自定义表单 | 功能通过 | [定义快照和联动验证](#forms)。 |
| CMS-09.01 | Blade 模板 | 功能通过 | [前台实测](#site)通过开发者模板渲染已审核内容，脚本和 Blade 表达式均作文本。 |
| CMS-09.02 | 主题切换 | 功能通过 | [两套主题双向选择、版本、权限、视图失败和浏览器](#themes)。 |
| CMS-09.03 | 模板覆盖 | 功能通过 | [前台实测](#site)覆盖单页、保留其余视图、停用重装及移除覆盖后回落。 |
| CMS-10.01 | 自定义 URL | 功能通过 | [短名校验、归属与发布隔离](#seo)。 |
| CMS-10.02 | 元信息 | 功能通过 | [转义、回落及修订恢复](#seo)。 |
| CMS-10.03 | Sitemap | 功能通过 | [XML 解析、分片、域名与撤稿](#seo)。 |
| CMS-10.04 | 301 跳转 | 功能通过 | [改址、清空短名和单跳恢复](#seo)。 |
| CMS-11.01 | 草稿 | 功能通过 | [草稿实测](#drafts)覆盖模型版本、子项回滚、越权、并发、撤权及重启。 |
| CMS-11.02 | 审核 | 功能通过 | [审核实测](#review)覆盖送审、拒绝、重提、防自审、发布、换版、撤稿及角色记录。 |
| CMS-11.03 | 定时发布 | 功能通过 | [定时发布实测](#schedule)覆盖改期、撤销、撤权、重试、强杀、重领和事务通知。 |
| CMS-11.04 | 版本恢复 | 功能通过 | [恢复实测](#restore)覆盖跨账号、撤权、关联、附件和修订一致性。 |
| CMS-12.01 | 多语言内容 | 功能通过 | [译组唯一、语言选择、缺译与页面链接](#languages)。 |
| CMS-12.02 | 独立语言版本 | 功能通过 | [独立审核、调度、恢复、撤稿与跨账号拒绝](#languages)。 |
| CMS-13.01 | API 内容输出 | 功能通过 | [筛选、分页、公开字段与关闭行为](#languages)。 |
| CMS-13.02 | 前后端分离 | 功能通过 | [跨站只读消费者和撤稿后恢复](#languages)。 |
| CMS-14.01 | 自定义字段 | 功能通过 | [宿主字段、投影和原值保护](#field-types)。 |
| CMS-14.02 | 区块 | 功能通过 | [外部区块的注册、审核、渲染和停用](#blocks)。 |
| CMS-14.03 | 事件 | 功能通过 | [修订事件及双 Worker 幂等恢复](#field-types)。 |
| CMS-14.04 | 钩子 | 功能通过 | [有序规范化、复验和事务回滚](#field-types)。 |
| CMS-14.05 | 扩展接口 | 功能通过 | [应用级登记、替换、移除及恢复](#field-types)。 |

## 2026-12-20 模块装配与网站栏目 {#sections}

以 `9341da65b` 的隔离宿主加本次 CMS 变更实测，严格检查快照基线 `55ad58d9a`。macOS arm64。通过 `python3 -B scripts/build_guard.py --workflow <独占名> --source <隔离宿主>`，常规命令接 `--`，全仓检查用 `--final-checks`。测试只用临时站点、SQLite 文件、仓库 MySQL 8.4.13 和 PostgreSQL 18.7 容器。

- **CMS-00B**。根包普通依赖树 `cargo tree --offline --locked -p openrust -e normal --features <组合>` 核对三模块八组合各带或不带 `admin`。空配置不带后台和业务包。单开只带相应业务模块和 `admin-api` 预设。业务包仍随该预设编译其驱动，不能理解为最小驱动构建。`cargo test --locked -p openrust --test optional_features` 两项通过。`cargo test --locked -p module-cms` 一项通过，覆盖两次迁移、OpenAPI 权限、其他模块未装配和访客 401。
- `python3 -B tests/admin/modes.py` 首轮触及 32 GB 停线，守卫退出 75，持锁清理后从头运行，退出 0。默认、纯后台 API、七种非空模块组合和含界面的八种组合共 17 种；同库再切到仅 Admin 及恢复全部模块，共 19 轮。逐轮核对构建、`module:list`、`route:list`、重复迁移、会话、菜单、资源写入回读、关闭 404 和前端资源。保留表和原编号、正文、版本。三模块同时启用时，`python3 -B tests/admin/modules.py <应用>` 验证生成位置、冲突保护、迁移隔离和重跑，退出 0。
- `python3 -B tests/extensions/extension_management_acceptance.py --feature cms` 经真实 Artisan 预览、追加、重复启用、拒绝停用其依赖、重编、迁移、授权、HTTP、停用和原位重装，退出 0。保留宿主配置、定制和 `retained-section`。不包含 CMS 聚合 Blog、Forum 公开投影，后续的[公开来源聚合](#public-sources)覆盖此项。
- **CMS-02.01**。用 `cargo build --locked -p openrust --features admin,blog,cms,forum` 的应用及 `tests/admin/modes.py`、`tests/admin/databases.py` 的 `install/check/replica`，两进程连接同一隔离库。以编辑账号通过 `POST /api/admin/v1/cms-sections` 建立 News → Local → Sports / Weather，使用 `PATCH` 携版本移动 Local 到 Guide，重新启动后父链仍在。自指、挂到子孙、跨账号父项、伪造归属、空标题、101 字标题及 501 字描述返回 422，旧版本和删除非空父项返回 409。三库各追加 10,000 个节点，其中 128 层单链，读取树并检查父链，根挂末端失败，合法移动成功。
- **CMS-02.02**。复用 `check_tree_order` 验 Blog 及 CMS。三库双进程版本竞争一次成功、一次 409。重复 ID、空版本和额外列 422，缺项、跨父、隐藏节点和旧集合 409，隐含节点版本不变。Chromium 在 SQLite 站点实测鼠标拖动后保存、刷新、键盘 Enter 上移再保存；另一进程检查版本 2 和 3、顺序分别为 Weather 在前和 Sports 在前。390、768、1280、1920 宽度无页面横向溢出。
- **CMS-02.03**。创建独立 `cms_editor` 角色及第二账号，以管理员经角色 API 分授 `cms.section.*` 对应五个操作。其他账号详情 404，树中无该记录。保留只读后，两进程既有会话可读，创建、修改、删除均 403。仅保留后台访问后，树候选、列表、直达、写入均 403，菜单移除；已开浏览器标签读取树 403，刷新不再显示 World。恢复授权删除成功，另一进程回读 404。测试最初等待仅管理员可见的登录审计链接，改为等待编辑角色实际可见的栏目入口后复验通过。
- **横向范围**。隔离容器内用 MySQL general log 的执行记录和 PostgreSQL 语句日志核对同一节点在 8 和 128 层之间移动，两库两次各 5 条涉及 `cms_sections` 的语句，包含锁定目录。保留通用树锁顺序，尚未量化不同账号并发的等待。以上是功能和 SQL 次数检查，未采集 release 延迟基线。栏目不启动 Worker。未验模板、门户投影、多语言内容版本或跨功能联验，不据此勾选 CMS-02 父项。
- 上述测试最终退出 0。全仓格式及严格 Clippy 退出 0。构建守卫日志在本机 `target/tmp/admin-relations/` 的 `deps136.log`、`matrix136-b.log`、`modules139.log`、`sections139.log`、`optional139.log`、`extra139-*`、`role139b-*`、`sql140-*`、`ext136.log` 和 `strict139.log`。

## 2026-12-20 自定义模型和有序字段 {#models}

隔离源码以 `6b79c093c` 加本批改动为准。macOS arm64，命令均经 `scripts/build_guard.py`。通过 `cargo build --locked -p openrust --features admin,blog,cms,forum` 构建组合应用。使用 `tests/admin/modes.py` 的 install、check、replica 和 `tests/admin/articles.py` 的独立客户端连接两个实际进程。每次使用空站、临时 SQLite 或 `scripts/fixtures/{mysql,postgres}_acceptance.py` 受标记容器，先做包发现、两次迁移、路由及菜单检查，再执行 `admin:user` 和 `admin:openapi`。

- **CMS-01.01**。管理员分配建模角色 `admin.access` 及 `cms.model.{view_any,view,create,update}`。以该账号通过会话 API 新建 news 和 case，另一账号无法读取，允许各自使用同名模型。重复标识 422。三库各 3 次双进程同名争抢，均只有 1 个 201 和一行记录。另一请求被预检拒绝 422 或由唯一索引拒绝 409。权限改为只读后两边旧会话仍能读取，创建和修改均 403。重启后复读两模型、字段和版本。
- **CMS-01.02**。提交 title 文本、weight 整数、starts 日期时间。第二客户端读回顺序与类型。更新标签、换位、追加后编号稳定。保留名、路径、重复、非法类型、超 100 个、移除、改型、伪造与跨模型字段均拒绝，主表标题和修订未变。两个进程从修订 2 并发追加不同字段，一次 200、一次 409，修订为 3，恰有 5 个字段，无孤儿。这里只验模型定义，不计入内容录入、发布或历史恢复。CMS-01.03、01.04 及父项联验保留。
- `cargo test --locked -p module-cms` 通过两个集成测试，包含匿名 401、无删除入口和实际登录后的编辑事务。首轮测试用错 OpenAPI 占位符，按导出器的 `{record}` 纠正并复跑。Chromium 在 SQLite 站点用中文浏览器逐项实测简中、繁中和英文标识报错，390、768、1024、1440 宽检查表单，无横向溢出，保存按钮可见。新增和重排后刷新，再由另一进程确认顺序。首轮探针因跳转读不到响应正文，改为核对 201 并由独立客户端按标识取回编号。
- 三语站点内容检查、构建、浏览器、全站路径及五章导航检查通过，根路径和 /docs/ 各核对 7059 个锚点链接。仅做本地功能检查，未验真机、生产容量或跨平台发布。日志见 `target/tmp/admin-relations/` 中的 `app147.log`、`package147.log`、`models147-{sqlite,mysql,pgsql}.log`、`ui147-sqlite.log`、`docs147.log`，最终退出码均为 0。
- 预检阶段 `cargo build --locked -p openrust --features cms` 单开纯 API，在隔离 SQLite 上复跑相同模型、角色和双进程请求，未加载 Blog、Forum、管理界面及其静态资源。组合应用另在三库独立空站依次执行 `module:migrate Cms --force`、写入模型与字段、重复迁移、`migrate:rollback --force`、再迁移，账本精确 3 项，重跑保留字段，回滚按字段、模型、栏目顺序移除且未创建其他模块或管理表。单开日志 `api145.log`、`apiModels145-sqlite.log`，最终回滚检查 `migrate147-{sqlite,mysql,pgsql}.log`，全部退出 0。另以 `cargo tree --locked --offline -p openrust -e normal` 核对默认、cms、admin、admin+cms、admin+blog+forum 和四者组合，日志 `trees145.log` 退出 0。单开 cms 不引入 ui 和其他业务包，但仍有 admin-api 预设依赖。装卸全组合沿用上批基线，本批未重跑全部组合。
- **生成客户端**。收窄唯一键冲突映射后，最终组合应用配对 `--features blog,cms,forum` 纯 API 应用。三库分别使用 `tests/admin/relations.py` 的 `model_editor` 和 `model_client`，以浏览器创建 news，在另一进程导出 `admin:openapi`，由 `openapi-typescript` 7.13.0、`tsc --strict --noEmit` 和 Node 运行 [独立消费者](../../../tests/admin/cms_client.mts)。只使用导出的契约访问，不读取后台界面 Schema。拒整组删除、类型变更及旧版本，定位 `attributes.0.kind`。调整顺序、更名并追加后，界面重开显示新值，三个原 ID 不变。无外部客户端的网页路径另在 SQLite 通过。日志 `api147.log`、`quick147-{sqlite,mysql,pgsql}.log`、`noTs147-sqlite.log` 均退出 0。
- 全仓格式和严格 Clippy 通过。验收期间主分支前进至 `619e1070d`，Horizon、Pulse 与 Telescope 的独立测试及示例目标等 28 个文件与本批无重叠。同步到隔离快照重跑 `--final-checks` 通过。日志 `strict147.log`、`strict148.log` 均退出 0，未替代上述业务实测。

## 2026-12-20 内容草稿与修订 {#drafts}

以 `705467481` 加本批模块改动为候选，macOS ARM64。隔离源码 `target/tmp/admin-relations/host143`，守卫 `scripts/build_guard.py`，工作流 `admin-forum-final` 和各自独立的数据库、界面及文档工作流。以下最终命令均退出 0，日志相对 `target/tmp/admin-relations/`。

- `cargo test --locked -p module-cms` 三项通过，新增 `draft_revisions_are_atomic_and_preserve_the_original_field_definition`。匿名请求 401，OpenAPI 无删除入口。错误行返回 422 和字段路径，主表、子项、修订均回滚。修改模型后原修订保留原标签。见 `package149.log`。`--final-checks` 全工作区格式与严格 Clippy 通过，见 `strict149.log`。
- `cargo build --locked -p openrust --features blog,cms,forum` 与 `--features admin,blog,cms,forum` 分别构建纯 API 和带界面组合，见 `api149.log`、`app149.log`。临时 SQLite、MySQL 8.4.13、PostgreSQL 18.7 中 `artisan module:migrate Cms --force` 只安装六张业务表，写数据后重跑保留字段，`migrate:rollback --force` 和再迁移通过，见 `migrate149-*.log`。
- 三库实际进程执行 `package:discover`、`migrate --force` 两轮、`admin:openapi`。用角色授予第二账号模型与草稿读取、新增、更新权限。在两个 HTTP 进程向 `/api/admin/v1/cms-entries` 提交文本、整数、UTC 时间，拒绝空模型、跨账号模型、未知键、重复键、无效日期和小数整数。其他账号列表空且记录 404。改模型标签、排序和新增字段后仅更新正文，两次快照分别指向模型 1、2 版。并发同版本 PATCH 一次 200、一次 409，只有三份修订。撤权后两旧会话写入 403，重启后读取一致，见 `drafts149-{sqlite,mysql,pgsql}.log`。纯 API SQLite 另验重启后恢复权限连续保存至第 23 版，返回最近 20 条，库内仍保留 23 条，见 `draftapi149-sqlite.log`。
- SQLite 实际 Chromium 在 390 和 1280 宽度分别使用三语模型选择、填写字段、保存、重新编辑及另一进程读回。首次脚本跳转后读取已释放的响应体失败，改从另一进程检索新 ID 后六组通过，错误 `attributes.0.field_value` 正确定位并按语言展示，见 `ui149-sqlite.log`。
- 三语内容、VitePress 构建、根与子路径浏览器和模块导航见 `docs149.log`。保留现有大分块告警。未重复全部安装组合，未验 Windows、Linux 发布、真实移动设备。当前逐行填写字段标识与字符串值，尚未验自定义规则、跨内容关联、审核发布、历史恢复及跨功能联验，CMS-11 父项继续开放。

## 2026-12-20 模型规则与主子表 {#rules}

在 `6c6634ac0` 的隔离源码加入本批，复核 `b54866353` 只改其他测试和记录，合入这十个文件后重跑包测试、工作区检查和带界面组合。macOS ARM64，守卫和日志目录同[草稿](#drafts)。最后一轮均退出 0。

- 首轮修正验证器可变绑定，rustc 同次报告增量指纹异常。仅在独占目标目录 `cargo clean -p module-cms` 后重编。最终 `cargo test --locked -p module-cms` 4 项通过，`--final-checks` 格式和严格 Clippy 通过，日志 `package152.log`、`strict152.log`。新增 `draft_rules_use_the_current_model_without_rewriting_old_snapshots` 验证无效联动、互斥选项、上限、Unicode、保存后收紧规则与历史不变。
- `cargo build --locked -p openrust` 分别带 `--features blog,cms,forum` 和 `--features admin,blog,cms,forum`。使用隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7。七个迁移、六张表，`artisan module:migrate Cms --force` 重跑、`migrate:rollback --force`、再迁移通过。另从上一批程序六个迁移写入模型和字段，升级、回退最后一批、重升并核对原字段保留。见 `migrate150-*.log`、`upgrade152-*.log`。
- 三库双副本 HTTP 以授权账号创建带规则模型，拒缺必填行、缺联动来源所要求的值和超长文本。失败零主表残留，成功后改名换位和两进程抢写、撤权、重启读回通过。`drafts152-*.log`。SQLite 浏览器在 390 宽度创建模型，先拒绝未知标识再修正。简中 390、繁中 768、英文 1280 逐项验证 `rank="0"` 时 `errors.attributes` 同时指出两行缺失，第二行四字符超过三字符上限时网页显示 API 返回的 `attributes.1.field_value`，另一进程查无半条记录。修成三个字符后保存并回读。见 `ui152-sqlite.log`、[子表聚焦与关系编辑](admin.md#child-focus)。
- 三语内容、构建、根与子路径链接、桌面和移动浏览器以及五篇模块导航见 `docs150.log`，保留大分块告警。未验真实触屏设备、跨平台发布和后续动态表单消费。当前仅支持指定的三种模型规则。父项和其他 43 个子项未据此销项。

## 2026-12-20 栏目与内容关联 {#links}

在 `cf446b0ad` 加本批实现的隔离源码上复核。同步协作者队列验收提交 `1687369d1` 后再跑 `--final-checks` 通过，见 `strict154.log`。macOS ARM64，守卫及日志目录同[草稿](#drafts)。以下最终命令退出 0。

- `cargo test --locked -p module-cms` 5 项通过，新增 `entry_associations_are_queryable_and_cannot_form_cycles_or_dangling_references`，`cargo test --locked -p openrust-admin --tests` 62 项通过，手动预览 3 项按原设置忽略。全仓 `--final-checks` 通过，另对模块迁移运行 `rustfmt --edition 2024`，030003～030006 仅补格式。见 `package153.log`、`admin153.log`、`strict153.log`。
- `cargo build --locked -p openrust` 带 `--features blog,cms,forum` 和 `--features admin,blog,cms,forum`。临时 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的 `artisan module:migrate Cms --force` 八个迁移、六张表，重跑、`migrate:rollback --force` 与再迁移通过。见 `migrate153-*.log`。
- 三库实际 HTTP、两进程。授权账号创建产品、案例、栏目，通过 `GET /api/admin/v1/cms-entries/{id}` 对照两个编号和标签，按 `related[related_id]` 和 `related[section_id]` 反查。修订同步保存编号。拒陌生账号编号、悬空引用、自指与三节点成环。已关联栏目删除 409，解除后可删。每库四轮互指并发均为 200 和 422，无双向环。撤销栏目授权后两旧会话无栏目字段，筛选 422，越权写入 403。首次探针将该写入误期望为 422，按字段授权契约更正探针后复测。重启后反查一致。纯 API 另验 SQLite。见 `links153-*.log`、`linksapi153-sqlite.log`。
- 三库各八轮并发删除栏目和新建引用。SQLite 出现删除 200 与新增 422、删除 409 与新增 201 两种顺序，网络两库本轮均为删除先成功。逐库左连接查无悬空记录。见 `races153-*.log`。SQLite 另建 10,000 节点单链，5 次真实 HTTP 闭环写入均 422，耗时 49.6、44.9、45.3、44.3、46.6 毫秒，版本不变，未生成修订。见 `deep153-sqlite.log`。测试为本机开发构建，不能推算生产性能。当前校验一次读取该账号的非空关联，内存随其数量增长。
- Chromium 390、1440 宽度选择栏目、关联内容并提交，另一进程读回，重新打开确认标签，反向成环错误定位到选择器。见 `ui153-sqlite.log`。三语内容、站点、根及子路径桌面和移动浏览器、五篇模块导航见 `docs153.log`，仍有大分块告警。
- 限单栏目、单内容引用。未验多值模型关联、跨模块公开投影、真实触屏或最终发布组合。CMS-01 四个子项通过，父项与后续场景联验保持开放。

## 2026-12-20 历史修订恢复 {#restore}

macOS ARM64，在 `7dd97dd1e` 加本批源码的隔离目录执行，日志在 `target/tmp/admin-relations/`。随后同步 `40fc71a35` 的验收套件及文档，重跑全仓检查。以下最终命令均退出 0。

- 构建守卫下 `cargo test --locked -p module-cms` 6 项通过，含 `restore_revalidates_references_and_appends_a_new_revision_atomically` 验证已删除栏目、旧版本、当前版本误作来源、值及快照。初次测试错误调用双参 order_by，改为框架单参后通过。`cargo test --locked -p openrust-admin --tests` 62 项通过，3 项原有人工预览忽略。全仓 `--final-checks` 及模块迁移格式通过。见 `package155.log`、`admin155.log`、`strict155.log`、`strict156.log`。
- `cargo build --locked -p openrust` 分别指定 `--features blog,cms,forum` 和 `--features admin,blog,cms,forum`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 隔离库中执行 `artisan module:migrate Cms --force`，9 条迁移、6 张业务表，重跑保留字段，`artisan migrate:rollback --force` 后重新迁入。见 `api155.log`、`app155.log`、`migrate155-*.log`。
- 三库分别启动两个 HTTP 实例。编辑上传私有 PNG，草稿第 1 版有栏目、引用、附件和字段，第 2 版全部移除。向 `POST /api/admin/v1/cms-entries/{id}/actions/restore` 发送 source_revision=1 及 versions[id]=2。其他账号或选择当前版返回 404，旧版本 409，来源为零或恢复导致循环 422。逐一撤销恢复、修改、查看媒体和栏目列表能力，两端均 403。恢复角色后两进程并发各一次，200 和 409。第 3 版与第 1 版快照完全一致，restored_from=1，仍在引用的文件删除返回 409。
- 第 4 版解绑，当前字段长度限制收紧后恢复 422，值和附件引用及修订一起回滚。放宽规则后成功。再次解绑并删除文件，旧版恢复 422，重启后仍是第 6 版，恢复第 2 版得到第 7 版。纯 API 二进制在 SQLite 复跑相同场景。见 `restore155-*.log`、`restoreapi155-sqlite.log`。
- Chromium 在 390、768、1280、1920 宽度编辑、放弃未保存改动、恢复版本、重开核对标题与文件，另一进程核对字段和修订。首次脚本将标题改回原值仍属脏表单，改成明确放弃后通过。`tests/admin/relations.py <combined> --cms --api-binary <api>` 复验博客、论坛、模型和独立客户端。三语内容、VitePress 构建、根与子路径桌面和移动浏览器、五篇模块导航通过。见 `ui155-sqlite.log`、`forms155.log`、`docs155.log`，保留已有大分块提示。
- 范围限当前草稿。快照包含媒体引用，不复制文件字节。未核验绕过应用删除物理文件、站点备份恢复、发布联验、旧开发版快照迁入或真实移动设备。CMS-11 父项开放。

## 2026-12-20 审核和公开修订 {#review}

在 `9623178e3` 加本批业务实现的隔离应用上执行。复核并行提交 `0c1e6d594`、`b1471bb9c` 对验收套件的变动，更新快照后再执行全仓检查。macOS ARM64，构建守卫及日志路径同[草稿](#drafts)。最终命令退出 0。

- `cargo test --locked -p module-cms` 7 项，含 `review_is_bound_to_the_submitted_snapshot_and_cannot_be_self_approved`，同一作者即使是管理员也不能审批自己，匿名访问审核接口返回 401。格式、严格 Clippy 和迁移格式通过。见 `package157.log`、`strict157.log`、`strict158.log`、`strict159.log`。
- `cargo build --locked -p openrust --features` 分别使用 `cms`、`blog,cms,forum`、`admin,blog,cms,forum`。临时 SQLite、MySQL 8.4.13、PostgreSQL 18.7 运行 `artisan module:migrate Cms --force`，10 个标识、6 张表，重跑保留字段、`migrate:rollback --force` 后重装。见 `single157.log`、`api157.log`、`app157.log`、`migrate157-*.log`。
- 组合模式三库两进程，单开 CMS 无内置界面 SQLite 同流程。角色作者在 `cms-entries` 送审，重复提交 409 且修订不变。无审核权发布 403。审核人在 `cms-reviews` 退回空理由 422，填写理由后作者详情可见。第 4 版重新提交，作者另存第 5 版。两个进程审核第 4 版仅 200 和 409 各一次。核对持久化的退回意见、审核人、状态、版本及公开内容。再次提交和发布后第 4 版归档。首次脚本将状态不符误判为版本过期，复核 Admin 的版本检查后分别断言过期版本 409 和最新版本但不可撤稿 404，公开内容始终为第 6 版。
- `artisan route:list` 核对默认关闭和 `CMS_PUBLIC_API=true`。访客 `GET /api/v1/cms/entries/{entry}` 只见 id、revision、title、content、published_at，no-store。待审、已关闭、已撤回 404。重启、`artisan config:cache`、撤回记录与撤回后再次访问通过。见 `publish157-*.log`、`single157-sqlite.log`。
- Chromium 390、1280 两种宽度打开审核详情，核对送审正文，退回附理由，作者重提后通过界面发布。复验 `tests/admin/relations.py <combined> --cms --api-binary <api>`、三语内容、站点构建、根和子路径、导航与模块页。见 `ui157-sqlite.log`、`forms157.log`、`docs157.log`。保留分块体积提示。
- 当前是单级审核，审核人能看到其他作者的全部送审记录。审计范围为修订上的操作者、时间、状态和原因。未验外部审计系统、真实设备、定时队列、站点前台及多语言联验。此处的公开详情不抵扣 CMS-13 的完整验收。

## 2026-12-20 定时发布和双副本争用 {#schedule}

基于 `01d947789` 加本批，并同步 `77cbb0e07` 的 TLS 验收变化后复验全仓检查（`strict161.log`），macOS ARM64，独立源码及日志在 `target/tmp/admin-relations/`。最终命令退出 0，数据库、私有文件和缓存均为隔离夹具。

- `cargo test --locked -p module-cms` 8 项通过，包括 `schedule_rejects_early_publication_and_clears_authorization_on_cancel`。首次严格检查发现两个多余 trait 导入，删除后 `--final-checks` 通过。分别以 `cargo build --locked -p openrust` 启用 `blog,cms,forum` 和 `admin,blog,cms,forum`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 执行 `artisan module:migrate Cms --force`，11 条迁移、6 张业务表，重跑保留数据、全批回滚重装通过。见 `imports160.log`、`strict160.log`、`package160.log`、`api160.log`、`app160.log`、`migrate160-*.log`。
- 三库两 HTTP 进程，审核员通过 `cms-reviews/{id}/actions/schedule` 预约，过去时间 422、提前发布或重复送审 409。两个 `artisan schedule:run` 对未来预约不派发。仅对过期任务测试在隔离库把预约时间调回过去，任务入库后改期或取消，独立 `artisan queue:work database --stop-when-empty --timeout=3 --sleep=0 --memory=256` 不发布旧版。再次预约使用真实未来 3 秒时间，作者另存草稿。到期两个调度器、两个 Worker 仅发布送审版本。重放已完成的原始队列载荷，再次调度后仍只有一条作者站内信、一个公开版本、零残留或失败任务。见 `due160-*.log`。同步队列单独执行两轮调度也只发一条，见 `sync160-sqlite.log`。
- 仅 API 组合 SQLite。撤销发布权无法预约，入队后撤权导致 Worker 重试，无公开记录。恢复权限后用临时数据库触发器拒绝通知写入，发布和通知均回滚，审核版本仍为 2。移除触发器后第 3 次成功，作者只收到一条。见 `rollback160-sqlite.log`。
- PostgreSQL 数据库队列、文件缓存，两个 HTTP 实例。通过接口创建 100 篇、逐条送审与预约，初次脚本只取审核列表第一页，随后按 entry_id 筛选。夹具将时间调至已到期，两个调度器合计留下 100 条任务。持有审核行锁，观察到任务已预留且 attempts=1 后对该独立 Worker 发 SIGKILL，释放行锁后无部分发布。测试专用 DB_QUEUE_RETRY_AFTER=5 到期后两个 Worker 重领。逐条 GET 确认 100 篇均为送审第 2 版，数据库 100 个不同内容、审核版本均为 3、100 条不同的通知、失败及剩余任务均为零。见 `kill160-pgsql.log`。
- 争用专项首次并发登录触发 429，保留安全限制，用同一作者已登录的两个会话各建立 16 个独立 HTTP 客户端，每组用屏障同时 PATCH 同一草稿同一版本。100 组得到 100 次 200、3100 次 409、无 5xx，每组回读胜者标题，101 个不同修订含初始版。记录首轮 46.62 秒、客户端请求 p95 426.42 ms（含冲突）。此为本地开发构建的正确性测试，不能外推生产吞吐。见 `race160-pgsql.log`。
- Chromium 390、1280 预约、改期、取消并通过另一进程回读。首次输入控件脚本使用浏览器不接受的零秒尾缀，改用标准化分钟值并断言 API 返回 UTC 整秒。复验 `tests/admin/relations.py <combined> --cms --api-binary <api>`、三语内容、站点构建、根与子路径桌面和移动浏览器及导航。见 `ui160-sqlite.log`、`forms160.log`、`docs160.log`。保留已有大分块提示。
- 未验异地主机、Redis 队列、外部通知、真实移动设备或发布构建。CMS-11 子项通过，模板、区块、国际化及完整公开端联验仍开放，CMS-PERF 未全部完成。

## 2026-12-20 栏目版式、新闻、单页与视图覆盖 {#site}

基于 `57fc6893c` 与本批 CMS 候选，macOS ARM64，源码和日志在 `target/tmp/admin-relations/`，由 `scripts/build_guard.py` 运行。数据库均隔离。下列最终命令退出 0，明确测试的拒绝分支单列。

- `cargo test --locked -p module-cms` 9 项，含 `web_pages_and_news_use_approved_plain_text_and_registered_layouts_only`。以 `cargo build --locked -p openrust` 分别启用 `blog,cms,forum` 与 `admin,blog,cms,forum`。全仓格式与严格 Clippy 通过。见 `package163.log`、`api163.log`、`app163.log`、`strict163.log`。同步至 `609535e21` 后重新检查，首次遇 32 GB 停线，守卫退出 75 并持锁回收构建产物，保留源码和日志。复跑 `--final-checks` 退出 0（`strict164.log`、`strict165.log`）。
- SQLite、MySQL 8.4.13、PostgreSQL 18.7 由 `artisan module:migrate Cms --force` 与回滚命令核对 14 个标识、6 张业务表，重跑、回滚、重装。新增栏目版式、唯一单页键和修订栏目索引。旧开发快照的栏目键为空，重新保存修订并发布后进入栏目。见 `migrate162-*.log`，本轮冲突处理修复未改迁移。
- 三库双进程。通过真实 Admin 会话创建栏目、模型、新闻、单页，另一账号审核，核对 `artisan route:list`、`/cms`、`/cms/sections/{id}`、`/cms/entries/{id}` 和 `/cms/pages/about-us`。未发布、撤回及空栏目不可见，21 条新闻跨页，单页不进入列表，改稿不改线上正文与栏目。首次检查误将 no-store 当成唯一响应指令，现核实存在该指令。配置缓存保存了测试端口，切换进程前执行配置清理。见 `front163-*.log`。
- 同一单页键两进程并发，每库五轮，首次 MySQL 后到请求返回 500。复用 Admin 的 `insert_error`，只将唯一冲突映射 409。最终 MySQL 每轮 201/409，SQLite 和 PostgreSQL 每轮 201/422（预检），每轮只新增一条。见 `slug163-*.log`。
- 三库以法务账号创建 `terms`。通过 `cms-entries/{id}/actions/submit` 和另一账号的 `cms-reviews/{id}/actions/publish` 发布第 2、4 版。越权编辑 404、旧版本更新及恢复 409。恢复第 2 版生成第 5 版草稿，此时公开页仍为第二份协议。重审发布第 6 版，确认访客读取原文。数据库仍保留 1～6 版及第 4 版正文，只有第 6 版公开。见 `legal163-*.log`。
- Chromium 390、768、1280、1920 宽验证模板转义、页间导航与滚动宽度。独立建立列表及卡片栏目，在 390 和 1440 宽从两个页面分别点击进入对应新闻。另一账号改版式 404，路径输入 422。见 `web163-sqlite.log`、`sectionsWeb163-sqlite.log`。
- `tests/admin/relations.py <combined> --cms --api-binary <api>` 回归博客、论坛、模型主子表、排序和并发写保护，独立 TypeScript 客户端通过。三语内容检查和 `npm --prefix docs run build` 通过，保留构建大分块提示。根和 `/docs/` 分别检查每种语言 122 章、共 7086 个锚点链接，五篇模块页在两种宽度共 60 次检查。见 `forms163.log`、`docs163.log`。
- 模板覆盖通过 `resources/views/vendor/cms/page.blade.html`，配置缓存后重启命中宿主视图，其余视图仍用模块，移除覆盖回落。另用无环境文件的隔离源码，加入宿主单页模板后执行 `python3 -B tests/extensions/extension_management_acceptance.py --feature cms`。追加安装、重编、依赖冲突拒绝、停用、重装、迁移和 HTTP 通过，保留配置、授权和 retained-section。重装后 `shasum -a 256 -c` 核对宿主模板一致。见 `reinstall163.log`、`extension-management-cms.log` 和 `protected163.sha`。
- 未覆盖主题切换、内容模型的全部前台投影、栏目面包屑、屏幕阅读器、实体移动设备和生产数据。单页沿用审核和定时发布入口，本次未重跑上批队列强杀。父项联验保留。

## 2026-12-20 单页联系方式 {#contact}

`0b2aa0a83` 加本批，复核并行提交至 `c741f0e69` 的独立测试变动。macOS ARM64，守卫隔离源码与日志在 `target/tmp/admin-relations/`。下列最终命令均退出 0。

- `cargo test --locked -p module-cms` 10 项通过。真实 SQLite 服务首次仅填电话时 GET 返回 500。先扩充 `contact_pages_only_publish_reviewed_safe_links_and_keep_other_fields_private`，复现 Blade 缺键（退出 101）。修正为对三项都传入明确值或 null，重跑全部通过。用 `cargo build --locked -p openrust` 分别开启 `admin,blog,cms,forum` 与 `blog,cms,forum`，全仓 `--final-checks` 通过。见 `conlive166-sqlite.log`、`red167.log`、`compile167.log`、`strict167.log`。
- SQLite 3.54.0、MySQL 8.4.13、PostgreSQL 18.7 隔离站点。执行 `artisan package:discover`、`artisan module:migrate Cms --force`，15 个标识，六张业务表。写入栏目后重跑原值不变。仅回滚独占夹具，执行 `artisan migrate:rollback --force` 后无 CMS 表和迁移记录，再装和重跑一致。见 `migration167-*.log`。
- 三库双实例。两账号分别编辑和审核，`CMS_WEB=true`、`CMS_PUBLIC_API=true`。在联系方式版式下提交带 email、phone、address 和私有 note 的单页。无单页键、越界版式、邮件参数、编码控制字符、伪电话协议、多行地址、无联系方式均为 422，跨账号改址 404。未发布单页 404，送审后改电话不影响审核快照，非法编辑回滚。发布后 `/cms/pages/contact` 仅显示已审核的三项，私有备注未输出，公开 API 同样未输出备注与联系方式。只保留电话发布、恢复旧修订再发布、改常规版式重新审核均符合预期。见 `conlive167-*.log`。
- Chromium 390、1280 宽度核对 `cms-entries` 和 `cms-reviews` 的详情预览、公开链接、转义及无整页横向溢出。使用 `tests/admin/relations.py <combined> --cms --api-binary <api>` 复验后台、两模块与独立客户端。三语内容、`npm --prefix docs run build` 和根与子路径浏览器检查通过，每路径 7089 个锚点，保留既有分块提示。见 `preview167-sqlite.log`、`forms167.log`、`docs166.log`。
- 预览范围为已保存修订的公开联系方式。未点击拨号和邮件客户端，未连接外部服务，未验实体手机和 CMS-05.03 的整页预览。

## 2026-12-20 招聘开放与截止 {#jobs}

- `61bc2507f` 上的 CMS 候选。实现见 `services/{vacancy,versions,publication}.rs`、`repositories/{reviews,site}.rs` 和文章模板。迁移 `2026_12_20_030015_add_cms_revision_window` 为修订增加可空的起止秒数，保留现有表。升级在重启 Web、Worker 前执行 `./artisan module:migrate Cms --force`。生产回滚不得在继续提供招聘页面时删除时间字段。
- 守卫 `admin-forum-final`，隔离源码 `cargo fmt -p module-cms`、单独格式化宏发现的迁移、`cargo test --locked -p module-cms` 集成 11/11、`cargo build --locked -p openrust --features admin,blog,cms,forum`、`--final-checks` 退出 0。新增 `jobs_filter_the_approved_window_before_listing_and_keep_notes_private`，覆盖未审、未开放、截止、同刻、反向、非法日期、缺项、与单页冲突、审核预览及 HTML 转义。
- `admin-rel-pages`，双实例、临时 SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7，后两者经 `scripts/fixtures/{mysql,postgres}_acceptance.py`。网站与 API 同时开启，作者录入 Designer、工作地区、两个 UTC 时间和内部备注，另一人直接读取草稿 404。送审发布后改标题不改公开版。开放前和截止后栏目、详情、公开 API 均 404，索引排除岗位。实时时钟跨过开放时刻，两实例读回已审核标题、转义地区和起止值，私有备注不可见，200 响应带 no-store。SQLite 另用 390、1280 宽 Chromium 及 `config:cache`，截止后原页面重新加载 404。首次两进程共用缓存端口导致第二进程启动失败，改为先启普通实例再为第二实例生成配置缓存，两个端口复测通过。
- `admin-forms-final` 三库各验 CMS 单独迁移 16 项、6 张表，写入栏目后重跑保留数据，隔离库回滚至空再迁移，联系方式审批、恢复与版式切换通过。`admin-modules-docs` 三语内容、构建、两基址各 7095 个链接与模块页面 60 次检查通过。最终命令退出 0，分块体积提示仍在。日志在 `target/tmp/admin-relations/` 下 `cases174`、`compile174`、`window174-*`、`warmFixed174-sqlite`、`migrate174-*`、`contact174-*`、`strict174`、`docs174`。未验外部 CDN、跨机时钟差、实体手机或真实搜索引擎收录。

## 2026-12-20 下载与撤回 {#downloads}

- 基线 `57f535270`，隔离源码。CMS 的 `services/{versions,publication,downloads}.rs` 和 Admin 的 `RelationSelect` 共用现有私有媒体库。审核通过才在同一事务写入独立的线上引用。内部附件和公开文件不允许重叠。无需新增迁移或依赖。
- `admin-forum-final` 守卫运行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked -p module-cms` 12/12、`cargo test --locked -p openrust-admin --test access --test session` 62 通过，3 个手工预览未执行。新增 `downloads_require_a_live_approved_revision_and_exclude_private_files` 覆盖作者、审核人、匿名访客及撤回。全仓 `--final-checks` 格式与严格 Clippy 通过。合入独立数据库测试提交 `c4fc0c6a5` 后在隔离快照复跑通过，见 `strict177.log`。
- `admin-rel-pages` 双实例 HTTP，临时 SQLite、`scripts/fixtures/mysql_acceptance.py` MySQL 8.4.13、`postgres_acceptance.py` PostgreSQL 18.7。真实 Artisan 迁移、授权。作者上传两个文件，另一人上传一个。无选择、重叠、单页、错误版式及他人文件 422。访客未审、私有、他人、前导零、未知和非当前修订均 404。审核后修订 2 以附件返回 avatar.png，SHA-256 为 `431ced6916a2a21a156e38701afe55bbd7f88969fbbfc56d7fe099d47f265460`，带 no-store、nosniff，公开 API 未列出文件名。作者改草稿后仍可下载，删原件 409。换版后旧链接 404。恢复并发布修订 6，摘要相同，撤稿后 404，无残余线上引用。另测待审新文件解除草稿引用后删除，发布 404，审核仍待处理且旧下载有效，三库均通过。
- SQLite Chromium 390、1280 宽均实点下载并核对文件名与字节，无横向溢出。品牌图入口 404。`admin-modules-docs` 三语内容、构建、两基址各 7101 个导航锚点及 60 次模块页检查通过。以上命令退出 0，构建保留分块体积提示。日志在 `target/tmp/admin-relations/` 下 `compile175`、`download175-*`、`downRollback175-*`、`downUI175-sqlite`、`test176`、`suite176`、`strict176`、`docs176`。未验实体手机、CDN 和远程对象存储。

## 2026-12-20 产品及案例 {#catalog}

- 在 `7e8738eea` 基线上使用隔离源码。CMS 新增 `services/catalog.rs`，将原下载逻辑与图库合并到 `services/assets.rs`，沿用私有媒体、发布事务、关联选择、内容模型、旧修订恢复与模板。未改迁移。案例开发依赖 CMS-03.02，联验仍需后续区块、路由、国际化等功能。
- 工作流 `admin-forum-final` 执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked -p module-cms` 13 通过、`cargo test --locked -p openrust-admin --test access --test session` 62 通过、3 个原手工预览未执行。新增 `public_cases_resolve_only_live_products_and_never_show_private_specs`。全仓 `--final-checks` 格式和严格 Clippy 通过。
- `admin-rel-pages`、`admin-forms-final` 分别跑产品案例与原下载。隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7，后两者由 `scripts/fixtures/{mysql,postgres}_acceptance.py` 创建。实际 Artisan 装配两个 HTTP 进程，作者上传两张图片，将两个公开规格逆序录入并附内部备注，审核人发布，访客按模型顺序读到转义规格，内部备注、原图名称与未审修改不可见。图库返回 no-store PNG。2048×512 测试图片返回 1024×256，原自定义注释未透出。私有附件重叠、无规格、越权文件、空图库及单页标识返回 422。跨图库与下载访问、非规范编号、他人图片、旧版本 404。线上的图片从草稿移除后删除原件 409。
- 作者引用未审产品或其他案例 422。产品发布后可提交案例。另一次送审后产品撤稿，发布案例 422，访客仍 404。已发布案例继续可读且不再包含旧标题和链接。恢复产品历史并重审后链接恢复，图库使用新修订。产品换为普通文章后隐藏链接、规格与图库。SQLite 下 Chromium 在 390 和 1280 宽均实际点击案例链接，核对两图加载、转义和无横向溢出。
- `admin-modules-docs` 三语内容检查、构建、根与子路径各 7107 个导航锚点和 60 次模块页面检查通过。以上命令退出 0。见 `target/tmp/admin-relations/` 下 `compile178`、`product178-*`、`scale178-*`、`catalogUI178-sqlite`、`downloads178-*`、`suite179`、`strict179`、`docs179`。保留分块大小提示，未验实体手机、远程磁盘和图库高并发。

## 2026-12-20 多级导航与两个区域 {#navigation}

- `ee8bc8bc7` 的隔离候选，补入独立测试变更至 `a25bcd3e2`。Admin 资源、查询和服务见 `modules/cms/src/{admin/resources,repositories,services}/navigation.rs`，前台共用页头、页脚和展开模板。常规页面有导航时一次读取可见节点、一次批量核对目标，空树省略目标查询，无递归请求。未对高并发站点作吞吐承诺。
- 守卫 `admin-forum-final` 执行 `cargo build --locked -p openrust --features admin,blog,cms,forum`、`cargo test --locked -p module-cms` 14 项通过，回归 `navigation_is_area_scoped_and_prunes_branches_when_publication_ends`。Admin access 和 session 63 项通过，3 个手动预览跳过，全仓 `--final-checks` 通过。
- 守卫 `admin-forms-final`，隔离 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7，以 `artisan package:discover`、`module:migrate Cms --force`、`migrate:rollback --force` 验 17 条迁移、7 张 CMS 表、重跑保留导航、整批回滚。旧二进制写入 16 条迁移后插入栏目，新版只增 `030016_create_cms_navigation`，单批回滚只撤销导航，重装保留栏目。回滚删除导航表，仅对临时库执行。
- 守卫 `admin-rel-pages`，三库均跑同一二进制与两个 HTTP 实例。作者提交单页与新闻，审核账号发布，作者创建三级导航，页脚独立分组直达协议页，页头不变。同级调序后旧版本 409，移动后核对父键，隐藏分支后兄弟仍可访问。撤销页脚更新权限 403，跨区修改、其他作者读取 404，跨区挂载、循环、任意 URL、他人目标、撤稿后再次绑定 422。撤稿后另一实例首页不含失效链接和空分组，原页面 404。
- SQLite Chromium 390 和 1440 宽使用 Enter、空格展开、进入页头单页和页脚协议、点击新闻，无横向溢出。登录后台核对两个区域的英文 Schema、名称和记录。未验真机。三语文档 `admin-modules-docs` 内容、构建、两基址各 7110 个导航锚点、60 次模块页面检查通过。以上命令退出 0，保留构建分块体积提示。见 `target/tmp/admin-relations/` 下 `cases184`、`compile184`、`migrate184-*`、`nav184-*`、`suite184`、`strict184`、`docs184`。与自定义 URL、国际化及无头输出联验待后续批次。

## 2026-12-21 应用级字段、钩子和修订事件 {#field-types}

以 `53a8ebde5` 加本批改动为候选。macOS ARM64，`./scripts/check --workflow admin-forum-final --source target/tmp/admin-relations/host143`，日志位于 `target/tmp/admin-relations/`。固定框架基线沿用[专项计划](../plans/cms.md#boundary)。复用服务容器、资源写事务、类型化事件和数据库队列。另核对 [Statamic 字段](https://github.com/statamic/cms/blob/5.x/src/Fields/Fieldtype.php)、[Wagtail 8.1 钩子](https://docs.wagtail.org/en/stable/reference/hooks.html)及其[登记顺序](https://github.com/wagtail/wagtail/blob/main/wagtail/hooks.py)。采用应用内显式注册，回调无需全局状态，不引入新 crate。

- CMS-14.05 与 CMS-14.01。外部 Provider 仅通过 `module_cms::extensions` 注册，拒绝保留键、重复及替换不存在的类型。明确替换后按新实现生成摘要。不同应用共用 SQLite 文件，注册表独立。保存后更换类型失败。字段未登记、占用公开联系方式或产品规格的字段、值无效均返回 422。核对失败零主记录，作者不能自审。审核预览及公开详情只有掩码，默认私有值不出现。移除登记不返回摘要，保存失败，作者读取原值不变。恢复后原审核版本可访问。原有 7 张业务表，仅为 cms_model_fields 新增可空列 extension。运行 `./artisan module:migrate Cms --force`，共 18 个迁移文件。
- CMS-14.04 与 CMS-14.03。包测试按优先级和同级标识顺序处理，规范化后标题超长和空正文 422。事务中拒绝 409，主记录、字段与修订无残留，局部更新失败保留原记录。陈旧版本拒绝。独立监听器读取四个已提交版本，恢复可见来源版本，送审只触发一次，失败操作无事件。两轮 `cargo test --locked -p module-cms --test sections -- --test-threads=1 --nocapture`，字段初版 15 项，含钩子及事件的候选 16 项全部通过，日志 `cms278.log`、`cms279.log`，退出 0。
- 三库入口 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test cms_fields -- --test-threads=1 --nocapture`。为复用隔离制品，先以 `--no-run --message-format json` 生成测试目标，在同一守卫内执行该目标。正式宿主使用 `cargo build --locked --bin main --no-default-features --features admin,cms`。从英文文档提取 Provider 示例并与两份中文示例逐字比对。独立空站执行包发现、两轮迁移、授权、路由检查及模块重跑。Chromium 390 宽创建模型，未知字段类型 422 修正为 ticket 后 201，1280 宽在另一进程编辑读回。SQLite、MySQL 8.4.13、PostgreSQL 18.7 均验证写入、审核、停用和重新装配。首轮跳转后读取响应体失败，改从另一进程查询持久化记录。`live278c.log` 101，`live278d.log` 0。
- 验收期间因临时制品和冷编占用触发磁盘停线，见 `live278.log`、`live278b.log`、`live279.log`，退出 75。守卫持锁回收后恢复隔离 Provider，分阶段编译验收目标和应用。
- 最终候选 `prepare279b.log`、`build279b.log`、`live279b.log` 退出 0。隔离开发配置关闭调试信息、保留断言，部分包使用按体积优化，依赖和功能不变。三库重新执行字段全部操作，新增外部应用中声明的队列监听器。启动两个 HTTP 进程，用 database 队列检查草稿、送审两条载荷均无原文和摘要。独立 Worker 提交消费方记录后暂停，夹具强杀进程，确认首条记录存在且两项任务均未确认。在隔离库将被占用任务的 reserved_at 设为过期，启动两个 `artisan queue:work database --queue=cms-index --once --sleep=0 --tries=3 --memory=256`。消费者以内容和修订双列主键去重，实测各版本只有一条记录，待办与失败队列无残留。接收表仅为测试夹具。两项夹具误用保护同时通过。此路径不涵盖数据库提交至任务入队之间的进程中断，仍须对账，未测试 Redis 队列或假设投递严格一次。
- 交付检查采用原始 Cargo 配置。嵌套验收格式和 27 个目标严格 Clippy（`nested-merged278.log`），根工作区 `--final-checks`（`strict278.log`）和 `cargo check --locked -p module-cms --no-default-features`（`regfinal278.log`）退出 0。文档工作流 `admin-modules-docs` 下 `node docs/tests/check_content.mjs`、`npm --prefix docs run build`、`docs/tests/{check_scope,modules139}.mjs` 退出 0，保留站点大分块提示。三语 5 章 390/1440 视口，根与 /docs/ 各 7257 个锚点，见 `docs279.log`。主项目无新增依赖。未验真机和跨平台发布、第三方区块、语言版本与组合恢复，CMS-14 父项保持待验。

## 2026-12-21 公开网址、搜索摘要、站点地图及改址 {#seo}

- 源码基于 `e3804d06b` 加本批，隔离工作流 `admin-forum-final`，源码及日志位于 `target/tmp/admin-relations/{host143,*.log}`。增加两份迁移，草稿与发布投影分开，短名历史以主键绑定内容。发布、旧修订归档、历史短名和审核决定处在同一事务。网站启用前执行 `./artisan module:migrate Cms --force`。实际升级与回滚测试只针对独立测试库，回滚会删除新增列和短名记录。
- `cargo test --locked -p module-cms --test sections -- --test-threads=1 --nocapture` 退出 0，SQLite 19 项。用 `python3 -B scripts/fixtures/mysql_acceptance.py -- env CMS_TEST_DATABASE=mysql` 或 `python3 -B scripts/fixtures/postgres_acceptance.py -- env CMS_TEST_DATABASE=pgsql` 为上述 Cargo 命令加前缀，测试参数加 `urls::canonical_addresses_follow_approved_snapshots_and_never_redirect_through_an_alias --exact`。MySQL 8.4.13、PostgreSQL 18.7 各 1 项退出 0。三库均经 Admin + CMS 的 TestApp 运行 Artisan migrate 两次、两次 admin:user、末尾 migrate:rollback --step=2 及再迁移，检查短名表和列存在、消失和重建。见 `cms282i{,mysql,postgres}.log`。测试配置保留断言，关闭调试符号和增量，按体积优化。
- CMS-10.01 和 04。作者创建，另一账号代改 404。草稿不存在公开地址，保留词、全网址、越界路径、歧义及重复占用被拒。审核人发布，默认路径 301 到短名，连续两次改名，所有旧入口一次 301 到最终地址，撤稿后均 404。已用短名拒绝其他条目占用。SQLite 另验单页清空短名退回默认路径，恢复首修订后再审核，旧路径不成环。
- CMS-10.02。通过真实回环 TCP 访问 HTTP 内核，GET 详情和 XML 返回 200，HEAD 200 无正文。不信任的 Host 在内核返回 400。详情源码的标题、描述已转义，改稿未通过前不变，清空时回落标题和正文。超长输入 422。CMS-10.03 使用 quick-xml 读回规范地址和撤稿结果，SQLite 另插入公开、过期和草稿数据，验证 1,001 个有效地址分成 1,000 和 1，页零 422 和越界 404。只验本地 URL 和可见性，不推断搜索引擎收录。
- 中间失败 `cms282b/c/e/h` 为测试编译问题，修正 XML API、配置回调和可变借用。`cms282f` 因不可信 Host 预期错误失败，分开断言合法访问和 400。以上失败退出码 101，最终均按上述范围复验。
- 最终检查。两份迁移单独执行 `rustfmt --edition 2024`。嵌套验收格式及 27 个目标严格 Clippy、全工作区 `--final-checks`、`cargo check --locked -p module-cms --no-default-features` 退出 0，日志 `nested-merged282.log`、`strict282.log`、`regfinal282.log`。新增的是现有锁定依赖的引用，Axum 仅用于验收。20 个迁移、8 张表。文档 `admin-modules-docs` 下内容检查、VitePress、`check_scope.mjs` 和 `modules139.mjs` 退出 0，三语五章，390/1440 宽，根及 /docs/ 各核对 7,266 条章节链接，见 `docs282.log`，保留大分块提示。尚未联验语言版本、跨域消费、并发超大站点、浏览器编辑器及发布环境。此批网络验证使用模块组装的真实内核，未重编整个宿主二进制。

## 2026-12-21 网站主题 {#themes}

- CMS-09.02 基于 `60c704b0c` 加本批，见 `modules/cms/src/{admin/resources,services,repositories}/themes.rs`。增加一份迁移，21 份迁移、9 张表，`cms_site` 保存站点主题和版本。管理资源无公开新增、通用编辑和删除入口。授权管理员通过 `cms.theme.activate` 切换，Admin 锁住版本，角色撤权后原会话 403，旧版本 409，路径、脚本、未知键 422。SQLite 另在应用覆盖中引用不存在的样式，切换 422，原主题、版本和覆盖文件不变。
- 隔离工作流 `admin-forum-final`、`target/tmp/admin-relations/host143`。验收前达到项目磁盘停线，守卫持锁回收构建产物后继续，`space283.log` 退出 0。热身编译完成后才更新快照。使用与上批相同测试配置。`cargo test --locked -p module-cms --test sections -- --test-threads=1 --nocapture` 21 项通过，1 项浏览器另跑。`cms283c.log` 退出 0。新增迁移后 SEO 验收回退步数调整为 3，保留原有表列断言。
- 设置 `ADMIN_PLAYWRIGHT_MODULE` 指向隔离 Playwright，执行同一 Cargo 目标并将测试参数替换为 `themes::public_theme_browser --ignored --exact --nocapture`。SQLite `cms283b.log` 退出 0。按[网址验收](#seo)使用 MySQL 和 PostgreSQL 临时 Docker 夹具，每次使用新库。分别执行网址用例、`themes::site_theme_changes_require_a_fresh_revision_and_live_permission --exact`、上述浏览器用例，MySQL 8.4.13 和 PostgreSQL 18.7 共 6 轮均退出 0，日志 `cms283c{mysql,postgres}{url,theme,browser}.log`。
- 三库均由真实 HTTP 内核提供回环服务。Chromium 通过管理 API 建立会话并提交切换，独立访客上下文以 390 和 1440 像素宽读取列表和详情，核对刊物、工作室、切回刊物的布局、无横向溢出、no-store、规范链接、转义摘要和标题。此项验证网站和管理动作，未点击后台 GUI，未验证多副本滚动发布、切换后模板被外部破坏、第三方主题或生产缓存代理。
- 交付前执行迁移文件 rustfmt、嵌套格式与 27 个目标严格 Clippy、工作区 `--final-checks` 和 `cargo check --locked -p module-cms --no-default-features`，分别见 `cms283c.log`、`nested-merged283.log`、`strict283.log`、`regfinal283.log`，退出 0。三语内容、VitePress 构建、站点导航及模块页在 390/1440 像素、根目录和 /docs/ 均通过，两个前缀各核对 7,269 条章节链接。见 `docs283.log`，退出 0，仍有大分块提示。

## 2026-12-21 独立语言修订与跨域阅读 {#languages}

- 基于 `f1fc12e86` 加本批，工作流 `admin-forum-final` 及隔离源码 `target/tmp/admin-relations/host143`。原有内容表增加语言与原稿关联和唯一索引，22 个迁移、9 张表。不增加翻译服务和前端依赖。启用前在目标项目运行 `./artisan module:migrate Cms --force`。仅在临时库回滚，回退 4 步再迁移并复核地址表和列。
- CMS-12.01、02。作者在同一模型中创建英文原稿和简繁译稿，拒无效或重复语言、译文嵌套、跨作者引用、改语言与他人修改。核对详情语言、互链、API 的已公开编号集合和站点地图。审核人分别发布，繁中定时前请求 404、提前发布 409，取消后重新预约。冻结应用时钟，运行 `schedule:run`，推进 61 秒后再运行两次，检查繁中内容公开、修订号独立。简中改稿后回到首修订，再发布为第 5 版。撤下英文后只剩两个译文可读，原稿返回 404。权限沿用作者和审核角色，未引入按语言的人员分派或跨作者协译。定时用同步队列，独立 Worker 的既有证据见[预约](#schedule)，本次未复测异步跨进程。
- CMS-13.01。实际公开 API 检查栏目、语言、短名、页码，列表只投影已发布摘要，草稿改栏目及改短名不改变已发布结果。非法键、数组和错误筛选 422，撤稿后详情 404。SQLite 另验默认关闭、仅 API 模式 21 项可见、1 项过期和 1 项未发布，前后两页分别 20 和 1 项。CMS-13.02 在第二个回环站点部署独立网页，Chromium 通过跨域 GET 取回列表和详情。无效栏目 422 后刷新成功，正文作为文本输出。独立管理会话撤稿后，点击旧链接返回 404，再次刷新列表为空。访客共 6 次请求，只访问公开内容接口，无管理会话和 Schema。
- `cargo test --locked -p module-cms --test sections -- --test-threads=1 --nocapture` 24 项通过，2 项浏览器另跑。指定 `ADMIN_PLAYWRIGHT_MODULE` 后用 `-- --ignored --test-threads=1 --nocapture` 执行 2 项均通过。MySQL 8.4.13 和 PostgreSQL 18.7 各按[网址夹具](#seo)运行四个独立新库，精确选择 `urls::canonical_addresses_follow_approved_snapshots_and_never_redirect_through_an_alias`、`locales::languages_share_only_their_approved_alternatives`、`headless::feed_exposes_only_published_fields_and_applies_all_filters_before_paging` 和 `headless::cross_origin_standalone_reader --ignored`。最终 `cms284l*.log` 十轮均退出 0。使用模块真实内核和 Artisan，未重编完整宿主，未验真机、真实外站、公开区块和多副本限流。
- 中间失败 `cms284b/d/e/f/g/h/j.log` 退出 101。修复查询构建器可变借用、将框架空参数包映射为空筛选、使用 `content_locale` 避免界面语言中间件先处理 `locale`、纠正分页测试夹具的列名及测试时钟类型。初轮三库后加强到期调度验证，以上述最终日志为准。
- 两次文档路径 `/` 和 `/docs/` 的三语导航、模块页与 390/1440 像素检查通过，分别检查 7,275 条章节链接。内容检查、站点构建与浏览器脚本 `docs284.log` 退出 0，仍有大分块提示。迁移文件单独 rustfmt、嵌套格式与 27 个验收目标严格 Clippy，根工作区 `--final-checks` 及 `cargo check --locked -p module-cms --no-default-features` 退出 0，见 `cms284l.log`、`nested-merged284.log`、`strict284.log`、`regfinal284.log`。

## 2026-12-21 可复用图文和扩展区块 {#blocks}

基线 `52e57b7b7` 加本批差异。macOS，隔离源码 `target/tmp/admin-relations/host143`，守卫工作流 `admin-forum-final`，同目录上一级留日志。CMS 增加 `030022_create_cms_page_blocks`，现 23 个迁移、10 张表，主子表按 `entry_id, position` 唯一。见[契约及调研](../plans/cms.md#blocks)。

- CMS-05.01。作者在两个单页引用同一已发布产品。未发布、跨作者、未知类型、自引用、跨页引用和 101 个子项均拒绝，错误定位到引用行，原内容未变。图库 URL 随来源修订 2 更新到 4，改稿期间两页仍展示旧文。撤下来源后 HTML 和公开 API 都移除卡片，其他区块保留。编辑接口重排保留行 ID，另一个用户访问 404，旧版本写入 409，恢复首版产生第 3 版草稿，未公开。这里验了图像链接，未额外下载图片字节。拖拽和完整页面预览仍待验。
- CMS-14.02。SQLite 外部 Provider 只经公开接口注册 badge，重复和保留名失败，拒绝空结果和 HTML。编辑、审核详情、实际单页和 API 对照 `private-42` 与 `Gold tier`，同库第二应用不注册时隐藏该块，原应用仍显示。未验证任意第三方实现，标题和正文文本由 Blade 转义。
- `cargo test --locked -p module-cms --test sections -- --test-threads=1 --nocapture` 28 项通过，2 项浏览器另跑。按[多语言验收](#languages)指定 Playwright 后 2 项通过（主题、跨站阅读）。按[网址夹具](#seo)在独占 MySQL 8.4.13 和 PostgreSQL 18.7 临时库逐个以 `--exact` 运行 `composition::shared_cards_only_follow_public_versions_and_cannot_nest`、`composition::block_ids_follow_reordering_and_recovery_revalidates_input`、`composition::one_to_a_hundred_cards_use_a_single_source_query`、`urls::canonical_addresses_follow_approved_snapshots_and_never_redirect_through_an_alias`。每个应用 Artisan migrate 连跑两次，末例回滚 5 步检查新表消失再重建。三库通过，见 `cms285c.log` 和 `cms285d*.log`，退出 0。真实请求通过 TestApp 内核，未验完整宿主安装及多副本。
- 性能单项。每库 5 条产品图文和 10 张登记媒体，页面循环放置 1、100 个卡片。启用框架查询日志只采集页面 GET，检查每组输出顺序、转义和 2/200 个图片链接。三库两档均 2 次内容查询，页面合计 4 次，不随卡片数变动，满足 ≤3 次内容查询。HTML 分别 3,385、47,561 字节。未测图片传输、吞吐、并发及其他性能门槛。
- 两次测试构建和首轮独立包检查触发 32 GB 停线，守卫退出 75，分别持锁释放 2,049,912,832、1,966,223,360 和 1,922,531,328 字节。最后一次见 `regfinal285.log.stop`，独立重跑见下。旧隔离快照的同内容文件经校验后使用独立的 APFS 克隆，保留源码。定向验证后持锁回收独占编译目录 1,935,949,824 字节，可用 33,275,768 KiB。未调整守卫。
- 守卫 `--final-checks`、迁移文件 rustfmt、`cargo check --locked -p module-cms --no-default-features`、嵌套验收 crate 格式及 27 个验收目标严格 Clippy 退出 0，见 `strict285.log`、`regfinal285.log`、`nested-merged285.log`。三语内容、VitePress 构建和浏览器检查见 `docs285.log`，退出 0，保留大分块提示。根路径与 `/docs/` 各检查 7,278 条章节链接及 390/1440 像素下的五个模块页面。
- 推送前快进至 `eb47cf6c7`。上游仅改验收源码与记录，CMS、宿主及其依赖与已验快照相同。同步隔离源码和嵌套清单，追加 `--test admin_install --test admin_password` 后嵌套格式和 29 个目标严格 Clippy 通过，见 `nested-merged285f.log`。本批未重新执行上游的安装测试。

## 2026-12-21 单页编辑器与限时预览 {#page-preview}

基线 `5b4aa63e8` 与本批差异。macOS，隔离候选 `target/tmp/admin-relations/host143`，守卫 `admin-forum-final`，日志在候选上一级。使用既有有序主子表，不增表。见[设计与调研](../plans/cms.md#page-preview)。

- CMS-05.02。作者登录实际 Admin 编辑器，先鼠标拖拽两块，保存后重开确认行 ID 交换。用空格、方向键调整后放弃，服务端未变。再用键盘重排并保存，原 ID 和顺序恢复。390 像素宽度使用下移按钮，同时经接口提交新标题，旧版本保存返回 409，读取核对并发标题和顺序均未被覆盖。
- CMS-05.03。作者通过单页详情获取相对签名路径，真实浏览器在 1440、390 像素分别读取保存前后两种顺序。模板无横向溢出，响应禁止缓存和索引。访客 JSON 请求 401，公开网页和详情对未发布内容为 404。已登录另一作者收到 404。添加查询参数或应用时钟前移 301 秒返回 403，重新获取后可读，修订推进使旧路径返回 404。已发布后再次改稿，只有作者预览能看到新标题。撤销查看能力原会话重访 403。关闭 CMS Web 后，API 单开也无预览地址和预览路由。后台用文本展示预览路径，浏览器测试通过详情 API 读取它，没有模拟复制粘贴。
- `cargo test --locked -p module-cms --features openrust-admin/ui --test sections -- --test-threads=1 --nocapture` 与移除 `--features openrust-admin/ui` 分别通过 30 项。设置 `ADMIN_PLAYWRIGHT_MODULE` 后在 UI 组合加 `--ignored` 通过全部 3 项。见 `cms286d.log`、`cms286e.log`、`cms286df.log`。按[网址夹具](#seo)，MySQL 8.4.13 与 PostgreSQL 18.7 各两个独占临时库，分别指定 `composition::preview_is_private_bound_to_the_current_revision_and_expires --exact` 和 `composition::editor_reorders_real_page_blocks --exact --ignored`。见 `cms286c{mysql,postgres}{0,1}.log`，全部退出 0。三库均使用实际内核和迁移，浏览器通过回环 HTTP。未重编完整宿主，未测移动真机、非默认部署前缀及多副本预览。
- 守卫 `--final-checks`、独立验收清单格式及 29 个目标严格 Clippy 通过，见 `strict286.log`、`nested-merged286.log`。三语内容、站点构建和浏览器退出 0，见 `docs286.log`。保留大分块提示。根路径及 `/docs/` 各 7,281 条章节链接，三语五个模块页面在 390/1440 像素通过。闲置验收快照通过同内容 APFS 克隆节约 325,922,816 字节，保留原路径、字节、模式和修改时间。持锁回收本工作流已停用组合产物 150,298,624 和 1,936,355,328 字节，严格检查前可用 33,348,252 KiB。

## 2026-12-21 广告位、轮播与定时投放 {#placements}

基线 `4522dc405` 和本批差异，macOS，守卫 `admin-forum-final`，隔离源码 `target/tmp/admin-relations/host143`，日志在上一级目录。[设计与参考](../plans/cms.md#placements)。新增 `cms_placements` 和 `cms_banners`，共 25 个 CMS 迁移、12 张表。三库均从空库迁移、重复执行，回退末七项检查两表移除后重迁。

- CMS-07.01。运营选择自己授权公开的图片。拒绝未选、他人图片、空替代文字、危险目标、颠倒或非规范时段。验证站内查询参数和 HTTPS、转义的替代文字。只返回私有磁盘生成的 PNG 和 `private, no-store`。跨位置、他人图片、非规范编号、旧版本请求返回 404。
- CMS-07.02。Chromium 390 和 1440 宽度加载真实四张缩略图，三图按 3、1、2 排列，方向键保持焦点，首尾循环，减少动态效果时不自动播放。手动开始后观察六秒轮换，空格暂停后再等 6.2 秒不动。无横向溢出，单图无按钮，禁用脚本时四个链接均可读。
- CMS-07.03。同一作者不能重复或改名，其他作者可用相同标识但不可编辑他人的记录。单页同时绑定三处，空位略去。停用主位即时撤下，侧位保留，旧版本更新 409，单图不加载脚本。
- CMS-07.04。两个独立应用实例共享临时库，分别运行 `schedule:run`，在起点前 60 秒、起点、结束前 1 秒和终点读取，网页及公开 API 显示次数均为 0、1、1、0。核对后台时段和第一实例图片响应 404、200、200、404。未模拟多主机时钟偏差或独立进程同时请求。投放时间按请求计算，不推送刷新已打开的页面。
- 初测 `cms287c.log` 发现模板不支持计数表达式及测试错误假设空区块仍有数组。改在渲染时判定多图，明确断言空结果省略字段。复跑 `cargo test --locked -p module-cms --features openrust-admin/ui --test sections -- --test-threads=1 --nocapture` 及去掉 UI 各通过 32 项。设置 `ADMIN_PLAYWRIGHT_MODULE` 后单跑 UI 组合的 `--ignored` 全部 4 项通过。见 `cms287{d,e,g}.log`。按[网址夹具](#seo)分别用 MySQL 8.4.13、PostgreSQL 18.7 临时库，在上述 UI 命令逐次加 `--exact` 和 `delivery::placement_scope_media_and_unsafe_destinations`、`delivery::delivery_window_is_half_open_across_two_instances`、`urls::canonical_addresses_follow_approved_snapshots_and_never_redirect_through_an_alias`、`delivery::browser_uses_keyboard_and_respects_reduced_motion`（最后一项加 `--ignored`）。每项独占空库，见 `cms287f{mysql,postgres}{0,1,2,3}.log`。均退出 0。
- 守卫 `--final-checks` 及独立清单格式、29 个目标严格 Clippy 退出 0，见 `strict287.log`、`nested-merged287.log`。三语内容、站点构建和桌面、移动浏览器通过，根路径和 `/docs/` 各 7,284 条章节链接，三语五个模块页面 390/1440 通过，保留大分块提示，见 `docs287.log`。未验证完整宿主打包、广告位后台表单的逐控件操作、不同主题下投放及移动真机。

## 2026-12-21 访客表单、收件与客服 {#forms}

`58afe5fd5` 与本批差异，macOS，守卫 `admin-forum-final`，候选 `target/tmp/admin-relations/host143`，日志在上一级。[方案和来源](../plans/cms.md#forms)。新增 `cms_forms`、`cms_submissions`，共 27 个 CMS 迁移、14 张表。空库迁移两次，回退末九项确认表移除，重新迁移。

- CMS-08.01。匿名访客持会话和 CSRF 令牌提交，一次 201，原回执重复九次为 409，第十一次新请求 429，库中一条。列表不投影答案，匿名详情 401、其他账号 404。浏览器 390 和 1440 宽度从公开页读取必填和长度，实际提交表单并读到不含答案的回执，所有者在详情分别读回。
- CMS-08.04。先改模型的字段名并新增必填字段，未保存表单前原规则仍可提交。重新保存后旧修订 409，新规则拒绝缺少新增值。拒绝超长、数组、未知字段、缺必填、非整数及缺联动字段。旧单保留原标签和回答。关闭后 GET、POST 404。表单带会话，缓存头为 `no-store, private`，首轮修正仅预期 `no-store` 的断言。提交回执只用于同一请求重放保护，不按身份去重。
- CMS-08.03。两个 TestApp 实例连接同一隔离库，用 `tokio::join!` 同时争一席，状态集合为 201、409，总数 1。满员页面 410，扩容后显示剩余 1。时钟推进到截止秒，页面 410，提交 409。非正名额 422。未压测大批量并发。
- CMS-08.02。未发布产品和伪造产品号均拒绝，公开产品可咨询，撤下后新读写均拒绝。跨部门分派 403，同部门暂时改名独占测试库的站内信表模拟失败，返回 500，原单可读、接收者无权。恢复表后原版本重试成功，再重放 409。仅一条 `cms.inquiry` 且无答案，调离部门后详情 404。后台团队派发与 CMS 共用 `openrust_admin::organization::active_colleagues`，最终读取仍校验后台能力与当前部门。
- `cargo test --locked -p module-cms --features openrust-admin/ui --test sections -- --test-threads=1 --nocapture` 与关闭 UI 分别通过 36 项，设置 `ADMIN_PLAYWRIGHT_MODULE` 后 UI 组合另跑 `--ignored` 的 5 项。按[网址夹具](#seo)，MySQL 8.4.13 与 PostgreSQL 18.7 各六个独占临时库，分别追加 `--exact` 执行 `forms::published_definition_and_inbox_follow_separate_revisions`、`forms::message_replay_and_rate_limit_preserve_one_receipt`、`forms::last_place_is_serialized_and_deadline_is_exclusive`、`forms::inquiries_bind_products_and_retry_assignment_without_losing_private_answers`、`urls::canonical_addresses_follow_approved_snapshots_and_never_redirect_through_an_alias`、`forms::browser_submits_the_public_form`（加 `--ignored`）。见 `cms288{d,e,g}.log`、`cms288f{mysql,postgres}{0..5}.log`。未验独立多主机、外部邮件、所有后台表单控件和真机。CMS 独立功能 50/50，不替代横向检查与 R7。
- 回归与交付检查均退出 0。守卫下 `cargo test --locked -p openrust-admin --no-default-features --features ui --test session -- team_tasks_enforce_live_scope_revision_and_private_ownership --test-threads=1 --nocapture` 实际执行 1 项（`team288.log`）。`--final-checks` 全仓格式与严格 Clippy，独立验收清单格式和 29 个目标严格 Clippy（`strict288.log`、`nested-merged288.log`）。三语 VitePress 分别构建根路径和 `/docs/`，各核验 7,287 个链接，并在 390、1440 宽度检查每种语言的五个模块章节（`docs288.log`）。
