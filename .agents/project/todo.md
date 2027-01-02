# 项目待办

> **先解除当前版本的发布阻塞。** 从 P0-00 确定交付范围，按依赖选择第一个可执行项。受限时在[当前交接](current.md)登记缺少的环境、权限和恢复条件，继续其他可执行项。仅在对应交付范围实测通过、账本有证据后勾选完成。

## 发布阻塞清单

2026-12-16 按 `f4182a3ae` 整理。下表是执行顺序，编号对应下方原任务。状态中的“待验”表示证据不足，不代表已复现故障。历史结果只覆盖账本所列提交、平台和功能组合。范围未定时先跑默认骨架和已明确的组合。P0-01 至 P0-07 可按依赖并行，修复后须对最终快照复验受影响项。

| 优先级与编号 | 任务 | 依赖 | 验收标准 | 当前状态 | 验收证据或入口 |
|---|---|---|---|---|---|
| P0-00 | 确认 REL-V01 范围 | 目标业务与部署要求 | 列明平台、默认与完整预设、实际 feature、驱动、外部服务和制品形态，标明排除项 | 默认及完整预设可执行，正式外部组合待确认 | [候选验收矩阵](#rel-v01-candidate-matrix) · [路线图](roadmap.md) |
| P0-01 | 最低工具链预检 | P0-00 的候选组合 | Rust 1.99.0 用锁定依赖编译并运行对应测试，记录工具链与锁文件摘要 | 候选 `5af36abe7` 的 Windows x64 与 WSL2 Linux x86_64 两套预设编译和实际运行通过。macOS 保留既有证据，其余目标平台继续复验 | [候选最低工具链](audits/rel-v01-msrv.md#rel-v01-5af36abe7-windows) · [Windows 完整制品](audits/extension-release-licenses.md#rel-v01-5af36abe7-windows-full-zip) |
| P0-02 | LR-01 启动与装配 | LR-01-E | 以捕获 Rc 的消费者验证回调，覆盖 Provider 最终配置、环境选择、失败传播及退出码 | `968058847` 的 Windows 与 Linux 轻量制品通过 36 次启动拒绝，完整制品再通过 42 次，其中包括用户设备 Provider。四套制品修正配置后均可生成缓存并列出路由。`5af36abe7` 保留同步 `Rc` 回调、跨线程启动和服务替换证据 | [当前完整制品](audits/00-02/lr-01-macos-skeleton.md#rel-v01-968058847-full-startup-classification) · [当前轻量制品](audits/00-02/lr-01-macos-skeleton.md#rel-v01-968058847-startup-classification) · [同步回调](audits/rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth) |
| P0-03 | LR-03 数据库可靠性 | 隔离三库和 Unix 环境 | 验原生套接字、TLS 成功与拒绝、建库迁移及断连恢复。交付读写分离时实测主从切换 | `968058847` 通过 MySQL 和 PostgreSQL 的 TLS、建库与快照、两库主备提升和原会话恢复、MySQL 原生 Unix 套接字以及 MariaDB 迁移重跑。SQL Server IPv6 沿用历史证据，目标拓扑继续验收 | [数据库接续](#数据库与运行环境) · [当前候选消费者](audits/rel-v01-msrv.md#rel-v01-968058847-database-consumers) · [SQL Server 实测](audits/rel-v01-msrv.md#rel-v01-5af36abe7-sqlsrv-tls) |
| P0-04 | LR-04 Worker 关停与恢复 | P0-03 对应后端、隔离队列 | 在领取期间发关停信号，核对任务归属、释放、重试、退出及重启恢复，多节点组合验竞争 | `968058847` 的 Linux 制品通过四后端双容器竞争、关停和恢复。Windows x64 与 WSL2 的定向结果保留，跨物理主机与托管队列按目标环境验收 | [当前四后端 Worker](audits/08-04/docker.md#rel-v01-968058847-worker-contention) · [领取记录](audits/laravel-rust-v030-delta.md#worker-关停时的数据库领取) |
| P0-05 | LR-02 认证和会话 | P0-02、P0-03 | 真实请求验证改密和用户失效、越权拒绝、取消后会话归还、跨请求及跨用户隔离 | `968058847` 的 Windows x64 完整 ZIP 通过双账号隔离、跨副本会话及改密失效、动态口令和单次恢复码。默认应用保留真实 SMTP 证据，WSL2 保留会话断连恢复和三库授权证据 | [当前完整制品认证](audits/00-03/init-full.md#rel-v01-968058847-windows-full-accounts) · [认证邮件](audits/rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth) · [认证任务](#2-lr-02-http认证验证与测试) |
| P0-06 | LR-01、LR-05 扩展边界 | P0-00、LR-01-B 至 D | 关闭、单开和交付组合分别检查依赖、编译、启动及服务访问，核对生成代码和驱动选择 | 55 组依赖树、20 组反向检查及 B3 组合 75 项通过。冻结候选的默认 Blade 与完整预设 Inertia 各通过 50 份清单及实际前端产物复验，其他目标组合按扩展账本跟踪 | [扩展接续](#p0-lr-01-骨架和可选能力) · [生成项目交付依赖](audits/dependency-decoupling.md#rel-v01-5af36abe7-delivery-dependencies) · [驱动夹具](../../tests/acceptance/tests/custom_providers.rs) |
| P0-07 | 安装、升级及重跑 | P0-02 至 P0-06 对应能力 | 干净源码跑 `install:init` 和 `install:full`，验重编译、单机、双副本、失败恢复、定制保留及适用升级路径 | `968058847` 的 Windows x64 干净源码通过完整首装、故障恢复、原位重装、定制保留和关闭默认 feature 的锁定检查。独立程序预检及完整制品双副本亦通过。macOS 和 WSL2 保留历史结果，目标平台按候选矩阵验收 | [当前首装与重装](audits/00-03/init-full.md#rel-v01-968058847-windows-install-reinstall) · [独立制品](audits/00-03/init-full.md#rel-v01-968058847-windows-full-accounts) |
| P0-08 | 冻结候选并回归 | P0-01 至 P0-07、选入的 P1 与 P2 | 固定提交、Cargo.lock、平台与 feature，跑格式、严格 Clippy、相关全量测试及业务端到端，登记失败与跳过 | `968058847` 的源码、安装投影、八组依赖、测试目标发现、品牌和命名已核对。Windows x64 的工作区与独立清单格式、全目标严格 Clippy 通过，实际制品按对应矩阵验收 | [当前候选门禁](audits/rel-v01-msrv.md#rel-v01-968058847-workspace) · [此前门禁](audits/rel-v01-msrv.md#rel-v01-fa485da85-workspace) · [应用回归](audits/rel-v01-msrv.md#rel-v01-16b3311bd-windows-consumers) · [验收标准](conventions.md#验收清单) |
| P0-09 | Linux x86_64 生产验收 | P0-08、原生隔离主机与 Docker 权限 | 最低工具链构建 Release，用实际制品验安装、迁移、HTTP、Artisan、Worker、缓存及关停恢复 | `968058847` 两套镜像通过 Docker Desktop amd64，轻量覆盖三库，完整覆盖 94 条 MySQL 迁移、Redis Worker、Reverb、HTTP、关停和容器重建。许可与 Debian 对应源码已核对。原生主机、生产配置与部署权限待验 | [当前轻量制品](audits/08-04/docker.md#rel-v01-968058847-linux-default) · [当前完整制品](audits/08-04/docker.md#rel-v01-968058847-linux-full) |
| P0-10 | Windows 发布矩阵 | P0-08、x64 与 ARM64 实机环境 | 验标准制品、无编译器安装、真实终端、服务拉起和关停及 Docker Desktop、Compose、Buildx | `968058847` 两套原生 ZIP 通过计划任务托管、自动拉起、关停与 Worker 恢复。轻量覆盖三库及 ConPTY，完整覆盖 MySQL 94 条迁移及 Redis。WSL2 后端通过实际自动重启及关停恢复。系统级 SCM、ARM64、独立无工具链主机和其他目标后端待验 | [当前轻量 ZIP](audits/rel-v01-windows-hosting.md#rel-v01-968058847-windows-default-hosting) · [当前完整 ZIP](audits/rel-v01-windows-hosting.md#rel-v01-968058847-windows-full-hosting) · [当前 WSL2 后端](audits/rel-v01-windows-hosting.md#rel-v01-968058847-wsl2-hosting) · [外部条件](audits/rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external) |
| P0-11 | LR-06 三语交付 | P0-08，随实现提前核对 | 逐章核实 68 个入口的适用契约、示例与模板，验三语链接、构建、浏览器及最终地址 | `6cc46be7d` 的 39 库 Rustdoc 和三语站点双前缀通过。两份归档、匹配许可及本机取件复用 `968058847` 的结果。正式 `0.x` 来源、最终地址与未实测的示例继续验收 | [当前文档快照](audits/laravel-rust-navigation.md#rel-v01-6cc46be7d-docs) · [三语代码示例](#6-lr-06-三语文档与交付准备) · [文档制品取件](audits/rel-v01-distribution.md#rel-v01-968058847-doc-downloads) |
| P0-12 | REL-V01 分发批准 | P0-09 至 P0-11、纳入交付的外部验收 | 核对版本、目标硬件、许可、制品与升级说明，完成用户验收并取得相应分发授权 | `968058847` 完整镜像通过 MySQL 与 Redis 升级回滚，六组制品及匹配许可通过本机收件，摘要和对应源码均已验证。三项上游归属、正式渠道、目标实机及批准待确认 | [当前升级与回滚](audits/rel-v01-distribution.md#rel-v01-968058847-rollback) · [同候选六组收件](audits/rel-v01-distribution.md#rel-v01-968058847-all-downloads) · [正式分发条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval) |

P0-08 的原生 Windows 格式入口已经复验。守卫按 Cargo 的完整目标清单分批格式检查，集中验收时沿用同一 `--final-checks` 命令。[Windows 格式阶段](audits/build-artifacts.md#windows-workspace-format)

P0-11 的导出器已通过 Windows 代码页 936 的清单读取回归。冻结候选 `16b3311bd` 的独立 Rustdoc 与三语站点通过本机集成验收。 [清单编码验收](audits/laravel-rust-navigation.md#rustdoc-cargo-manifest-utf8) · [当前候选文档](audits/laravel-rust-navigation.md#rel-v01-16b3311bd-docs)

同一系统代码页下，版本工具也已验证 UTF-8 清单读取、42 个成员的版本继承，以及 LF／CRLF 清单与锁文件的原字节恢复。 [工程工具回归](audits/workspace-versions/README.md#windows-tooling-manifest-encoding)

Rust 命名检查已通过同一 Windows 代码页的 42 个成员及未登记测试拒绝路径。Blade 的算术与原生块分别通过 Windows x64 实际消费者，Linux Artisan 的脚本与 PTY 定向测试通过。 [测试发现与运行记录](audits/testing-rust.md#windows-rust-naming-encoding)

## 按范围安排的后续工作

| 优先级与编号 | 范围与依赖 | 验收标准 | 当前状态与证据 |
|---|---|---|---|
| P1-01 | LR-01 至 LR-04 核心契约，依赖对应装配和数据路径 | 逐项跑公开消费者、错误路径和真实入口，交付范围内的缺口在 P0-08 前关闭 | [按批次接手](#laravel-rust-对齐开发与接续)，[固定版差异](audits/laravel-rust-v030-delta.md)仍有余项 |
| P1-02 | Artisan 占位命令 | 逐命令核对保留、替代或撤销方案 | 21 项已实现并完成去留裁决。发布组合和数据库特定能力继续按专项验收。见[命令清单](plans/artisan-planned-commands.md) |
| P2-01 | WH-00 → CM-00，E07 可并行 | 可靠接收后验回调关联与补派，AI 另验断流续读、重启与计费 | [专项优先级](#专项开发优先级)列出依赖和逐项账本，仍在实施 |
| P2-02 | LR-05 及观测、Tinker，依赖对应核心接口 | 按选入范围验证真实包消费者、开关、发布资源及恢复 | [扩展任务](#5-lr-05-可选扩展)与[观测交接](#observability-handoff)部分通过 |
| P3-01 | 外部服务与正式域名，依赖授权环境 | 按承诺范围核实真实回调、投递、鉴权和结果 | [真实服务](#external-acceptance)待外部条件，选入后须在 P0-12 前完成 |

P3 表示需要外部配合，可提前准备。未选入的可选服务不阻断基础版本。业务容量、跨主机性能压测、集群扩容性能及 Laravel／Loco 性能对比按用户决定暂缓，故障恢复仍按实际交付范围验证。

已完成记录见[本次归档](audits/todo-2026-12-16.md)、[历次归档](audits/completed-todo.md)及[计划归档](plans/archive/README.md)。下文保留原编号和实际待验分支。认领前核对[待认领的缺口](#待认领的缺口)、[当前交接](current.md)和并行改动。

## 高级模型开发优先级

2026-12-18 建议按下表分配高级模型，资源有限时先做前三项。优先分析并发时序、故障恢复、数据一致性和权限边界。先查已有验收证据，针对未覆盖场景复现、修复并回归；完成状态沿用原任务编号，待验风险不计为已确认缺陷。正式发布仍按[发布阻塞清单](#发布阻塞清单)执行。

| 顺序 | 专项 | 优先核对的场景与验收目标 |
|---|---|---|
| 1 | LR-04 队列、Worker 与工作流 | 验证[租约到期与改期竞争](audits/06-04/lr-04-workflows.md)、强杀接管和存储异常重试；核对[重试期限与异常预算](audits/06-04/lr-04-queue-dispatch.md)，确保已失败任务的记录、回调、链和批次结果一致。 |
| 2 | WH-00 [Webhook](plans/webhooks.md) | 先验可靠接收：并发重复回调、入库后派发失败、手动重放与自动恢复竞争；再验发送、共享附件和失联恢复。 |
| 3 | E07 [AI SDK 与网关](audits/ai/todo.md) | 可并行推进。先核对 G04 与 G22 已验范围，补测断流、重启、重复终帧和跨租户资源访问；按原费率快照核对预占、释放、结算与未知成本对账，再处理供应商协议差异。 |
| 4 | LR-03 数据库与 ORM | 三库核对异形行 upsert、默认值、唯一 ID、时间戳及跨批回滚；验证断连恢复、事务提交与事件派发顺序。 |
| 5 | LR-02 认证与权限 | 复核多 Guard、租户和常驻进程的身份隔离，会话失效、令牌撤销与并发消费，以及中间件顺序和私有频道授权。 |
| 6 | LR-01 框架内核 | 对照固定版 Laravel Rust，以真实消费者核对容器作用域、Provider 启动顺序、Facade 隔离、宏、Prelude、错误传播与扩展装配。 |
| 7 | CM-00 [内容审核](plans/content-moderation.md) | WH-00 可靠接收通过后联验提前回调、查单与通知竞争、任务号复用及归属变化；迟到结果不得覆盖终态或绕过发布限制。 |
| 8 | LR-04 缓存、锁与调度 | 验证双运行器竞争、长任务锁过期、继任者保护、Redis 故障转移与不可重放写入。 |
| 9 | LR-04 HTTP、存储与外部服务 | 验证请求体重放、取消清理、多应用同名挂载、跨盘失败保护、邮件附件与收件人隔离、通知和广播重试。 |
| 10 | 观测与实时通信扩展 | 核对 Horizon 选主、接管和排空，Telescope 脱敏与隔离，Pulse 聚合准确性及 Reverb 授权与重连。 |
| 11 | 安装、升级与交付 | 核对可选依赖冲突、安装失败恢复、升级保留应用定制、迁移安全、配置缓存和生产镜像启动。 |
| 进行中 | [管理后台与业务模块](plans/admin.md) | 用户已确认开工。Admin 提供后台，博客、论坛和 [CMS](plans/cms.md) 独立启用。 |

建议投入比例：队列、工作流与调度 20%，Webhook 与内容审核 15%，AI 25%，数据库 12%，认证 10%，框架内核 10%，存储、HTTP、观测及交付 8%。重复编译、格式检查和组合回归交给自动化。依赖账号、正式账单、跨主机或目标平台的验收单列，按[专项开发优先级](#专项开发优先级)记录实测边界。

<a id="module-progress"></a>

## 四模块进度

基于 `af5b6aa8c` 首次拆分。最新计入[视图与前端资源](audits/admin.md#rendering-modes)。CMS 50 项为独立功能通过，横向、跨模块和发布联验另计。每个独立操作只归一个模块，分母不含父任务、引用、原型复验、横向门槛或 R7。已验项数除以全部独立子项数，合计使用四模块的分子、分母分别相加。功能通过仅覆盖账本标出的路径，不能推定整个页面、真实设备或发布通过。

| 模块 | 子项 | 功能通过 | 待验 | 开发中 | 待开发 | 阻塞 | 完成率 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Admin | 364 | 364 | 0 | 0 | 0 | 0 | 100.0% |
| Blog | 57 | 57 | 0 | 0 | 0 | 0 | 100.0% |
| Forum | 49 | 49 | 0 | 0 | 0 | 0 | 100.0% |
| CMS | 50 | 50 | 0 | 0 | 0 | 0 | 100.0% |
| 合计 | 520 | 520 | 0 | 0 | 0 | 0 | 100.0% |

用 `python3 -B scripts/audit/module_progress.py` 只读复算。原生 Windows 可用 `python -B scripts/audit/module_progress.py`，脚本按 UTF-8 读取账本。每批一起改计划、勾选、账本证据和汇总。待验含已有部分实现、缺少范围证据或尚未逐项核实的能力。待开发表示仍欠相应的产品操作，可能已有底层组件。阻塞仅指有明确外部障碍。下列[模块子项](#module-items)保留原需求编号，CMS 见[原清单](#cms)。

## CMS 内容管理与门户建站 {#cms}

2026-12-20 已正式开工，详见[原提案与执行计划](plans/cms.md)及[验收账本](audits/cms.md)。先调研，再设计和实现。以下为用户原文。

> 在设计和实现方案前，优先联网调研 GitHub 热门开源项目及相关技术生态，核实是否已有成熟、稳定且经过实践验证的解决方案。优先复用现有框架能力和优质开源组件，合理借鉴优秀项目的架构设计与最佳实践，严格遵循本项目的开发规范、命名约定、目录结构及使用习惯。在保证功能完整性、可维护性、可扩展性和性能的前提下，保持实现简洁、易用，避免重复造轮子、过度设计和引入不必要的依赖。

- [x] P0 CMS-研究。已核对固定上游、GitHub 源码、版本、维护、许可、示例站和本仓实现，见[调研结论](plans/cms.md#research)。
- [x] P0 CMS-00。模块独立安装、组合装配与[公开来源聚合、停用和恢复](audits/cms.md#public-sources)已验。横向性能、恢复、扩展和发布继续按下列编号验收。
- [x] P0 CMS-编号。独立编号、名称、依赖图及 50 项一致性见[计划](plans/cms.md#items)和[账本](audits/cms.md#items)。
- [x] P0 CMS-PERF。[三库发布构建实测](audits/cms.md#performance-baseline)通过列表、深树、区块、缓存、双副本争用和定时任务中断恢复。冻结基线及正式发布边界见账本。
- [x] P1 CMS-案例与专项。已完成[生产案例及五类设计调研](plans/cms.md#research-more)。组件或契约改变时重新核对。
- [x] P1 CMS-SAFE。[三库备份与隔离恢复](audits/cms.md#site-recovery)通过损坏拒绝、文件恢复、权限、模型与主题保护、历史稿及两进程并发发布。
- [x] P1 CMS-EXT。[三库外部字段、区块、钩子、修订事件和语言版本](audits/cms.md#extension-consumers)及[跨模块实际公开来源](audits/cms.md#public-sources)通过。

**CMS-01 内容模型**

- [x] CMS-01.01 自定义模型 · P1，开发前置 00A。站点管理员建立 news 和 case 两个模型，重启后可分别使用。重复键和非管理员写入被拒。 [模型与字段实测](audits/cms.md#models)，内容消费与历史修订仍随父项联验。
- [x] CMS-01.02 字段 · P1，开发前置 01.01。建模员增加标题、整数和时间字段，独立客户端读回类型与顺序。拒保留键和误删在用字段。 [模型与字段实测](audits/cms.md#models)，内容消费与历史修订仍随父项联验。
- [x] CMS-01.03 关联 · P1，开发前置 01.02 02.01 11.01。编辑关联获准的案例和栏目，双向查回所选 ID。拒越权编号、循环与悬空引用。 [栏目与内容单选、并发实测](audits/cms.md#links)，完整发布联验仍随父项追踪。
- [x] CMS-01.04 验证规则 · P1，开发前置 01.02 11.01。建模员设置必填、长度及联动规则。浏览器和 API 同一无效输入定位同一字段且无半条记录。 [模型规则与子表定位](audits/cms.md#rules)，跨场景另验。

**CMS-02 栏目管理**

- [x] CMS-02.01 无限级栏目 · P1，开发前置 00A。编辑建立根、子、孙栏目并移动子树，重开保留父链。拒自指、挂至子孙和删除非空父项，深树见 PERF。 [栏目实测](audits/cms.md#sections)，跨功能联验仍随父项追踪。
- [x] CMS-02.02 排序 · P1，开发前置 02.01。编辑拖动和键盘重排同级栏目，刷新顺序和版本一致。拒跨父、缺项与旧版本，整组不变。 [栏目实测](audits/cms.md#sections)，跨功能联验仍随父项追踪。
- [x] CMS-02.03 权限 · P1，开发前置 02.01。管理员分授浏览、增改、删除和归属范围。撤权后旧标签、直达、选项和另一进程均不可操作。 [栏目实测](audits/cms.md#sections)，跨功能联验仍随父项追踪。
- [x] CMS-02.04 独立模板 · P1，开发前置 02.01 09.01。编辑为两个栏目指定不同已注册视图，前台分别渲染，拒无效模板名、路径穿越和越权切换。 [前台与修订实测](audits/cms.md#site)，父项仍需联验。

**CMS-03 内容管理**

- [x] CMS-03.01 新闻 · P1，开发前置 01.04 02.01 09.01 11.02。作者创建两条新闻并指定栏目，审核后列表和详情按发布时间一致。未审内容对访客不可见。 [前台与修订实测](audits/cms.md#site)，父项仍需联验。
- [x] CMS-03.02 产品 · P1，开发前置 01.04 11.01。编辑维护产品规格、图库和详情，访客只见已发布产品。拒非授权媒体，不涉及交易订单。 [产品及案例实测](audits/cms.md#catalog)
- [x] CMS-03.03 案例 · P1，开发前置 01.03 03.02 11.01。编辑录入案例并引用产品，前台展示可见关联。产品撤下后不泄露旧链接。 [产品及案例实测](audits/cms.md#catalog)
- [x] CMS-03.04 招聘 · P1，开发前置 01.04 11.01。编辑保存岗位、地区和截止日，访客查看有效岗位。错误区间拒写，过期状态在缓存后仍准确。 [双实例与时限实测](audits/cms.md#jobs)
- [x] CMS-03.05 下载等 · P1，开发前置 01.04 11.01。编辑上传附件并发布下载项，访客下载核对字节摘要。拒越界文件、撤稿后旧下载地址及未发布附件。 [发布与撤回实测](audits/cms.md#downloads)

**CMS-04 单页管理**

- [x] CMS-04.01 关于我们 · P1，开发前置 09.01 11.02。编辑创建关于我们并发布，固定路径跨进程读回。拒重复路径，更新草稿不改在线页。 [前台与修订实测](audits/cms.md#site)，父项仍需联验。
- [x] CMS-04.02 联系方式 · P1，开发前置 04.01 01.04。编辑维护联系方式并预览，线上核对展示与链接。拒危险链接、未授权地址修改与注入。 [联系方式实测](audits/cms.md#contact)，完整页面预览随 CMS-05.03。
- [x] CMS-04.03 服务协议 · P1，开发前置 04.01 11.04。法务编辑发布新版服务协议，原版可追溯。拒过期修订覆盖，回退后正文与版本一致。 [前台与修订实测](audits/cms.md#site)，父项仍需联验。

**CMS-05 页面搭建**

- [x] CMS-05.01 可复用区块 · P2，开发前置 04.01 14.05。设计师将同一图文块放入两个页面，复用更新遵守发布版本。拒未知块、循环引用和超限嵌套。
- [x] CMS-05.02 拖拽排序 · P2，开发前置 05.01。编辑鼠标拖拽及键盘调整顺序，保存重开核对块 ID 与顺序。取消不写入，旧版重排冲突。
- [x] CMS-05.03 页面预览 · P2，开发前置 05.01。编辑预览未发布页面，对比桌面和窄屏实际结果。拒过期或越权预览地址，访客缓存无草稿。

**CMS-06 导航管理**

- [x] CMS-06.01 多级导航 · P1，开发前置 02.01 04.01。编辑建三级导航，移动节点后前台顺序持久化。拒成环、未获准目标和危险协议。 [导航实测](audits/cms.md#navigation)
- [x] CMS-06.02 页头 · P1，开发前置 06.01。编辑绑定页头导航，访客展开二级并直达，移动端键盘可用。撤下目标后页头不再链接。 [导航实测](audits/cms.md#navigation)
- [x] CMS-06.03 页脚 · P1，开发前置 06.01。编辑单独发布页脚分组和协议链接，核对页头未改变。失效链接被隐藏，拒跨区改写。 [导航实测](audits/cms.md#navigation)

**CMS-07 广告管理**

- [x] CMS-07.01 Banner · P2，开发前置 07.03。运营绑定图、替代文本与目标地址。前台核对响应式展示，拒私有图和危险链接。
- [x] CMS-07.02 轮播图 · P2，开发前置 07.01。运营排序三张图，访客键盘切换、暂停和窄屏查看。无效项不展示，单项可读。
- [x] CMS-07.03 广告位 · P2，开发前置 05.01。运营创建不同位置并绑定页面，核对各自素材和无素材状态。拒重复标识和跨站修改。
- [x] CMS-07.04 定时投放 · P2，开发前置 07.03 11.03。运营设定起止时间，前后台跨边界读回，双副本重复调度不重复投放。拒反向时段。

**CMS-08 表单管理**

- [x] CMS-08.01 在线留言 · P2，开发前置 08.04。访客留言，客服在获准收件箱查回。拒重复和超频提交，陌生账号不可读。
- [x] CMS-08.02 咨询 · P2，开发前置 08.04。访客带产品来源咨询，客服分派与通知可追踪。拒伪造来源，通知失败重试不丢单。
- [x] CMS-08.03 报名 · P2，开发前置 08.04。访客提交报名表，授权人员核对名额和结果。截止后拒收，并发最后一席不能超额。
- [x] CMS-08.04 自定义表单 · P2，开发前置 01.04 14.05。建模员增添字段与必填条件后发布表单，提交保存定义版本。拒未知键、旧定义和非法值。

**CMS-09 模板管理**

- [x] CMS-09.01 Blade 模板 · P1，开发前置 00A 11.02。开发者登记列表、详情与单页 Blade 文件，渲染时转义用户内容。拒模板路径输入及数据库可执行模板。 [前台与修订实测](audits/cms.md#site)，父项仍需联验。
- [x] CMS-09.02 主题切换 · P2，开发前置 09.01。站点管理员在两套主题间切换，资源和缓存同步。缺失文件或预检失败保留旧主题。
- [x] CMS-09.03 模板覆盖 · P1，开发前置 09.01。宿主开发者覆盖单个视图，重装后保持定制，其余视图沿用包默认。移除覆盖后回落正确。 [前台与修订实测](audits/cms.md#site)，父项仍需联验。

**CMS-10 SEO**

- [x] CMS-10.01 自定义 URL · P1，开发前置 04.01。编辑设置自定义 URL，按规范化路径查询唯一已发布内容。拒保留路径、重复和歧义编码。
- [x] CMS-10.02 元信息 · P1，开发前置 09.01 11.01。编辑设置标题、描述和规范地址，访客检查源码转义与回落。草稿元信息不外泄。
- [x] CMS-10.03 Sitemap · P1，开发前置 10.01 11.02。爬虫拉取并解析 Sitemap，核对分页、域名与已发布 URL。撤稿和私有内容不出现。
- [x] CMS-10.04 301 跳转 · P1，开发前置 10.01。编辑改址后旧地址一次 301 到新地址，直接路由正常。拒外站、环和多跳链。

**CMS-11 内容工作流**

- [x] CMS-11.01 草稿 · P1，开发前置 01.02。作者保存草稿和新修订，重启后版本递增。旧标签修改冲突，匿名和其他作者不可读。 [三库修订及重启](audits/cms.md#drafts)，关联、联动和发布另验。
- [x] CMS-11.02 审核 · P1，开发前置 11.01。审核人退回附理由，作者重提后通过，核对审计及公开快照。拒自审和重复批准。 [审核、发布和撤回](audits/cms.md#review)，完整 Headless 接口按 CMS-13 联验。
- [x] CMS-11.03 定时发布 · P1，开发前置 11.02。编辑预约、改期和撤销，运行两个调度及独立 Worker，核对最终版本与一次通知。旧任务和中断重试不覆盖。 [三库到期与 100 条强杀重领](audits/cms.md#schedule)。
- [x] CMS-11.04 版本恢复 · P1，开发前置 11.01 01.03 01.04。编辑恢复指定版本为新草稿，核对引用、附件与原历史。拒跨内容恢复和权限已失效的引用。 [三库、两进程及编辑界面](audits/cms.md#restore)，发布与备份恢复另验。

**CMS-12 国际化**

- [x] CMS-12.01 多语言内容 · P2，开发前置 11.01。译者为同一条目创建简中、繁中与英文，按语言读取和切换。未知语言拒写，未发布译文不参与回落。
- [x] CMS-12.02 独立语言版本 · P2，开发前置 12.01 11.02。译者分别审核、定时、恢复及撤下译文，核对独立修订号。语言权限与缓存互不串用。

**CMS-13 Headless CMS**

- [x] CMS-13.01 API 内容输出 · P1，开发前置 11.02。匿名按栏目、语言、URL 获取规范分页和详情，与公开页一致。非法筛选拒绝，无管理字段和私有文件。
- [x] CMS-13.02 前后端分离 · P1，开发前置 13.01。前端开发者从独立站点使用公开契约渲染栏目与详情，不依赖后台 Schema。验证跨域、失败恢复及撤稿后失效。

**CMS-14 二次开发**

- [x] CMS-14.01 自定义字段 · P1，开发前置 01.02 14.05。宿主模块登记自定义字段，验证显示、校验、保存和 API 投影。重复标识失败，停用不丢原值。
- [x] CMS-14.02 区块 · P2，开发前置 05.01 14.05。宿主模块登记自定义区块，在真实页面插入和渲染。非法输出被拒，停用不泄露原始配置。
- [x] CMS-14.03 事件 · P1，开发前置 11.01 14.05。外部监听器记录内容修订事件。事务回滚无事件，双 Worker 重试仅产生一次业务效果。
- [x] CMS-14.04 钩子 · P1，开发前置 11.01 14.05。外部钩子规范化、复验和拒绝写入，核对事务顺序。失败无残留，提交后失败可恢复。
- [x] CMS-14.05 扩展接口 · P1，开发前置 00A。独立扩展按公开导入路径接入 CMS，复查注册、启动、覆盖和停用。重复标识拒绝，移除后原配置仍保留。

## 管理后台与应用分支计划

2026-12-19 已开工。依[执行顺序和交付门槛](plans/admin.md#执行顺序和交付门槛)推进，交付版本待定，不改变 REL-V01 发布阻塞清单。

- [x] R1 [骨架与首装工程复核](audits/admin.md#r1-start)通过。[三包骨架与导航实测](audits/admin.md#module-layout) 已验模块迁移、生成器、三库隔离、依赖关系及[单开、同装和重编恢复](audits/admin.md#dashboard-extensions)。[安装器及模块停用重装](audits/admin.md#module-roundtrip)四组通过。[首轮样板](audits/admin.md#screen-review)和[首登、作者及只读界面](audits/admin.md#first-site)已验，[同一新站](audits/admin.md#first-restart)已验改标、改密、建待办、重启与审计。[分页 SQL 与首屏基线](audits/admin.md#page-baseline)已记录。[博客分类与标签](audits/admin.md#relation-selects)已接入 B04/B05，[当前安装的 36 个侧栏入口](audits/admin.md#action-states)已验桌面切页、手机直达，[八次构建与复杂关联 SQL](audits/admin.md#build-matrix)已验。[真实博客、论坛表单及 U01 组织树](audits/admin.md#member-tree)已验四种宽度。[停用预览、依赖拒绝及重装](audits/admin.md#admin-reinstall)、[发布定制文件](audits/admin.md#admin-publish)、[资源标签刷新恢复](audits/admin.md#tab-restoration)、[内置管理员密码恢复](audits/admin.md#admin-recovery)、[双账号偏好隔离](audits/admin.md#account-appearance)已验。
- [x] R2 独立功能 92/92，[插槽及双客户端阶段联验](audits/admin.md#resource-hooks)通过。已验[后台导入和重试](audits/admin.md#sheet-worker)、[导入预检错误清单](audits/admin.md#sheet-report)、[失败项与批次管理、取消回执](audits/admin.md#typed-jobs)和[博客和论坛资源链接与撤权](audits/admin.md#resource-links)。按[03～05 和 API 合同](plans/admin-contract.md)核对具体契约。已验[会话与登录退出](audits/admin.md#typed-session)及[私有媒体](audits/admin.md#typed-media)，[生成器外键识别](audits/admin.md#foreign-columns)及[模型边界](audits/admin.md#generator-boundaries)已验，[目录和多级菜单](audits/admin.md#typed-navigation)已验，[角色客户端](audits/admin.md#typed-roles)与[错误响应和批量退回](audits/admin.md#typed-errors)已验，[跨子域会话](audits/admin.md#admin-spa)、[成员目录](audits/admin.md#member-client)、[分组转移](audits/admin.md#group-client)与[批量删除和范围隔离](audits/admin.md#bulk-delete)已验，[令牌授权交集及失效](audits/admin.md#resource-token)与[组织和字典客户端](audits/admin.md#typed-dictionaries)已验，[博客独立服务账号和触屏浏览器](audits/admin.md#blog-token)已验，实机与用户站点留在 R7。[同步 CSV、模板与预检](audits/admin.md#resource-csv)与[收件箱和审计](audits/admin.md#typed-inbox)已验，S15 继续异步交换、恢复与下载授权。
  - [资源钩子及生成器](audits/admin.md#resource-hooks)、[默认分组与工作台区块](audits/admin.md#dashboard-extensions)、[通用树](audits/admin.md#resource-tree)、[动作输入](audits/admin.md#action-input)、[版本检查](audits/admin.md#record-version)。
  - [五个资源位置](audits/admin.md#resource-slots)、[三库双副本](audits/admin.md#module-versions)、[第三方模块生成与钩子](audits/admin.md#shop-consumer)、[模块语言](audits/admin.md#module-locales)、[记录级详情区块](audits/admin.md#record-blocks)。
  - [博客修订与恢复](audits/admin.md#blog-history)、[主子表与逐行联动](audits/admin.md#child-rows)、[授权单选及多选](audits/admin.md#relation-selects)、[连续编辑及详情深链](audits/admin.md#editor-navigation)、[资源回收站](audits/admin.md#resource-trash)。
  - [主表局部更新联动](audits/admin.md#linked-fields)、[生成预览和定制保护](audits/admin.md#generator-preview)、[分区、全屏和跨页勾选](audits/admin.md#resource-layout)、[动作状态、详情操作和筛选](audits/admin.md#action-states)、[分步、标签页和离开保护](audits/admin.md#form-flow)。
  - [授权多列搜索和精确类型归属](audits/admin.md#column-search)、[整数区间](audits/admin.md#integer-ranges)、[多级分类关联](audits/admin.md#tree-lookup)、[字段格式](audits/admin.md#field-formats)、[跨进程往返](audits/admin.md#two-clients)。
  - [条件显示](audits/admin.md#conditional-display)、[列宽调整与记忆](audits/admin.md#column-widths)、[标题和字典行内编辑](audits/admin.md#inline-edit)、[行展开及关联预览](audits/admin.md#row-preview)、[多值联动](audits/admin.md#conditional-values)。
  - [子项拖动](audits/admin.md#child-drag)、[超额保护及唯一索引](audits/admin.md#child-limits)、[应用与模块页面、区块及动作生成](audits/admin.md#component-generators)、[多来源联动及子表详情](audits/admin.md#child-detail)、[单选、勾选和最后写入失败回滚](audits/admin.md#choice-controls)。
  - [中文候选输入保护](audits/admin.md#ime-edit)、[跨模块关联与反向引用](audits/admin.md#cross-module-select)、[表格选择](audits/admin.md#relation-picker)、[布尔和整数联动](audits/admin.md#typed-conditions)、[博客和论坛只读作者关联](audits/admin.md#resource-author)。
  - [主子表日期时间和日期区间](audits/admin.md#temporal-controls)、[编辑页动作和确认说明](audits/admin.md#action-display)、[金额、精度和百分比](audits/admin.md#decimal-controls)、[生成主键校验](audits/admin.md#generator-keys)、[代码、JSON、评分和动作表单联动](audits/admin.md#typed-editors)。
  - [批量动作与中途失败回滚](audits/admin.md#batch-edit-rollback)、[列表开关和只读权限](audits/admin.md#inline-switch)、[选色与品牌设置](audits/admin.md#color-input)、[主子表起止联动](audits/admin.md#linked-periods)。
  - [自由标签、固定多选及有序键值](audits/admin.md#collection-fields)、[编辑只读摘要及动作放弃保护](audits/admin.md#edit-summary)、[逐列关键词交集](audits/admin.md#individual-search)、[生成搜索列](audits/admin.md#generated-search)、[分类与标签筛选](audits/admin.md#relation-filters)、[树选、级联、图标与穿梭框](audits/admin.md#option-hierarchy)、[关键词组合及详情时间线](audits/admin.md#column-groups)、[详情分区与授权投影](audits/admin.md#detail-sections)、[私有媒体关联](audits/admin.md#resource-media)、[动态文本数组](audits/admin.md#repeater)。
  - [自定义分类树和 T01 本地可视化预览、下载、复制命令](audits/admin.md#shop-generator)、[事务动作钩子、时段、地区和身份字段](audits/admin.md#action-lifecycle)、[只写业务密码](audits/admin.md#resource-password)、[创建时的隐藏字段](audits/admin.md#hidden-field)、[列表缩略图](audits/admin.md#grid-thumbnail)、[批量动作异步执行与回执](audits/admin.md#action-batches)、[远程选择器联动](audits/admin.md#dependent-options)、[受限富文本](audits/admin.md#rich-text)、[列表与详情的显示钩子](audits/admin.md#resource-display)、[操作历史与同级树排序](audits/admin.md#record-history)、[第三方客户端历史回归](audits/admin.md#shop-clients)、[独立工具表单、时区与批次通知](audits/admin.md#tool-notices)、[本人最近操作与多级菜单](audits/admin.md#personal-navigation)、[消息筛选和断线补读](audits/admin.md#notification-filter)、[个人双因素认证管理](audits/admin.md#factor-management)、[多标识建号](audits/admin.md#member-identifiers)、[跨公司调岗与旧链接](audits/admin.md#member-transfer)、[限定删除入口](audits/admin.md#deletable)、[送审、退回和重提](audits/admin.md#blog-submission)。
- [ ] [ADMIN-00～10 管理后台扩展](plans/admin.md#当前交付清单) 用户现场验收未通过。R0～R2 按博客文章和论坛主题的实际消费继续验证完整业务流程。复核暗色、错误状态、不同角色和窄屏操作。
- [x] R3～R6 独立子项已按[逐页规格](plans/admin-product.md#pages)和[模块子项证据](#module-items)核对，包括团队授权、运营、审计、监控与工具。
- [ ] R7 继续用同一候选复核六组空站、66 页、13 个用户故事和框架接入矩阵。沿用[已有本机证据](audits/admin-r7-pages.md)，现场与实体设备按[外部条件](#external-acceptance)登记，交付组合见 R7-10.01～03。
- [x] [BLOG-01～05 博客模块](plans/blog.md) 已验[批量审核和重试](audits/admin.md#review-retry)、[草稿修订](audits/admin.md#blog-history)。[送审、退回与重提](audits/admin.md#blog-submission)、[发布与撤稿](audits/admin.md#blog-publication)、[关联快照](audits/admin.md#blog-labels)、[定时发布](audits/admin.md#blog-schedule)、[访客 API](audits/admin.md#blog-visitor)、[审核站内信](audits/admin.md#blog-notices)已验。[迁入与恢复](audits/admin.md#blog-archives)通过，独立功能 57/57。[R4 安装、组合、停用和恢复](audits/admin.md#module-r4)通过。
- [x] [FORUM-01～05 论坛模块](plans/forum.md) [版块树、授权、撤权、跨版移动与锁帖](audits/admin.md#forum-moderation)已验。[并发回复、引用和隐藏](audits/admin.md#forum-replies)已验。[分区、锁版与公开阅读](audits/admin.md#forum-directory)通过。[举报、转处置和内容结案](audits/admin.md#forum-reports)通过。[置顶、精华与搜索](audits/admin.md#forum-highlights)、[合并与计数修复](audits/admin.md#forum-merge)通过。B07～08 [编辑历史](audits/admin.md#forum-edits)、[附件](audits/admin.md#forum-files)和[人工审核](audits/admin.md#forum-review)通过。[发帖限流和反垃圾](audits/admin.md#forum-posting)通过。[异步审核与人工冲突](audits/admin.md#forum-screening)通过。[B10 处分、申诉和恢复](audits/admin.md#forum-appeals)通过。[B06 按版主筛选](audits/admin.md#forum-board-filter)通过。[提及、关注、收藏和未读通知](audits/admin.md#forum-inbox)通过。[私信、屏蔽与断线补偿](audits/admin.md#forum-direct)通过。[论坛并发、审核恢复与整站还原](audits/admin.md#forum-recovery)通过。独立功能 49/49，[R4 组合联验](audits/admin.md#module-r4)通过。

<a id="module-items"></a>

## 三模块逐项核验

### Admin 独立子项

[计划与操作标准](plans/admin.md#items) · [证据](audits/admin.md#items)

**[BOOT 01.01 · 空站安装与恢复](plans/admin.md#adm-boot-01)**

- [x] ADM-BOOT.01 默认应用无后台依赖 · P0 · 功能通过 · R1
- [x] ADM-BOOT.02 完整与纯API构建 · P0 · 功能通过 · R1
- [x] ADM-BOOT.03 首位管理员与重启 · P0 · 功能通过 · R1
- [x] ADM-BOOT.04 发布保留定制 · P0 · 功能通过 · R1
- [x] ADM-BOOT.05 卸载原位恢复 · P0 · 功能通过 · R1
- [x] ADM-BOOT.06 命令行管理员密码恢复 · P0 · 功能通过 · R1
- [x] ADM-BOOT.07 资产版本锁定 · P0 · 功能通过 · R1
- [x] ADM-BOOT.08 多语言与翻译覆盖 · P0 · 功能通过 · R1

**[UI 01.03 管理外壳](plans/admin.md#adm-ui-01)**

- [x] ADM-UI.01 三布局与主题 · P0 · 功能通过 · R2
- [x] ADM-UI.02 菜单搜索及面包屑 · P0 · 功能通过 · R2
- [x] ADM-UI.03 关闭右侧标签与最近收藏 · P0 · 功能通过 · R2
- [x] ADM-UI.04 刷新恢复标签 · P0 · 功能通过 · R2
- [x] ADM-UI.05 页面进度及滚动还原 · P0 · 功能通过 · R2
- [x] ADM-UI.06 键盘与触屏详情 · P0 · 功能通过 · R2
- [x] ADM-UI.07 移动端与暗色全页 · P0 · 功能通过 · R2

**[FD 03.01 基础字段](plans/admin.md#adm-fd-01)**

- [x] ADM-FD.01 文本枚举与开关 · P0 · 功能通过 · R2
- [x] ADM-FD.02 数值边界 · P0 · 功能通过 · R2
- [x] ADM-FD.03 精确小数 · P0 · 功能通过 · R2
- [x] ADM-FD.04 邮箱链接与复制 · P0 · 功能通过 · R2
- [x] ADM-FD.05 密码不回显 · P0 · 功能通过 · R2
- [x] ADM-FD.06 富文本过滤 · P0 · 功能通过 · R2
- [x] ADM-FD.07 Markdown预览 · P0 · 功能通过 · R2
- [x] ADM-FD.08 颜色输入 · P0 · 功能通过 · R2
- [x] ADM-FD.09 日期时区 · P0 · 功能通过 · R2

**[IN 03.02 高级输入](plans/admin.md#adm-in-01)**

- [x] ADM-IN.01 地区手机号证件 · P0 · 功能通过 · R2
- [x] ADM-IN.02 同日时段联动 · P0 · 功能通过 · R2
- [x] ADM-IN.03 日期与UTC联动校验 · P0 · 功能通过 · R2
- [x] ADM-IN.04 单多选 · P0 · 功能通过 · R2
- [x] ADM-IN.05 远程选项与撤权 · P0 · 功能通过 · R2
- [x] ADM-IN.06 图片附件选择 · P0 · 功能通过 · R2
- [x] ADM-IN.07 集合字段 · P0 · 功能通过 · R2
- [x] ADM-IN.08 字典选项刷新 · P0 · 功能通过 · R2
- [x] ADM-IN.09 自定义字段注册 · P0 · 功能通过 · R2

**[FM 03.03 表单与详情](plans/admin.md#adm-fm-01)**

- [x] ADM-FM.01 分区布局与全屏 · P0 · 功能通过 · R2
- [x] ADM-FM.02 条件显隐 · P0 · 功能通过 · R2
- [x] ADM-FM.03 固定隐藏值保护 · P0 · 功能通过 · R2
- [x] ADM-FM.04 联动选项 · P0 · 功能通过 · R2
- [x] ADM-FM.05 分步错误定位 · P0 · 功能通过 · R2
- [x] ADM-FM.06 中文输入法 · P0 · 功能通过 · R2
- [x] ADM-FM.07 详情分区 · P0 · 功能通过 · R2
- [x] ADM-FM.08 详情关联区块 · P0 · 功能通过 · R2
- [x] ADM-FM.09 编辑摘要 · P0 · 功能通过 · R2

**[GR 04.01 列表查询](plans/admin.md#adm-gr-01)**

- [x] ADM-GR.01 逐列条件组合 · P0 · 功能通过 · R2
- [x] ADM-GR.02 宽度保存 · P0 · 功能通过 · R2
- [x] ADM-GR.03 可排序列与分页 · P0 · 功能通过 · R2
- [x] ADM-GR.04 独立列检索 · P0 · 功能通过 · R2
- [x] ADM-GR.05 跨页选择 · P0 · 功能通过 · R2
- [x] ADM-GR.06 行内修改 · P0 · 功能通过 · R2
- [x] ADM-GR.07 缩略图 · P0 · 功能通过 · R2
- [x] ADM-GR.08 软删恢复及彻底删除 · P0 · 功能通过 · R2
- [x] ADM-GR.09 快速创建与局部刷新 · P0 · 功能通过 · R2

**[RL 04.02 关联](plans/admin.md#adm-rl-01)**

- [x] ADM-RL.01 单选关联 · P0 · 功能通过 · R2
- [x] ADM-RL.02 多对多写入 · P0 · 功能通过 · R2
- [x] ADM-RL.03 主子表整单写入 · P0 · 功能通过 · R2
- [x] ADM-RL.04 子项数量与删除保护 · P0 · 功能通过 · R2
- [x] ADM-RL.05 子行拖动排序 · P0 · 功能通过 · R2
- [x] ADM-RL.06 子表错误聚焦 · P0 · 功能通过 · R2
- [x] ADM-RL.07 子项详情 · P0 · 功能通过 · R2
- [x] ADM-RL.08 跨模块选择 · P0 · 功能通过 · R2
- [x] ADM-RL.09 关联筛选 · P0 · 功能通过 · R2
- [x] ADM-RL.10 树形防环 · P0 · 功能通过 · R2
- [x] ADM-RL.11 乐观并发冲突 · P0 · 功能通过 · R2
- [x] ADM-RL.12 多态关联 · P0 · 功能通过 · R2
- [x] ADM-RL.13 嵌套关系管理 · P0 · 功能通过 · R2

**[AC 04.03 业务动作](plans/admin.md#adm-ac-01)**

- [x] ADM-AC.01 动作可用条件 · P0 · 功能通过 · R2
- [x] ADM-AC.02 位置与确认 · P0 · 功能通过 · R2
- [x] ADM-AC.03 参数校验 · P0 · 功能通过 · R2
- [x] ADM-AC.04 编辑动作补丁 · P0 · 功能通过 · R2
- [x] ADM-AC.05 批量回滚 · P0 · 功能通过 · R2
- [x] ADM-AC.06 后台动作回执 · P0 · 功能通过 · R2
- [x] ADM-AC.07 动作生命周期 · P0 · 功能通过 · R2
- [x] ADM-AC.08 跨页面跳转 · P0 · 功能通过 · R2

**[GN 05.01 资源生成](plans/admin.md#adm-gn-01)**

- [x] ADM-GN.01 模型生成和敏感列 · P0 · 功能通过 · R2
- [x] ADM-GN.02 非标准键 · P0 · 功能通过 · R2
- [x] ADM-GN.03 生成预览 · P0 · 功能通过 · R2
- [x] ADM-GN.04 可搜索字段 · P0 · 功能通过 · R2
- [x] ADM-GN.05 宿主定制保护 · P0 · 功能通过 · R2

**[EX 05.02 组件生成](plans/admin.md#adm-ex-01)**

- [x] ADM-EX.01 页面生成 · P0 · 功能通过 · R2
- [x] ADM-EX.02 区块生成 · P0 · 功能通过 · R2
- [x] ADM-EX.03 动作生成 · P0 · 功能通过 · R2
- [x] ADM-EX.04 第三方资源生成保护 · P0 · 功能通过 · R2

**[HK 09.01 生命周期](plans/admin.md#adm-hk-01)**

- [x] ADM-HK.01 资源生命周期与中止 · P0 · 功能通过 · R2
- [x] ADM-HK.02 五处资源插槽 · P0 · 功能通过 · R2
- [x] ADM-HK.03 面板分组与工作台扩展 · P0 · 功能通过 · R2
- [x] ADM-HK.04 扩展覆盖顺序 · P0 · 功能通过 · R2
- [x] ADM-HK.05 自定义页面组件 · P0 · 功能通过 · R2
- [x] ADM-HK.06 主题和翻译覆盖 · P0 · 功能通过 · R2
- [x] ADM-HK.07 提交后副作用失败 · P0 · 功能通过 · R2

**[API1 API.01 资源协议](plans/admin.md#adm-api1-01)**

- [x] ADM-API1.01 免Schema双端互读 · P0 · 功能通过 · R2
- [x] ADM-API1.02 字段读写白名单 · P0 · 功能通过 · R2
- [x] ADM-API1.03 列表查询与错误契约 · P0 · 功能通过 · R2
- [x] ADM-API1.04 版本冲突 · P0 · 功能通过 · R2

**[API2 API.02 认证协议](plans/admin.md#adm-api2-01)**

- [x] ADM-API2.01 同源会话 · P1 · 功能通过 · R6
- [x] ADM-API2.02 跨子域可信来源 · P1 · 功能通过 · R6
- [x] ADM-API2.03 令牌资源隔离 · P1 · 功能通过 · R6
- [x] ADM-API2.04 令牌过期撤销 · P1 · 功能通过 · R6
- [x] ADM-API2.05 完整和纯API共用授权 · P1 · 功能通过 · R6

**[API3 API.03 管理客户端](plans/admin.md#adm-api3-01)**

- [x] ADM-API3.01 成员目录 · P1 · 功能通过 · R6
- [x] ADM-API3.02 角色与授权目录 · P1 · 功能通过 · R6
- [x] ADM-API3.03 组织任职 · P1 · 功能通过 · R6
- [x] ADM-API3.04 导航目录 · P1 · 功能通过 · R6
- [x] ADM-API3.05 媒体操作 · P1 · 功能通过 · R6
- [x] ADM-API3.06 字典读写 · P1 · 功能通过 · R6
- [x] ADM-API3.07 站点设置 · P1 · 功能通过 · R6
- [x] ADM-API3.08 消息中心 · P1 · 功能通过 · R6
- [x] ADM-API3.09 日志与监控 · P1 · 功能通过 · R6

**[API4 API.04 业务客户端](plans/admin.md#adm-api4-01)**

- [x] ADM-API4.01 单行动作 · P0 · 功能通过 · R2
- [x] ADM-API4.02 批量删除 · P0 · 功能通过 · R2
- [x] ADM-API4.03 拒审错误结构 · P0 · 功能通过 · R2
- [x] ADM-API4.04 资源链接与撤权 · P0 · 功能通过 · R2
- [x] ADM-API4.05 关联编辑与子表 · P0 · 功能通过 · R2

**[API5 API.05 接口生成](plans/admin.md#adm-api5-01)**

- [x] ADM-API5.01 会话类型生成 · P1 · 功能通过 · R6
- [x] ADM-API5.02 批次与失败任务 · P1 · 功能通过 · R6
- [x] ADM-API5.03 Cookie与令牌分离 · P1 · 功能通过 · R6
- [x] ADM-API5.04 规范变更比对 · P1 · 功能通过 · R6
- [x] ADM-API5.05 独立前端完整联调 · P1 · 功能通过 · R6

**[API6 API.06 前台边界](plans/admin.md#adm-api6-01)**

- [x] ADM-API6.01 公开与管理端字段隔离 · P0 · 功能通过 · R2
- [x] ADM-API6.02 独立限流和接口版本 · P0 · 功能通过 · R2
- [x] ADM-API6.03 公开路由开关组合 · P0 · 功能通过 · R2

**[MODULE 09.01 模块集成](plans/admin.md#adm-module-01)**

- [x] ADM-MODULE.01 目录约定与Provider · P0 · 功能通过 · R1
- [x] ADM-MODULE.02 模块独立和组合 · P0 · 功能通过 · R1
- [x] ADM-MODULE.03 跨模块接口冲突 · P0 · 功能通过 · R1
- [x] ADM-MODULE.04 多语言资源 · P0 · 功能通过 · R1
- [x] ADM-MODULE.05 第三方范围与规范化钩子 · P0 · 功能通过 · R1
- [x] ADM-MODULE.06 跨模块事件及缺依赖保护 · P0 · 功能通过 · R1

**[L01 01.02 · 登录验证](plans/admin.md#adm-l01-01)**

- [x] ADM-L01.01 密码与限流 · P1 · 功能通过 · R3
- [x] ADM-L01.02 短信验证码 · P1 · 功能通过 · R3
- [x] ADM-L01.03 邮箱验证码 · P1 · 功能通过 · R3
- [x] ADM-L01.04 登录方式组合与单选隐藏 · P1 · 功能通过 · R3
- [x] ADM-L01.05 宿主第三方登录 · P1 · 功能通过 · R3
- [x] ADM-L01.06 通行密钥与二次挑战隔离 · P1 · 功能通过 · R3
- [x] ADM-L01.07 忘记密码与图形验证 · P1 · 功能通过 · R3
- [x] ADM-L01.08 会话轮换与异常提醒 · P1 · 功能通过 · R3
- [x] ADM-L01.09 获准深链回跳 · P1 · 功能通过 · R3

**[L02 01.02 · 失效与拒绝](plans/admin.md#adm-l02-01)**

- [x] ADM-L02.01 会话失效后重新登录 · P1 · 功能通过 · R3
- [x] ADM-L02.02 禁止访问后切换账号 · P1 · 功能通过 · R3
- [x] ADM-L02.03 撤权清标签且不重放写入 · P1 · 功能通过 · R3

**[L03 01.03 · 异常恢复](plans/admin.md#adm-l03-01)**

- [x] ADM-L03.01 404与安全返回 · P1 · 功能通过 · R3
- [x] ADM-L03.02 故障编号及堆栈隐藏 · P1 · 功能通过 · R3
- [x] ADM-L03.03 断网后局部重试 · P1 · 功能通过 · R3

**[W01 07.01 · 控制台](plans/admin.md#adm-w01-01)**

- [x] ADM-W01.01 本人指标与团队范围 · P1 · 功能通过 · R5
- [x] ADM-W01.02 欢迎区快捷入口 · P1 · 功能通过 · R5
- [x] ADM-W01.03 任务办理和标读下钻 · P1 · 功能通过 · R5
- [x] ADM-W01.04 组件独立重试 · P1 · 功能通过 · R5
- [x] ADM-W01.05 新站引导 · P1 · 功能通过 · R5

**[W02 07.01 · 数据概览](plans/admin.md#adm-w02-01)**

- [x] ADM-W02.01 日期与组织筛选 · P1 · 功能通过 · R5
- [x] ADM-W02.02 图形比较与明细条件 · P1 · 功能通过 · R5
- [x] ADM-W02.03 更新时间及时区 · P1 · 功能通过 · R5
- [x] ADM-W02.04 空数据与重置 · P1 · 功能通过 · R5

**[P01 06.04 · 个人资料](plans/admin.md#adm-p01-01)**

- [x] ADM-P01.01 头像裁剪 · P1 · 功能通过 · R3
- [x] ADM-P01.02 资料保存与宿主只读 · P1 · 功能通过 · R3
- [x] ADM-P01.03 修改标识后重新验证 · P1 · 功能通过 · R3

**[P02 06.04 · 修改密码](plans/admin.md#adm-p02-01)**

- [x] ADM-P02.01 校验当前密码与更新 · P1 · 功能通过 · R3
- [x] ADM-P02.02 保留本会话退出其他设备 · P1 · 功能通过 · R3

**[P03 06.04 · 设备与安全](plans/admin.md#adm-p03-01)**

- [x] ADM-P03.01 本人设备逐台撤销 · P1 · 功能通过 · R3
- [x] ADM-P03.02 二次验证启停 · P1 · 功能通过 · R3
- [x] ADM-P03.03 恢复码轮换 · P1 · 功能通过 · R3

**[P04 07.02 · 个人待办](plans/admin.md#adm-p04-01)**

- [x] ADM-P04.01 个人事项创建与预览 · P1 · 功能通过 · R3
- [x] ADM-P04.02 编辑清空及删除 · P1 · 功能通过 · R3
- [x] ADM-P04.03 完成与重开 · P1 · 功能通过 · R3
- [x] ADM-P04.04 优先级与状态筛选 · P1 · 功能通过 · R3
- [x] ADM-P04.05 私人和派发隔离 · P1 · 功能通过 · R3

**[P05 06.04 · 本人最近操作](plans/admin.md#adm-p05-01)**

- [x] ADM-P05.01 本人活动查询 · P1 · 功能通过 · R3
- [x] ADM-P05.02 详情和来源跳转 · P1 · 功能通过 · R3

**[P06 01.03 · 界面偏好](plans/admin.md#adm-p06-01)**

- [x] ADM-P06.01 外观按账号保存 · P1 · 功能通过 · R3
- [x] ADM-P06.02 即时预览与恢复 · P1 · 功能通过 · R3
- [x] ADM-P06.03 导航和表格偏好 · P1 · 功能通过 · R3

**[P07 07.02 · 个人收件箱](plans/admin.md#adm-p07-01)**

- [x] ADM-P07.01 个人消息筛选 · P1 · 功能通过 · R5
- [x] ADM-P07.02 标读与未读切换 · P1 · 功能通过 · R5
- [x] ADM-P07.03 批量标读 · P1 · 功能通过 · R5
- [x] ADM-P07.04 业务跳转二次鉴权 · P1 · 功能通过 · R5
- [x] ADM-P07.05 断线补齐 · P1 · 功能通过 · R5

**[U01 02.01 · 用户管理](plans/admin.md#adm-u01-01)**

- [x] ADM-U01.01 建号初始授权 · P1 · 功能通过 · R3
- [x] ADM-U01.02 详情和标识维护 · P1 · 功能通过 · R3
- [x] ADM-U01.03 组织树与多条件查询 · P1 · 功能通过 · R3
- [x] ADM-U01.04 重置密码 · P1 · 功能通过 · R3
- [x] ADM-U01.05 设备与强退 · P1 · 功能通过 · R3
- [x] ADM-U01.06 跨页启禁 · P1 · 功能通过 · R3
- [x] ADM-U01.07 授权导出 · P1 · 功能通过 · R3
- [x] ADM-U01.08 撤销后台身份保留内容 · P1 · 功能通过 · R3
- [x] ADM-U01.09 本人及末位管理员保护 · P1 · 功能通过 · R3

**[U02 02.01 · 用户分组](plans/admin.md#adm-u02-01)**

- [x] ADM-U02.01 分组维护 · P1 · 功能通过 · R3
- [x] ADM-U02.02 批量移入移出 · P1 · 功能通过 · R3
- [x] ADM-U02.03 在用组删除保护 · P1 · 功能通过 · R3

**[U03 02.02 · 角色管理](plans/admin.md#adm-u03-01)**

- [x] ADM-U03.01 角色增改删 · P1 · 功能通过 · R3
- [x] ADM-U03.02 复制及防越级委派 · P1 · 功能通过 · R3
- [x] ADM-U03.03 成员分页与禁止自授 · P1 · 功能通过 · R3
- [x] ADM-U03.04 授权成员分配 · P1 · 功能通过 · R3
- [x] ADM-U03.05 内置和被引用保护 · P1 · 功能通过 · R3

**[U04 02.02 · 权限管理](plans/admin.md#adm-u04-01)**

- [x] ADM-U04.01 代码能力同步 · P1 · 功能通过 · R3
- [x] ADM-U04.02 权限矩阵与差异预览 · P1 · 功能通过 · R3
- [x] ADM-U04.03 保存并在旧会话撤权 · P1 · 功能通过 · R3

**[U05 02.03 · 菜单管理](plans/admin.md#adm-u05-01)**

- [x] ADM-U05.01 菜单同步与维护 · P1 · 功能通过 · R3
- [x] ADM-U05.02 目录防环与权限 · P1 · 功能通过 · R3
- [x] ADM-U05.03 菜单拖动排序 · P1 · 功能通过 · R3
- [x] ADM-U05.04 多语预览与安全外链 · P1 · 功能通过 · R3
- [x] ADM-U05.05 显隐不改变授权 · P1 · 功能通过 · R3

**[U06 08.01 · 数据权限](plans/admin.md#adm-u06-01)**

- [x] ADM-U06.01 全部与本人 · P1 · 功能通过 · R3
- [x] ADM-U06.02 部门与下级 · P1 · 功能通过 · R3
- [x] ADM-U06.03 指定部门 · P1 · 功能通过 · R3
- [x] ADM-U06.04 自定义业务范围 · P1 · 功能通过 · R3
- [x] ADM-U06.05 用户范围预览 · P1 · 功能通过 · R3
- [x] ADM-U06.06 调岗后旧链接收权 · P1 · 功能通过 · R3

**[U07 08.01 · 组织管理](plans/admin.md#adm-u07-01)**

- [x] ADM-U07.01 默认组织初始化 · P1 · 功能通过 · R3
- [x] ADM-U07.02 多组织切换与任职隔离 · P1 · 功能通过 · R3
- [x] ADM-U07.03 维护及下级删除保护 · P1 · 功能通过 · R3
- [x] ADM-U07.04 展开与就地新增 · P1 · 功能通过 · R3

**[U08 08.01 · 部门管理](plans/admin.md#adm-u08-01)**

- [x] ADM-U08.01 子部门和同名保护 · P1 · 功能通过 · R3
- [x] ADM-U08.02 移动防环与跨组织检查 · P1 · 功能通过 · R3
- [x] ADM-U08.03 排序停用与删除 · P1 · 功能通过 · R3

**[U09 08.01 · 岗位管理](plans/admin.md#adm-u09-01)**

- [x] ADM-U09.01 岗位维护与跨部门同名 · P1 · 功能通过 · R3
- [x] ADM-U09.02 任职查询及角色隔离 · P1 · 功能通过 · R3

**[U10 08.01 · 成员任职](plans/admin.md#adm-u10-01)**

- [x] ADM-U10.01 任职联动防错配 · P1 · 功能通过 · R3
- [x] ADM-U10.02 分配主职与兼任 · P1 · 功能通过 · R3
- [x] ADM-U10.03 原子调岗 · P1 · 功能通过 · R3
- [x] ADM-U10.04 解除及禁止提权 · P1 · 功能通过 · R3

**[S01 06.01 · 网站设置](plans/admin.md#adm-s01-01)**

- [x] ADM-S01.01 网站信息及地区备案 · P1 · 功能通过 · R5
- [x] ADM-S01.02 Logo图标与搜索元信息 · P1 · 功能通过 · R5
- [x] ADM-S01.03 恢复默认和公开投影 · P1 · 功能通过 · R5

**[S02 06.01 · 后台外观](plans/admin.md#adm-s02-01)**

- [x] ADM-S02.01 品牌预览与发布 · P1 · 功能通过 · R5
- [x] ADM-S02.02 还原及个人覆盖 · P1 · 功能通过 · R5
- [x] ADM-S02.03 登录与暗色对比 · P1 · 功能通过 · R5

**[S03 06.01 · 注册与安全](plans/admin.md#adm-s03-01)**

- [x] ADM-S03.01 注册和登录标识组合 · P1 · 功能通过 · R5
- [x] ADM-S03.02 密码长度边界 · P1 · 功能通过 · R5
- [x] ADM-S03.03 最后登录方式保护 · P1 · 功能通过 · R5
- [x] ADM-S03.04 维护预览与安全退出 · P1 · 功能通过 · R5

**[S04 06.01 · 上传与存储](plans/admin.md#adm-s04-01)**

- [x] ADM-S04.01 本地盘读写检测 · P1 · 功能通过 · R5
- [x] ADM-S04.02 S3配置与凭据遮罩 · P1 · 功能通过 · R5
- [x] ADM-S04.03 切盘失败保留历史读取 · P1 · 功能通过 · R5

**[S05 06.01 · 邮件与短信](plans/admin.md#adm-s05-01)**

- [x] ADM-S05.01 邮件试发与限流 · P1 · 功能通过 · R5
- [x] ADM-S05.02 短信试发与限流 · P1 · 功能通过 · R5
- [x] ADM-S05.03 渠道启停和密钥保护 · P1 · 功能通过 · R5

**[S06 06.01 · 参数配置](plans/admin.md#adm-s06-01)**

- [x] ADM-S06.01 分组键类型限制 · P1 · 功能通过 · R5
- [x] ADM-S06.02 保存冲突 · P1 · 功能通过 · R5
- [x] ADM-S06.03 差异与重置 · P1 · 功能通过 · R5

**[S07 08.02 · 字典类型](plans/admin.md#adm-s07-01)**

- [x] ADM-S07.01 类型维护 · P1 · 功能通过 · R5
- [x] ADM-S07.02 唯一键冲突 · P1 · 功能通过 · R5
- [x] ADM-S07.03 引用保护 · P1 · 功能通过 · R5
- [x] ADM-S07.04 缓存刷新 · P1 · 功能通过 · R5

**[S08 08.02 · 字典项目](plans/admin.md#adm-s08-01)**

- [x] ADM-S08.01 条目维护与启停 · P1 · 功能通过 · R5
- [x] ADM-S08.02 字典条目拖动排序 · P1 · 功能通过 · R5
- [x] ADM-S08.03 历史值与表单禁选 · P1 · 功能通过 · R5

**[S09 06.02 · 媒体库](plans/admin.md#adm-s09-01)**

- [x] ADM-S09.01 文件夹与移动 · P1 · 功能通过 · R5
- [x] ADM-S09.02 搜索与单多选 · P1 · 功能通过 · R5
- [x] ADM-S09.03 拖放批传 · P1 · 功能通过 · R5
- [x] ADM-S09.04 预览缩略与裁剪 · P1 · 功能通过 · R5
- [x] ADM-S09.05 授权下载及临时链接 · P1 · 功能通过 · R5
- [x] ADM-S09.06 引用保护与批量删除 · P1 · 功能通过 · R5

**[S10 07.02 · 系统公告](plans/admin.md#adm-s10-01)**

- [x] ADM-S10.01 公告草稿与受众预览 · P1 · 功能通过 · R5
- [x] ADM-S10.02 定向发布 · P1 · 功能通过 · R5
- [x] ADM-S10.03 撤回及保留历史 · P1 · 功能通过 · R5

**[S11 07.02 · 消息模板](plans/admin.md#adm-s11-01)**

- [x] ADM-S11.01 多语言模板维护 · P1 · 功能通过 · R5
- [x] ADM-S11.02 声明变量预览 · P1 · 功能通过 · R5
- [x] ADM-S11.03 渠道试发 · P1 · 功能通过 · R5
- [x] ADM-S11.04 模板版本发布 · P1 · 功能通过 · R5

**[S12 07.02 · 发送消息](plans/admin.md#adm-s12-01)**

- [x] ADM-S12.01 受众去重与空集拒绝 · P1 · 功能通过 · R5
- [x] ADM-S12.02 确认发送与去重 · P1 · 功能通过 · R5
- [x] ADM-S12.03 计划取消 · P1 · 功能通过 · R5

**[S13 07.02 · 发送记录](plans/admin.md#adm-s13-01)**

- [x] ADM-S13.01 投递明细与脱敏 · P1 · 功能通过 · R5
- [x] ADM-S13.02 仅重试失败项 · P1 · 功能通过 · R5

**[S14 07.02 · 团队待办](plans/admin.md#adm-s14-01)**

- [x] ADM-S14.01 团队任务派发 · P1 · 功能通过 · R5
- [x] ADM-S14.02 改派催办 · P1 · 功能通过 · R5
- [x] ADM-S14.03 撤销和查看结果 · P1 · 功能通过 · R5

**[S15 07.03 · 导入导出任务](plans/admin.md#adm-s15-01)**

- [x] ADM-S15.01 模板下载 · P1 · 功能通过 · R5
- [x] ADM-S15.02 CSV与工作簿预检 · P1 · 功能通过 · R5
- [x] ADM-S15.03 同步事务导入 · P1 · 功能通过 · R5
- [x] ADM-S15.04 同步筛选导出 · P1 · 功能通过 · R5
- [x] ADM-S15.05 错误清单与撤权 · P1 · 功能通过 · R5
- [x] ADM-S15.06 后台导入与权限复核 · P1 · 功能通过 · R5
- [x] ADM-S15.07 个人记录和取消 · P1 · 功能通过 · R5
- [x] ADM-S15.08 保留文件重试及过期 · P1 · 功能通过 · R5
- [x] ADM-S15.09 重复投递保护 · P1 · 功能通过 · R5
- [x] ADM-S15.10 数据库队列中断后恢复 · P1 · 功能通过 · R5
- [x] ADM-S15.11 后台导出 · P1 · 功能通过 · R5
- [x] ADM-S15.12 结果下载与撤权 · P1 · 功能通过 · R5
- [x] ADM-S15.13 全局记录筛选 · P1 · 功能通过 · R5

**[J01 06.03 · 登录日志](plans/admin.md#adm-j01-01)**

- [x] ADM-J01.01 后台登录记录 · P1 · 功能通过 · R5
- [x] ADM-J01.02 宿主登录脱敏 · P1 · 功能通过 · R5
- [x] ADM-J01.03 会话关联 · P1 · 功能通过 · R5

**[J02 06.03 · 操作日志](plans/admin.md#adm-j02-01)**

- [x] ADM-J02.01 写入结果与目标 · P1 · 功能通过 · R5
- [x] ADM-J02.02 脱敏差异 · P1 · 功能通过 · R5
- [x] ADM-J02.03 授权导出及保留周期 · P1 · 功能通过 · R5

**[J03 06.03 · 安全事件](plans/admin.md#adm-j03-01)**

- [x] ADM-J03.01 风险事件关联 · P1 · 功能通过 · R5
- [x] ADM-J03.02 确认与追加处置 · P1 · 功能通过 · R5

**[J04 06.03 · 异常日志](plans/admin.md#adm-j04-01)**

- [x] ADM-J04.01 异常聚合与脱敏 · P1 · 功能通过 · R5
- [x] ADM-J04.02 独立堆栈权限及处理标记 · P1 · 功能通过 · R5

**[M01 09.02 · 在线用户](plans/admin.md#adm-m01-01)**

- [x] ADM-M01.01 在线账号与设备 · P1 · 功能通过 · R6
- [x] ADM-M01.02 单台及全部强退 · P1 · 功能通过 · R6

**[M02 09.02 · 队列监控](plans/admin.md#adm-m02-01)**

- [x] ADM-M02.01 心跳与空积压区分 · P1 · 功能通过 · R6
- [x] ADM-M02.02 按队列查看失败和批次 · P1 · 功能通过 · R6

**[M03 09.02 · 失败任务](plans/admin.md#adm-m03-01)**

- [x] ADM-M03.01 失败项查询 · P1 · 功能通过 · R6
- [x] ADM-M03.02 重试与重复保护 · P1 · 功能通过 · R6
- [x] ADM-M03.03 删除与缺失反馈 · P1 · 功能通过 · R6
- [x] ADM-M03.04 操作审计 · P1 · 功能通过 · R6

**[M04 09.02 · 批次管理](plans/admin.md#adm-m04-01)**

- [x] ADM-M04.01 批次游标和进度 · P1 · 功能通过 · R6
- [x] ADM-M04.02 取消与重试 · P1 · 功能通过 · R6
- [x] ADM-M04.03 关联导入记录 · P1 · 功能通过 · R6

**[M05 09.02 · 定时任务](plans/admin.md#adm-m05-01)**

- [x] ADM-M05.01 调度历史 · P1 · 功能通过 · R6
- [x] ADM-M05.02 白名单互斥触发 · P1 · 功能通过 · R6

**[M06 09.02 · 缓存状态](plans/admin.md#adm-m06-01)**

- [x] ADM-M06.01 缓存检测与缺指标 · P1 · 功能通过 · R6
- [x] ADM-M06.02 登记范围失效 · P1 · 功能通过 · R6

**[M07 09.02 · 系统信息](plans/admin.md#adm-m07-01)**

- [x] ADM-M07.01 版本及环境诊断 · P1 · 功能通过 · R6
- [x] ADM-M07.02 脱敏复制 · P1 · 功能通过 · R6

**[M08 09.02 · 服务状态](plans/admin.md#adm-m08-01)**

- [x] ADM-M08.01 服务连通与离线 · P1 · 功能通过 · R6
- [x] ADM-M08.02 扩展授权跳转 · P1 · 功能通过 · R6

**[T01 05.01 · CRUD 生成器](plans/admin.md#adm-t01-01)**

- [x] ADM-T01.01 本地受权预览 · P1 · 功能通过 · R6
- [x] ADM-T01.02 CLI复制与下载 · P1 · 功能通过 · R6
- [x] ADM-T01.03 生产禁止在线写源码 · P1 · 功能通过 · R6

**[T02 09.02 · 数据表结构](plans/admin.md#adm-t02-01)**

- [x] ADM-T02.01 白名单结构浏览 · P1 · 功能通过 · R6
- [x] ADM-T02.02 生成器带入 · P1 · 功能通过 · R6

**[T03 09.02 · 路由查看](plans/admin.md#adm-t03-01)**

- [x] ADM-T03.01 路由查询与过滤 · P1 · 功能通过 · R6
- [x] ADM-T03.02 复制与接口跳转 · P1 · 功能通过 · R6

**[T04 05.02 · 接口文档](plans/admin.md#adm-t04-01)**

- [x] ADM-T04.01 仅导出启用契约 · P1 · 功能通过 · R6
- [x] ADM-T04.02 页面查看与下载 · P1 · 功能通过 · R6

**[T05 09.02 · 接口调试](plans/admin.md#adm-t05-01)**

- [x] ADM-T05.01 请求校验与脱敏复制 · P1 · 功能通过 · R6
- [x] ADM-T05.02 写调试生产限制 · P1 · 功能通过 · R6

**[T06 09.03 · 扩展清单](plans/admin.md#adm-t06-01)**

- [x] ADM-T06.01 扩展清单 · P1 · 功能通过 · R6
- [x] ADM-T06.02 配置检测和安装说明 · P1 · 功能通过 · R6

**[T07 09.03 · 功能开关](plans/admin.md#adm-t07-01)**

- [x] ADM-T07.01 登记开关预览 · P1 · 功能通过 · R6
- [x] ADM-T07.02 切换恢复与审计 · P1 · 功能通过 · R6

**[09.03 T06 · 官方能力接入](plans/admin.md#adm-adapter-01)**

- [x] ADM-ADAPTER.01 fortify 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.02 passkeys 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.03 socialite 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.04 oidc 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.05 sanctum 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.06 passport 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.07 dynamodb 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.08 s3 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.09 image 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.10 avif 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.11 settings 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.12 pennant 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.13 localization-database 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.14 translate 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.15 sms 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.16 ses 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.17 sesv2 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.18 reverb 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.19 chat 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.20 sqs 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.21 horizon 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.22 redis 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.23 search 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.24 scout 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.25 activitylog 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.26 pail 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.27 pulse 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.28 telescope 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.29 opentelemetry 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.30 new-relic 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.31 ai 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.32 ai-gateway 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.33 bedrock 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.34 content-moderation 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.35 webhook-client 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.36 webhook-server 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.37 pay 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.38 cashier 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.39 web3 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.40 evm-wallet-vanity 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.41 grpc 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.42 inertia 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.43 minijinja 后台接入 · P1 · 功能通过 · R6
- [x] ADM-ADAPTER.44 tinker 后台接入 · P1 · 功能通过 · R6

### 横向与发布联验

- [ ] R7-10.01 同一候选版本在 SQLite、MySQL、PostgreSQL 及三平台跑空站、纯 API、完整安装、重装、独立制品和定制保护，核对版本锁和迁移账本。`968058847` 的原生 Windows x64 完整首装和原位重装已在 MySQL 与 Redis 上复验，定制及版本锁保持一致。两套 Windows ZIP 与两套 Linux 镜像通过各自后端、实际迁移及恢复。剩余平台与组合按发布矩阵。 [同候选首装与重装](audits/00-03/init-full.md#rel-v01-968058847-windows-install-reinstall) · [当前完整 Windows ZIP](audits/extension-release-licenses.md#rel-v01-968058847-windows-full-zip) · [当前 Linux 完整制品](audits/08-04/docker.md#rel-v01-968058847-linux-full)
- [ ] R7-10.02 待验。按 66 个页面和六组空站操作复验桌面、窄屏、键盘、暗色、多语言、跨进程撤权、异常、审计、性能及安全。此前现场验收未通过。 [同一候选的 macOS 66 页逐项账本](audits/admin-r7-pages.md)记录入口、操作、授权、拒绝与证据。实体设备和用户现场仍待验。 [六组空站](audits/admin.md#r7-site-workflows)和[跨浏览器及登录语言](audits/admin.md#r7-candidate-recheck)已复验。
- [x] R7-10.03 本机联验通过。已有双作者、编辑、访客和多版主流程及 ADMIN-00 的 13 个用户故事。Windows 三库通过双端、公开聚合、停用与恢复复验。最终候选完整装配按 R7-10.01。[三库证据](audits/admin-r7-pages.md#r7-windows-module-consumers)

原型 ADMIN-00 来源沿用原编号。原型通过只指当时的验收，候选版独立复跑。

00.01 → MODULE、HK。00.02 → MODULE。00.03 → BOOT。00.04 → FD、AC。00.05 → GR、API1。00.06 → API2、B01、B02。00.07 → UI。00.08 → FM、B01。00.09 → API1。00.10 → BOOT。00.11 → BOOT、R7-10.01。

- [x] R7-STORY-01 通过。默认应用依赖树无后台专属依赖（00.03）。 [实测](audits/admin.md#r7-macos)。
- [x] R7-STORY-02 通过。启用后真实 HTTP 可访问后台（00.02）。 [实测](audits/admin.md#r7-macos)。
- [x] R7-STORY-03 通过。纯 API 既不编入前端资产也不注册页面（00.03）。 [实测](audits/admin.md#r7-macos)。
- [x] R7-STORY-04 通过。管理员登录、退出，旧会话被拒绝（00.06）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-05 通过。创建、查看、编辑、删除文章并核对持久化（00.05、08）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-06 通过。搜索、筛选、排序、分页及授权后总数一致（00.05）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-07 通过。校验失败返回字段错误并保留正文（00.05、08）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-08 通过。作者不能修改他人草稿（00.06）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-09 通过。编辑通过独立动作审核发布（00.04、08）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-10 通过。撤权后旧页面和已登录客户端均不能继续执行（00.06）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-11 通过。官方后台和独立客户端互读修改结果（00.09）。 [实测](audits/admin.md#r7-workflows)。
- [x] R7-STORY-12 通过。无 Node 宿主可使用预构建后台（00.10）。 [实测](audits/admin.md#r7-macos)。
- [x] R7-STORY-13 通过。独立制品搬迁后可启动、登录和访问深层页面（00.10、11）。 [实测](audits/admin.md#r7-macos)。

- [x] R7-SITE-01 本机联验通过。开站与个人工作（L、W、P）。重登后设置和正文可读，工作台数字随操作更新，另一账号读不到私人数据。 [实测](audits/admin.md#r7-site-workflows)。
- [x] R7-SITE-02 本机联验通过。团队管理（U01～U10）。前台分组不授予后台身份。受限成员的列表、详情、导出及旧会话均遵守最新权限。 [实测](audits/admin.md#r7-site-workflows)。
- [x] R7-SITE-03 本机联验通过。设置与媒体（S01～S09）。重启后仍生效。旧表单不能覆盖新值，引用中文件不能被静默删除。 [实测](audits/admin.md#r7-site-workflows)。
- [x] R7-SITE-04 本机联验通过。通知与任务（S10～S15）。无第三方账号也能站内送达。非接收者不可见，重试不重复发送，失败行可定位。 [实测](audits/admin.md#r7-site-workflows)。
- [x] R7-SITE-05 本机联验通过。审计与运维（J、M）。可从请求或任务编号查到处理人和结果。区分服务未配置、故障和零数据，基础操作无需外部控制台。 [实测](audits/admin.md#r7-site-workflows)。
- [x] R7-SITE-06 本机联验通过。开发与接入（T、A）。同一账号两端读写一致。纯 API 不编入 UI，常规操作无需额外编写 CRUD。 [实测](audits/admin.md#r7-site-workflows)。

### Blog 独立子项

[计划与操作标准](plans/blog.md#items) · [证据](audits/blog.md#items)

**[BLOG-01 B01 · 文章管理](plans/blog.md#blog-01-01)**

- [x] BLOG-01.01 草稿版本竞争 · P1 · 功能通过 · R4
- [x] BLOG-01.02 跨作者草稿隔离 · P1 · 功能通过 · R4
- [x] BLOG-01.03 预览草稿 · P1 · 功能通过 · R4
- [x] BLOG-01.04 作者归属 · P1 · 功能通过 · R4
- [x] BLOG-01.05 关联分类与标签快照 · P1 · 功能通过 · R4
- [x] BLOG-01.06 批量移类 · P1 · 功能通过 · R4
- [x] BLOG-01.07 送审 · P1 · 功能通过 · R4

**[BLOG-01 B02 · 审核中心](plans/blog.md#blog-01-08)**

- [x] BLOG-01.08 审核拒绝与原因 · P1 · 功能通过 · R4
- [x] BLOG-01.09 修改重提 · P1 · 功能通过 · R4
- [x] BLOG-01.10 即时发布与撤稿 · P1 · 功能通过 · R4
- [x] BLOG-01.11 跨作者批审及重试 · P1 · 功能通过 · R4
- [x] BLOG-01.12 审核站内信 · P1 · 功能通过 · R4

**[BLOG-01 B04 · 分类管理](plans/blog.md#blog-01-13)**

- [x] BLOG-01.13 分类树维护 · P1 · 功能通过 · R4
- [x] BLOG-01.14 多级路径与搜索 · P1 · 功能通过 · R4
- [x] BLOG-01.15 搜索保留祖先 · P1 · 功能通过 · R4
- [x] BLOG-01.16 移动与防环 · P1 · 功能通过 · R4
- [x] BLOG-01.17 非叶与被引用保护 · P1 · 功能通过 · R4

**[BLOG-01 B05 · 标签管理](plans/blog.md#blog-01-18)**

- [x] BLOG-01.18 标签维护与引用 · P1 · 功能通过 · R4
- [x] BLOG-01.19 合并去重与回滚 · P1 · 功能通过 · R4

**[BLOG-01 前台](plans/blog.md#blog-01-20)**

- [x] BLOG-01.20 公开列表和详情 · P1 · 功能通过 · R4
- [x] BLOG-01.21 独立网页阅读 · P1 · 功能通过 · R4
- [x] BLOG-01.22 公开版本隔离 · P1 · 功能通过 · R4
- [x] BLOG-01.23 撤稿清搜索与缓存 · P1 · 功能通过 · R4

**[BLOG-02 B01 · 文章管理](plans/blog.md#blog-02-01)**

- [x] BLOG-02.01 图片封面及权限 · P1 · 功能通过 · R4
- [x] BLOG-02.02 附件下载保护 · P1 · 功能通过 · R4
- [x] BLOG-02.03 历史窗口读取 · P1 · 功能通过 · R4
- [x] BLOG-02.04 历史分页 · P1 · 功能通过 · R4
- [x] BLOG-02.05 恢复旧版本 · P1 · 功能通过 · R4
- [x] BLOG-02.06 自动保存及冲突保稿 · P1 · 功能通过 · R4
- [x] BLOG-02.07 软删除与恢复 · P1 · 功能通过 · R4
- [x] BLOG-02.08 永久删除 · P1 · 功能通过 · R4

**[BLOG-02 B02 · 审核中心](plans/blog.md#blog-02-09)**

- [x] BLOG-02.09 预约及改期 · P1 · 功能通过 · R4
- [x] BLOG-02.10 取消预约 · P1 · 功能通过 · R4
- [x] BLOG-02.11 双副本到期发布 · P1 · 功能通过 · R4
- [x] BLOG-02.12 通知不重复 · P1 · 功能通过 · R4

**[BLOG-03 B03 · 评论管理](plans/blog.md#blog-03-01)**

- [x] BLOG-03.01 评论和回复树 · P1 · 功能通过 · R4
- [x] BLOG-03.02 举报与处置 · P1 · 功能通过 · R4
- [x] BLOG-03.03 审核及驳回 · P1 · 功能通过 · R4
- [x] BLOG-03.04 隐藏恢复与公开计数 · P1 · 功能通过 · R4

**[BLOG-03 前台](plans/blog.md#blog-03-05)**

- [x] BLOG-03.05 收藏 · P1 · 功能通过 · R4
- [x] BLOG-03.06 点赞 · P1 · 功能通过 · R4
- [x] BLOG-03.07 订阅偏好 · P1 · 功能通过 · R4
- [x] BLOG-03.08 中文检索与私有隔离 · P1 · 功能通过 · R4
- [x] BLOG-03.09 互动通知幂等 · P1 · 功能通过 · R4

**[BLOG-04 前台](plans/blog.md#blog-04-01)**

- [x] BLOG-04.01 永久链接与404 · P1 · 功能通过 · R4
- [x] BLOG-04.02 旧址301 · P1 · 功能通过 · R4
- [x] BLOG-04.03 规范链接 · P1 · 功能通过 · R4
- [x] BLOG-04.04 结构化数据 · P1 · 功能通过 · R4
- [x] BLOG-04.05 站点地图 · P1 · 功能通过 · R4
- [x] BLOG-04.06 订阅源 · P1 · 功能通过 · R4
- [x] BLOG-04.07 多语替代链接 · P1 · 功能通过 · R4
- [x] BLOG-04.08 撤稿缓存失效 · P1 · 功能通过 · R4

**[BLOG-05 运营](plans/blog.md#blog-05-01)**

- [x] BLOG-05.01 作者文章迁入 · P1 · 功能通过 · R4
- [x] BLOG-05.02 媒体引用迁入 · P1 · 功能通过 · R4
- [x] BLOG-05.03 历史链接迁入 · P1 · 功能通过 · R4
- [x] BLOG-05.04 内容备份 · P1 · 功能通过 · R4
- [x] BLOG-05.05 恢复及失败保护 · P1 · 功能通过 · R4

### Forum 独立子项

[计划与操作标准](plans/forum.md#items) · [证据](audits/forum.md#items)

**[FORUM-01 B06 · 版块管理](plans/forum.md#forum-01-01)**

- [x] FORUM-01.01 分区和层级版块 · P1 · 功能通过 · R4
- [x] FORUM-01.02 授权版块隔离 · P1 · 功能通过 · R4
- [x] FORUM-01.03 子版和移动授权 · P1 · 功能通过 · R4
- [x] FORUM-01.04 版块锁定 · P1 · 功能通过 · R4

**[FORUM-01 B07 · 主题管理](plans/forum.md#forum-01-05)**

- [x] FORUM-01.05 主题草稿并发 · P1 · 功能通过 · R4
- [x] FORUM-01.06 发帖与草稿保护 · P1 · 功能通过 · R4
- [x] FORUM-01.07 锁帖拒写 · P1 · 功能通过 · R4
- [x] FORUM-01.08 跨版批量授权 · P1 · 功能通过 · R4

**[FORUM-01 B08 · 回复管理](plans/forum.md#forum-01-09)**

- [x] FORUM-01.09 楼层并发唯一 · P1 · 功能通过 · R4
- [x] FORUM-01.10 重复请求冲突 · P1 · 功能通过 · R4
- [x] FORUM-01.11 按楼层分页 · P1 · 功能通过 · R4

**[FORUM-01 B09 · 举报处理](plans/forum.md#forum-01-12)**

- [x] FORUM-01.12 举报提交去重 · P1 · 功能通过 · R4
- [x] FORUM-01.13 受理与驳回 · P1 · 功能通过 · R4
- [x] FORUM-01.14 转处置 · P1 · 功能通过 · R4
- [x] FORUM-01.15 结案与处罚追踪 · P1 · 功能通过 · R4

**[FORUM-01 前台](plans/forum.md#forum-01-16)**

- [x] FORUM-01.16 主题网页与权限 · P1 · 功能通过 · R4
- [x] FORUM-01.17 公开接口及楼层可见性 · P1 · 功能通过 · R4

**[FORUM-02 B07 · 主题管理](plans/forum.md#forum-02-01)**

- [x] FORUM-02.01 置顶 · P1 · 功能通过 · R4
- [x] FORUM-02.02 精华 · P1 · 功能通过 · R4
- [x] FORUM-02.03 跨版移动 · P1 · 功能通过 · R4
- [x] FORUM-02.04 合并及旧链接 · P1 · 功能通过 · R4
- [x] FORUM-02.05 计数索引重建 · P1 · 功能通过 · R4
- [x] FORUM-02.06 主题审核 · P1 · 功能通过 · R4

**[FORUM-02 B08 · 回复管理](plans/forum.md#forum-02-07)**

- [x] FORUM-02.07 引用与上下文 · P1 · 功能通过 · R4
- [x] FORUM-02.08 隐藏和恢复 · P1 · 功能通过 · R4
- [x] FORUM-02.09 楼层审核 · P1 · 功能通过 · R4
- [x] FORUM-02.10 编辑历史与版本冲突 · P1 · 功能通过 · R4

**[FORUM-02 前台](plans/forum.md#forum-02-11)**

- [x] FORUM-02.11 附件与迁版后鉴权 · P1 · 功能通过 · R4
- [x] FORUM-02.12 中文搜索与过滤 · P1 · 功能通过 · R4

**[FORUM-03 B07 · 主题管理](plans/forum.md#forum-03-01)**

- [x] FORUM-03.01 发帖限流 · P1 · 功能通过 · R4
- [x] FORUM-03.02 反垃圾策略 · P1 · 功能通过 · R4
- [x] FORUM-03.03 异步审核与人工冲突 · P1 · 功能通过 · R4

**[FORUM-03 B10 · 违规与申诉](plans/forum.md#forum-03-04)**

- [x] FORUM-03.04 禁言 · P1 · 功能通过 · R4
- [x] FORUM-03.05 封禁 · P1 · 功能通过 · R4
- [x] FORUM-03.06 解除与自动到期 · P1 · 功能通过 · R4
- [x] FORUM-03.07 申诉复核 · P1 · 功能通过 · R4
- [x] FORUM-03.08 防越版与重复处罚 · P1 · 功能通过 · R4

**[FORUM-04 前台](plans/forum.md#forum-04-01)**

- [x] FORUM-04.01 提及 · P1 · 功能通过 · R4
- [x] FORUM-04.02 关注 · P1 · 功能通过 · R4
- [x] FORUM-04.03 收藏 · P1 · 功能通过 · R4
- [x] FORUM-04.04 未读通知 · P1 · 功能通过 · R4
- [x] FORUM-04.05 私信与屏蔽 · P1 · 功能通过 · R4
- [x] FORUM-04.06 实时私有频道 · P1 · 功能通过 · R4
- [x] FORUM-04.07 断线补偿和去重 · P1 · 功能通过 · R4

**[FORUM-05 运行](plans/forum.md#forum-05-01)**

- [x] FORUM-05.01 热点主题并发容量 · P1 · 功能通过 · R4
- [x] FORUM-05.02 Worker重启恢复 · P1 · 功能通过 · R4
- [x] FORUM-05.03 缓存失效 · P1 · 功能通过 · R4
- [x] FORUM-05.04 备份 · P1 · 功能通过 · R4
- [x] FORUM-05.05 还原与回退 · P1 · 功能通过 · R4

## 官方扩展追加安装

本专项承接 P0-06、P0-07，覆盖追加安装、停用与重装。每项通过后在[安装账本](audits/00-03/init-full.md)按编号记录源码版本、扩展及 feature 组合、复跑命令、退出码、前后差异和未验范围，回填证据链接后勾选。

43 个官方可选扩展均在隔离项目实测追加安装、停用、重编和原位重装。核心管理命令、依赖与队列保护、交互式初始化和完整预设的结果按编号记录于[验收账本](audits/00-03/init-full.md#ext-01-至-ext-10-验收结果)。Linux 生产和 Windows 发布验收继续留在 REL-V01。

- [x] **EXT-01 框架核心注册**（依赖官方扩展清单）。复用同一清单、预设和安装引擎，由核心注册所有 `install:<扩展名>`、`uninstall:<扩展名>` 和只读 `install:list`。目标未编译、已启用和停用重编后，均实测 Artisan `list`、`help` 和管理命令执行，不依赖目标 Provider，不与已有命令重复注册。业务命令仅随扩展生效。
- [x] **EXT-02 安装状态**（依赖 EXT-01）。统一用 `install:list` 对照 Cargo 清单与当前二进制，逐次验证未启用、已安装待重编、已生效、已停用但仍加载、重编后已停用。保留旧二进制验证两个过渡状态，提示何时重编译和重启常驻 Worker，列表查询不写入。
- [x] **EXT-03 追加安装**（依赖 EXT-01）。在隔离的新项目和已有定制的项目中途追加扩展，仅启用目标和必要依赖。核对文件差异、普通依赖树、重编后的包发现、Provider 与实际业务入口。重复安装无额外变更，不重复注册、发布或初始化。
- [x] **EXT-04 预览与非交互**（依赖 EXT-01）。安装与卸载均验 `--dry-run` 输出计划和冲突，项目文件、数据库及队列零写入。`--no-interaction` 无提示等待，成功返回 0，冲突返回非零且原状态不变。明确拒绝 `--purge`。
- [x] **EXT-05 依赖检查**（依赖 EXT-03、EXT-04）。核对直接、反向及传递依赖。启用 AI Gateway 后尝试卸载 AI，再用多级依赖夹具验证间接阻塞。均须拒绝、列出完整冲突链和处理建议，不自动级联卸载。合法停用仅影响目标，保留共享依赖与显式启用项。
- [x] **EXT-06 编译预检与失败恢复**（依赖 EXT-05）。卸载写入前隔离编译候选项目，用业务代码仍引用扩展的夹具验证拒绝及定位提示。对安装和卸载注入编译或写入失败，核对原文件、锁文件和配置无部分修改，业务代码不被改写，原项目仍可构建、启动及提供服务。
- [x] **EXT-07 Worker 安全停用**（依赖 EXT-05、P0-04 对应队列）。用独立 Worker 分别构造运行中、延迟、重试和未消费任务。核对任务归属，归属不明或无法安全停用时拒绝并提示处理步骤。记录任务 ID、队列状态及业务执行次数，验证停用和重装恢复期间无静默丢失、误消费或重复执行，不影响其他扩展任务。
- [x] **EXT-08 无损卸载**（依赖 EXT-06、EXT-07）。对照卸载前后快照，保留扩展源码、`.env`、已发布配置与资源、业务代码、迁移文件、迁移账本、表和数据。重编并重启后核对依赖树、Provider、真实 HTTP、Artisan 与 Worker，目标业务入口停用，其他功能正常。重复卸载无额外变更。
- [x] **EXT-09 原位重装**（依赖 EXT-02、EXT-08）。在同一定制项目重新安装并重编、重启，无需重新初始化。核对原配置、资源和数据可用，迁移不重复执行，Provider 与命令仅注册一次。用真实 HTTP、Artisan 和独立 Worker 验证业务及保留任务恢复。
- [x] **EXT-10 全量回归与交付**（依赖 EXT-01 至 EXT-09）。按官方清单逐个扩展记录安装、卸载、重装及适用组合的结果，含 SMS、Inertia、gRPC、AI、AI Gateway 和 Scout。隔离回归 `install:init`、`install:full` 的首次安装、重编及重跑。同步简中、繁中、英文教程、账本与交接，列明未验项和阻塞，验收通过后单独提交并推送。

## P0 LR-01 骨架和可选能力

LR-01-A、B1、B2 已完成，直接复用[已验范围](audits/todo-2026-12-16.md#骨架与工具链)。新结论写入[骨架账本](audits/00-02/lr-01-macos-skeleton.md)或[完整安装账本](audits/00-03/init-full.md)。

- [x] LR-01-B3 [可选驱动依赖树、默认关闭、单开和组合消费者](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-macos-可选扩展依赖边界)。macOS 本地组合通过 75 项，最终发布平台复验归 LR-01-F。
- [x] LR-01-C SMS 独立扩展。通过 `openrust-sms` 装配，默认不启用。已验启用及关闭、SQLite 数据库队列配文件缓存、无 Redis 的独立 Worker、重放防重和完整安装预览。未重跑的数据库、Redis 集群和发布平台矩阵见[短信账本](audits/06-06/sms-refactor.md)。
- [x] LR-01-D 安装与扩展清单。B、C 变更后复核交互选择、完整预设、三语说明及生成源码，见[完整安装账本](audits/00-03/init-full.md)。最终制品安装归 P0-07。
- [x] LR-01-E 显式启动被取消等待后可由后续 HTTP 接续。实测启动钩子只运行一次，应用释放后清理挂起的启动资源。[启动接续回归](audits/00-02/lr-01-macos-skeleton.md#explicit-boot-cancellation)
- [x] LR-01-E Windows x64 默认应用复验同步回调、缓存、延迟启动与 HTTP／Artisan 失败传播，共 55 项通过。 [启动账本](audits/00-02/lr-01-macos-skeleton.md#rel-v01-startup-callbacks-windows)
- [ ] LR-01-E 启动回调。同步构造、非 Send 回调及 Artisan 环境选择已通过 macOS 定向验收。延迟 Provider 启动配置和按需工厂已通过 Windows x64 定向验收。持续验证候选组合的配置缓存及发布平台，见[骨架账本](audits/00-02/lr-01-macos-skeleton.md)。
- [ ] LR-01-F 交付。已推送的骨架及按需编译基线为 `897e882a7`。核对 B–E 的剩余差异与交付范围，验收相关批次并记录提交。

## 上游品牌依赖脱钩

- [x] Rust 验收夹具采用中性进程标识，三语工厂文档按实际用途说明样本，隔离 Reverb 测试的 npm 坐标已登记。全仓品牌检查通过。 [开发记录](audits/brand-review-2026-12-16.md#rust-fixture-branding)
- [x] 启动与搜索子进程改用按用途命名的变量，Webhook 拓扑开关只保留统一入口。Windows x64 已验真实进程、错误输入及三库组合。[验收记录](audits/branding-windows-database.md#启动搜索与-webhook-验收变量)

四项替换已落地。冻结候选默认应用和完整预设的生成应用均通过 `scripts/delivery_dependencies.py`，分别检查实际 Blade 或 Inertia 产物、依赖解析和随附声明。 [冻结候选复验](audits/dependency-decoupling.md#rel-v01-5af36abe7-delivery-dependencies)

按[专项计划](plans/laravel-dependency-decoupling.md)执行，与 LR-01-B3 的依赖审计及 P0-06 的功能边界验收衔接。先处理默认构建的 P0，再完成可选功能的 P1，最后收口 P2 的示例和测试边界。P1 的 Fortify 可独立推进，Inertia 的依赖改造可提前开始，集成验收在 P0 后执行。

| 优先级 | 待办 | 前置依赖 | 验收标准 |
|---|---|---|---|
| P0 | 替换默认 Blade 和可选 Inertia 使用的 `laravel-vite-plugin` | 先核对两套 Vite 配置、框架资产解析和生成骨架的消费者 | 干净源码安装后，两套依赖树、锁文件和构建不再解析旧包。实测开发服务器、热文件、视图刷新、清单与静态资源、生产构建及 Inertia SSR。 |
| P1 | 解除 Inertia React 和 Core 对 `laravel-precognition` 的传递依赖 | 核对 React 和 Core 两条依赖路径及验证协议，集成验收依赖 P0 的 Inertia 构建 | 生产前端锁文件、反向依赖树和打包结果均无旧包。用真实 HTTP 验证表单、字段验证、取消、错误响应和关闭路径。外部协议对照仅在隔离夹具运行。 |
| P1 | 替换 Fortify 发布的内嵌 `@laravel/passkeys` 浏览器资源 | 核对 WebAuthn 契约、许可及发布入口，可与 P0 独立推进 | 从固定源码重新生成并通过实际安装或资源发布验证。实测注册、登录、确认、取消和失败路径，核对发布资源和随包归属声明。 |
| P2 | 更新 Reverb 的 `laravel-echo` 示例并确认测试边界 | 复用现有广播与鉴权协议。此项可独立验证，专项收口需等 P0 和两项 P1 验收通过 | 三语示例使用中性客户端或 OpenRust 本地派生包，实测订阅、鉴权、重连和路径前缀。真实 Echo 对照如需保留，须单独登记并验证它不进入应用交付。 |

收口时检查 Cargo 和 npm 的直接、传递及反向依赖，以及生成项目、锁文件、前端制品和内嵌资产。需要派生的包放入 `vendor/`，实际包名、导入与解析使用 `openrust-*`，核对随包上游来源、版权及许可。补验依赖别名检查，同步三语文档，将实测基线、命令、结果和未验范围回填验收账本后再关闭对应待办。

## 其他在办事项

<a id="testing-rust-remaining"></a>
### 测试体系分批迁移

按 [第 93 批停点及恢复步骤](audits/testing-rust.md#testing-rust-resume)接手。下列路径相对根 `tests/`。每批先对照原入口的场景、断言、异常和平台覆盖，核实 Cargo 发现并实际执行，清点调用方后再移除旧入口。保留工程脚本，不能让 Rust 转调旧测试充当迁移。

- [x] **93 · Admin 安装与指南（5）**。移除 `admin/{install,page,settings,worker}.py` 和 `installation/init_full_acceptance.py`。[第 93 批账本](audits/testing-rust.md#testing-rust-batch-93)记录 13 项安装及 6 项密码相关验收、新旧对照和最低工具链检查。[后台计划](plans/admin.md)已改用 Cargo 入口。
- [x] **94 · 认证安装（2）**。移除 `auth/fortify_install.py` 和 `installation/init_auth_acceptance.py`。`auth_install` 在隔离 MySQL、PostgreSQL 上通过八个普通安装、通行密钥、自定义模型及初始化场景，另有两个夹具拒绝用例。实测 Chromium、回环邮件、令牌守卫、迁移重建、重编和关停，见[第 94 批账本](audits/testing-rust.md#testing-rust-batch-94)。
- [x] **95 · 扩展生命周期（1）**。`extension_management` 接替 `extensions/extension_management_acceptance.py`。真实 Artisan 清单核对 48 项。在隔离环境中完成本工作线的 43 项安装、停用、重装及适用的 HTTP、依赖和 Worker 验收，见[第 95 批账本](audits/testing-rust.md#testing-rust-batch-95)。
- [x] **后台相关生命周期复跑**。`admin,admin-api,cms,blog,forum` 五项通过 Windows 原生 Rust 验收，覆盖安装、停用、原位重装、配置和数据保留。[生命周期补验](audits/testing-rust.md#testing-rust-admin-extension-lifecycle)
- [x] **迁移收口**。以 `2906fc758` 为基线核对 142/142，应用及各包测试目录的 Python 入口归零。独立套件的 Cargo 发现、锁定编译、格式、严格 Clippy 与根工作区守卫验收通过。已更新[测试说明](../../tests/README.md)及[验收账本](audits/testing-rust.md#testing-rust-batch-95)，核对自动化调用和当前文档引用。
- [x] **并行示例监听端口**。在两个真实 Pulse 应用上复现默认端口冲突，改用 Artisan 回环端口重试。独立目标顺序与并行各三项通过。 [端口隔离回归](audits/testing-rust.md#example-host-ports)

### 数据库与运行环境

以下归并早期首发 P0 与 LR-03 的多轮记录。框架的 SQLx 连接池、租约、类型化查询和服务端驱动替换已由[最低工具链账本](audits/rel-v01-msrv.md)覆盖。可选 EVM 钱包仍依赖 SQLx SQLite，保留相应补丁。旧版对照见[阶段证据](audits/todo-2026-12-16.md#记录-651)。

- [x] P0-01 以 Rust 1.99.0 锁定构建复核 AI 的 `conversations` 与 `tools`，WSL2 共 39 项通过。见[最低工具链账本](audits/rel-v01-msrv.md)与[历史工具链记录](audits/todo-2026-12-16.md#旧工具链与平台背景)。
- [x] P0-03 / LR-03 SQL Server 原生 IPv6。Windows x64 候选已在实际 SQL Server 2022 上验证三种配置、TLS 登录、错误拒绝、迁移、重跑及早期断连回归。 [开发记录](audits/02-04/README.md#sqlsrv-ipv6) · [SQL Server 实例证据](audits/rel-v01-msrv.md#rel-v01-5af36abe7-sqlsrv-tls)
- [x] P0-03 / LR-03 冻结候选 `968058847` 通过 TCP TLS、MySQL 双向 TLS、两个后端的快照和主备提升、MySQL 原生 Unix 套接字，以及 MariaDB 事务冲突、明文回退和迁移。另验三库连接池的过期、卡死换出、初始化期限和会话复用 11 项。 [当前候选数据库证据](audits/rel-v01-msrv.md#rel-v01-968058847-database-consumers)
- [x] P0-03 / LR-03 `968058847` 在 MySQL 和 PostgreSQL 实际持锁时按期限退出。释放锁后服务器完成建库，Artisan 重跑成功。 [建库超时与重跑](audits/rel-v01-msrv.md#rel-v01-968058847-database-creation-deadline)
- [ ] P0-03 / LR-03 正式数据库连接、TLS 和主备拓扑按选定目标环境复核。Docker Desktop 的 MySQL 和 PostgreSQL IPv6 字面地址、WSL2 的受管测试库和原生 Unix 套接字保留历史证据。 [最低工具链账本](audits/rel-v01-msrv.md) · [镜像验收账本](audits/08-04/docker.md)
- [ ] P0-04 / LR-04 SQLite、MySQL、PostgreSQL 与 Redis 的独立 Worker 已在 WSL2 通过领取期间关停、同主机竞争及重启接续。`968058847` 的最终 Linux 制品通过四后端双容器竞争，各只消费一次。继续原生平台跨主机组合及外部托管服务验收。 [当前制品四后端竞争](audits/08-04/docker.md#rel-v01-968058847-worker-contention) · [Windows x64 四后端证据及 WSL2 结果](audits/rel-v01-msrv.md) · [本地领取交接](audits/todo-2026-12-16.md#记录-1129)
- [x] P0-07 / P0-10 Windows x64 完整 ZIP 在 MySQL 和 Redis 上通过双副本会话、头像异步清理、双因素恢复码消费及重用拒绝、动态口令挑战。数据库和 Redis 的实际 Worker 亦通过。 [当前完整制品双副本](audits/00-03/init-full.md#rel-v01-968058847-windows-full-accounts)
- [ ] P0-07 / P0-10 Windows 在选定目标与独立无工具链宿主上复验默认空 feature 安装。两套 ZIP 的本机托管、真实作业、关停和恢复继续复用同候选记录。 [本机托管与外部条件](audits/rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external)

## Laravel Rust 对齐开发与接续

### Laravel Rust 0.x 发布后差异

以框架 v0.3.0 `e67594d1`、固定追踪点 `f5c6c9ed` 和 2026-12-16 的 `0.x` 提交 `dc1a14e3` 为对照。源码、实测命令与结果见[差异账本](audits/laravel-rust-v030-delta.md)。

- [x] **P0 #1087 请求正文超时**。真实 HTTP 验证累计等待、数据进度和关闭时限，Artisan 验证空闲超时。默认正文 60 秒、连接空闲 75 秒。见[实测记录](audits/laravel-rust-v030-delta.md#实测记录)。
- [x] **P0 #1171、#1166 multipart 与请求内存**。真实 HTTP 验证正常上传、原始正文独立限额、头部和文件限制，覆盖透明 Tower 中间件。非 multipart 入口继续按下列 P1 核对结果补验。见[实测记录](audits/laravel-rust-v030-delta.md#实测记录)。
- [x] **P0 #1066 无条件 `update_or_create`**。SQLite、MySQL 和 PostgreSQL 实测模型、查询构建器和事务入口拒绝无条件调用，现有记录不变，有条件查找、创建和更新通过。见[实测记录](audits/laravel-rust-v030-delta.md#实测记录)。
- [x] **P1 #1067 JSON 路径写入 SQL NULL**。PostgreSQL、MySQL、SQLite 和 MariaDB 均通过。见[实测记录](audits/laravel-rust-v030-delta.md#实测记录)。
- [x] **P1 #1166 非 multipart 请求内存补验**。已验证 JSON 容器分配、回跳旧输入与 Cookie 会话、集合规则错误投影、Precognition 字段匹配和 Reverb 订阅解析。见[差异账本](audits/laravel-rust-v030-delta.md#1166-其余入口源码核对)。
- [x] **P1 #1036 HEAD 路由与 GET 回退**。真实 HTTP 和路由缓存验证具体路径及同等路径优先级。
- [x] **P1 #1172 嵌套存储挂载与规范化路径**。真实请求验证归属和同名回退。
- [x] **P1 #1246 事务结果、#1094 关联主库读取**。三库验证事务结果，模型与已加载关联使用主库读取。
- [x] **P2 #1248 复合游标分页**。PostgreSQL 与 SQLite 验证索引范围，MySQL 和 MariaDB 双向分页通过。
- [x] **P2 #1064 Redis 共享连接恢复**。隔离 Redis 验证超时和空闲断开后恢复。
- [x] **P2 #1124 唯一任务公开契约**。验证宏、取消、链式运行和 Queue Fake。以上各项见[实测记录](audits/laravel-rust-v030-delta.md#实测记录)。

执行[项目规范](conventions.md)，按[上游参考](conventions.md#上游参考)优先核对固定版本 Laravel Rust。按[对齐开发方案](plans/laravel-rust-alignment.md)实施。macOS 用于当前开发及本机验收，Linux 64 位用于生产验收，Windows 原生实测放到发布阶段。各批登记实际 SHA、承接范围和平台，已有专项沿各自范围推进。

主线按 LR-01 至 LR-06 排序。各批依赖以受影响的公开契约或实际消费者为单位，依赖已稳定的工作可以并行。专项优先处理会阻塞其他功能的接缝，其余继续沿各自账本推进。每项关闭时登记 OpenRust 与固定上游 SHA、公开入口、差异裁决、实测命令、平台、feature、结果和剩余条件。按[验收清单](conventions.md#验收清单)运行适用检查并单独本地提交。

以[固定版差异账本](audits/laravel-rust-v030-delta.md)核对当前消费者。小项按主责批次列一次，跨批编号保留共同依赖。

### 1. LR-01 骨架、容器与运行入口

- [x] LR-01 [显式环境配置复用、Artisan 环境切换、三库刷新保护和队列驱动启动错误](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 短信扩展通过 `StartupError::Sms` 分类无效默认配置、驱动与队列设置。 [短信启动错误](audits/00-02/lr-01-macos-skeleton.md#sms-startup-error)
- [x] LR-01 应用创建与启动时以 `StartupError::Seeders` 报告编译期播种器冲突。 [播种器启动错误](audits/00-02/lr-01-macos-skeleton.md#seeders-startup-error)
- [x] LR-01 已声明调度任务的配置与注入依赖在启动时校验并归入 `StartupError::Schedule`，已实测 Artisan 动态命令解析。 [调度启动校验](audits/00-02/lr-01-macos-skeleton.md#schedule-startup-validation)
- [x] LR-01 搜索、队列及工作流读取 `booted` 后的最终配置。搜索和工作流通过 HTTP、Artisan 及 Worker 启动回归，覆盖回调修正与无效配置拒绝。 [启动校验回归](audits/00-02/lr-01-macos-skeleton.md#search-workflow-booted-settings)
- [x] LR-01／LR-04 队列在 `booted` 完成后校验配置。HTTP 及 Artisan Worker 实测回调修正和最终无效配置拒绝。 [最终队列配置](audits/06-04/lr-04-queue-dispatch.md#queue-final-startup-settings)
- [x] LR-01／LR-04 队列启动按实际选定的驱动校验表名。HTTP 核对同名自定义驱动，SQLite、MySQL 和 PostgreSQL 复验内置队列。 [驱动表名校验](audits/06-04/lr-04-queue-dispatch.md#queue-driver-table-validation)
- [x] LR-01／LR-04 失败任务存储拒绝无效驱动和连接值。HTTP、Artisan Worker 与 `queue:failed` 实测诊断，三库复验正常失败任务存储。 [失败任务配置](audits/06-04/lr-04-queue-dispatch.md#failed-job-storage-settings)
- [x] LR-01 应用启动拒绝布尔值、数组和字符串形式的搜索配置段，并返回 `StartupError::Search`。 [搜索配置对象回归](audits/00-02/lr-01-macos-skeleton.md#search-configuration-object)
- [x] LR-01 非对象缓存配置被归入 `StartupError::Cache`。真实 TCP 探活和 Artisan Worker 实测拒绝最终无效配置，回调修正后仍能启动。 [缓存配置对象回归](audits/00-02/lr-01-macos-skeleton.md#cache-configuration-object)
- [x] LR-01 / LR-03 服务提供者的重复迁移保留 `StartupError::Migrations`。实际 Artisan 退出 1，诊断包含提供者和重复迁移名。 [迁移错误分类](audits/00-02/lr-01-macos-skeleton.md#provider-migration-classification)
- [x] LR-01 启动回调和立即注册的 Provider 发生 panic 后返回分类错误。实测源码位置、Provider 名称、失败后重复启动及 HTTP 响应脱敏。[启动钩子诊断回归](audits/00-02/lr-01-macos-skeleton.md#startup-hook-panic-diagnostics)
- [x] LR-01 Artisan 报告启动回调的原始原因和源码位置，实测退出 1，TCP 的探活和普通响应均隐藏诊断。[控制台启动诊断](audits/00-02/lr-01-macos-skeleton.md#artisan-startup-diagnostics)
- [x] LR-01 启动校验最终密码哈希驱动配置。实际 HTTP 和 Artisan 拒绝无效类型与未知默认名称，并核对自定义驱动惰性解析及配置缓存状态。 [开发记录](audits/00-02/lr-01-macos-skeleton.md#hashing-default-driver-startup)
- [x] LR-01 会话管理器拒绝数组形式的配置段。实际 HTTP 内核和 Artisan 核对会话启动错误，三库复验正常存储。 [开发记录](audits/00-02/lr-01-macos-skeleton.md#session-config-object)
- [x] LR-01 默认独立制品的启动错误分类和传播。已有无效语言标签与未定义队列连接的实测；`968058847` 的 Windows x64 和 Linux x86_64 轻量制品另通过会话、广播、邮件和哈希的 36 条失败路径，以及修正配置后的缓存与路由恢复。 [当前制品启动回归](audits/00-02/lr-01-macos-skeleton.md#rel-v01-968058847-startup-classification) · [最低工具链账本](audits/rel-v01-msrv.md)
- [x] LR-01 邮件校验读取最终启动配置。Artisan Worker 实测拒绝无效值，HTTP 实测启动回调注册的传输。 [邮件启动校验](audits/00-02/lr-01-macos-skeleton.md#mail-final-startup-configuration)
- [x] LR-01 广播校验读取最终启动配置。Artisan Worker 实测拒绝无效值，HTTP 实测同名连接改用回调注册的驱动。 [广播启动校验](audits/00-02/lr-01-macos-skeleton.md#broadcast-final-startup-configuration)
- [x] LR-01 内置数据库会话在启动时校验配置表名。Artisan 实测拒绝无效值，三库复验会话存储与清理。 [会话表名](audits/00-02/lr-01-macos-skeleton.md#database-session-table-startup)
- [x] LR-01 Redis 会话校验构建能力。Artisan 核对启用和未启用 `redis` 的配置缓存，HTTP 实测自定义工厂与真实 Redis。 [Redis 会话启动](audits/00-02/lr-01-macos-skeleton.md#redis-session-driver-startup)
- [x] LR-01／LR-02 会话驱动名忽略 ASCII 大小写。Artisan 配置缓存、三库 HTTP、真实 Redis、进程内会话及后台设备注销通过。 [驱动名解析](audits/00-02/lr-01-macos-skeleton.md#session-driver-name-case)
- [x] LR-01 初始化安装和扩展停用按同一规则识别会话驱动名。Artisan 实测 Redis 连接预检与在用驱动拒绝停用。 [安装与停用命令](audits/00-02/lr-01-macos-skeleton.md#session-driver-case-installation)
- [ ] 随平台验收核对开发服务器与 Vite 重启、嵌入 Schema、Provider、Inertia 及频道注册。复用[历史结果](audits/todo-2026-12-16.md#lr-01-应用装配)，当前私有频道以 `default-channel` 为准。
- [x] LR-01 [日志嵌套栈路径切换、独立通道与保留句柄、tracing 过滤刷新](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [command_span 上下文恢复、嵌套命令隔离和常驻命令不建跨度](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [断管消费者退出码、独立 stderr 和主动处理](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [嵌套子命令多层 -v、跨层 -q 冲突、命令输入修改与分隔符后的参数](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01/04 [Unix 并发订阅、取消、默认退出行为及 Worker 和 Horizon 关停](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [trap 数组与切片、重复编号、不可捕获信号、嵌套作用域和进程发信号](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01：脚本信号、克隆关停句柄、Windows 独立控制台 Ctrl+C 与 Ctrl+Break 通过。Unix SIGTERM 沿用 macOS 实测。 [信号账本](audits/00-02/lr-01-macos-skeleton.md#windows-artisan-os-signals)
- [x] LR-01 [进度动画、静默、取消及异步失败传播](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [固定列表格、多行中文、终端换行、静默、错误列数编译拒绝及动态表格消费者](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [普通行与标记行、单次错误交付、断管后的独立 stderr 和旧 line_with 消费者](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [标记嵌套、转义、控制字符、静默输出、终端颜色降级和断管错误传播](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [状态消息分流、多行标记、NO_COLOR、静默模式及旧样式调用](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [参数错误退出码、命令结束事件、静默帮助和跨层选项冲突](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [捕获、终端和重定向输入、三级诊断及跨命令位置的参数累加](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [PromptError 各分支、真实终端取消、密码校验脱敏及 Artisan 退出码](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [静默和非交互模式的问题记录、默认值和脚本剩余应答](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [文本、密码、确认的默认值、隐藏输入、必填与自定义校验](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [类型化单选、多选、筛选、非交互默认值、验证失败、AI 连接选择与旧 JSON 入口](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [x] LR-01 [Artisan 命令发现、退出码边界、标准流诊断与网关命令断言](audits/00-02/lr-01-macos-skeleton.md#2026-12-17-日志刷新与命令断管)。
- [ ] LR-01/04：实测 Inertia 派生事件频道、别名、失败传播及 Reverb 局部刷新，见 [06-04](audits/06-04/README.md)。
- [x] LR-01/04：`fd21f506d` 在 macOS 通过 `cargo test --locked -p openrust --test cache_drivers lazy_driver` 的 3 项公开入口回归。缓存工厂与异步服务直接及并发循环后可重试，同轮成功与失败共享，全部等待者取消后沿用工厂，关闭运行时后可在新运行时重试。`cargo test --locked -p openrust-framework --test unit asynchronous_factories` 的 18 项通过。
- [ ] Prelude。复核其余公开导入、Registrar 访问器及频道请求抽取组合，按领域验证实际消费者。 [阶段证据](audits/todo-2026-12-16.md#记录-697)

### 2. LR-02 HTTP、认证、验证与测试

**依赖与范围**。先用 LR-01 已验的路由装配、内核和服务解析。核对路由处理器及参数绑定、URL 与重定向、中间件、请求／响应、Cookie、Session、CSRF、认证与授权、Validation、`TestResponse`；旧验证及断言余项按固定 Rust 源码和测试重新裁决。

**验收标准**。以应用 HTTP 和公开测试消费者覆盖成功、验证失败、未登录与无权、会话隔离，以及 JSON、Cookie、路由重定向及其参数断言。共享 Session／Cookie 或路由装配有改动时，回归认证入门套件与既有控制器。

#### 输入、会话与公开测试

2026-12-17 实测记录见 [HTTP 与会话](audits/00-02/lr-02-http-testing.md)、[表单与视图](audits/00-02/lr-02-validation.md)和[路由](audits/00-02/lr-02-routing.md)。

- [x] LR-02 实测直接调用内核时取消后立即释放请求跨度，以及启用和关闭订阅器时复用同一请求。[开发记录](audits/00-02/lr-02-http-testing.md#cancelled-http-request-span)
- [x] LR-02 实测 HTTP 开始与完成事件在显式延后作用域内保留快照，无消费者的正常请求省去开始快照的复制。[开发记录](audits/00-02/lr-02-http-testing.md#deferred-http-lifecycle)
- [x] LR-02 修正 Windows 原生错误和 panic 断言的路径分隔符，实测 JSON、HTML 及应用异常均保留正确源码位置。[开发记录](audits/00-02/lr-02-http-testing.md#windows-error-source-paths)
- [x] LR-02：已复验 ValidRequest 按值提取、隐式模型绑定、Axum 拒绝、预验证及会话归还。
- [x] LR-02：`native_user_provider` 在默认测试线程栈下通过 SQLite、MySQL 与 PostgreSQL 的改密后用户不可用、重新启用与旧会话失效复验。[最低工具链账本](audits/rel-v01-msrv.md)
- [x] LR-02：数组会话已复验 Context::scope 子任务、请求借用取消、旧上下文撤销及再次借用。文件、SQLite 数据库和 Redis 会话均通过真实连接断开及后续读写恢复。[最低工具链账本](audits/rel-v01-msrv.md)
- [x] LR-02：`router_groups` 和 `session_devices` 已核对独立任务上下文、不同请求、其他用户、多设备和保存失败不清理。
- [x] LR-02：`flash_key_lists_are_validated_before_expiring_session_data` 已核对两轮保存与恢复。
- [x] LR-02：`only_the_final_redirect_flashes_data` 及 Inertia、表单错误袋和跨请求过期复验通过。
- [x] LR-02：`router_groups` 已验证请求扩展的只读会话，`testing_request_identity` 与 `testing_request_cookies` 通过。
- [x] LR-02：`forgery_builder_limits_same_site_and_exceptions_to_its_group` 已核对来源、例外累加及 Cookie 行为。
- [x] LR-02：`testing_request_attachments` 已核对中文字段、重复附件、控制字符及 307 正文保留。
- [x] LR-02：`auth_assertions` 和 `test_response_auth` 已验证无守卫元数据、显式守卫隔离与无会话失败。
- [x] LR-02：`test_response_assertions` 已验证异常表单隔离、JSON 同名字段优先和无会话错误。
- [x] LR-02：`package_assets` 默认与 MiniJinja 组合已核对请求错误覆盖顺序、自定义引擎和邮件隔离。
- [x] LR-02：MiniJinja 下的 `package_assets` 已核对无会话、缺失字段、错误计数、遍历和转义。
- [x] LR-02：`native_errors_registration`、`session_http` 和 `validation_password_input` 已核对请求闪存的默认与自定义排除。
- [x] LR-02：`package_assets` 已核对 Session::old 与模板的嵌套路径、扁平同名键和数组下标。
- [x] LR-02：视图请求快照已验证敏感字段过滤与未加载正文。
- [x] LR-02：`typed_form_errors` 和 `validation_web` 已核对连续提交时类型化与传统验证器的错误袋隔离边界。
- [x] LR-02：`typed_form_errors` 已验证同响应多表单和连续重定向的错误隔离。
- [x] LR-02：`handler_urls`、`routing_params` 已验证域名标签、混合大小写、字段投影隔离、非法模板及自定义正则跨标签 404。
- [x] LR-02：`routing_literal_patterns` 已覆盖非法段注册原子性，三库实测长字段的模型绑定与链接生成。

#### 路由、处理器和中间件

- [ ] LR-02 全局中间件按类型插入与一对多替换已实现，Windows x64 的 11 项 HTTP 开发回归通过，随最终候选集中复验。[开发记录](audits/00-02/lr-02-http-testing.md#global-middleware-placement)

- [x] LR-02 处理器参数和返回类型逐项诊断已通过隔离编译及实际 HTTP 回归。 [路由诊断](audits/00-02/lr-02-routing.md#debug-handler-check-spans)
- [x] LR-02：已验证首错短路、转义花括号往返、缓存和重定向，保留带分隔符可选参数扩展。
- [x] LR-02：签名链接保留键优先于缺失处理器与自定义字段错误。
- [x] LR-02：已验证自定义 RouteParam 延迟取值、字段错误、可选引用、签名链接及 MiniJinja 处理器链接。
- [x] LR-02：已实测 Cookie 4096 字节边界、调试及测试失败、生产报告与响应保留、跨应用、轮换、过期、篡改和加密排除。
- [x] LR-02：三库已实测加密记录损坏、无效 UTF-8、记录缺失、并发删除与读失败。
- [x] LR-02：下游改写 URI、方法后上一页保留查询参数，AJAX、预取、预验证不覆盖，同源回退仍有效。
- [x] LR-02：已验证会话自动回收顺序、读写分离、失败保留响应、预验证跳过及手动清理失败退出。
- [x] LR-02：已验证 CSRF 辅助函数连续轮换、无会话和应用隔离，核对 Blade/MiniJinja 转义与 autocomplete。
- [x] LR-02：已实测连续轮换、旧 ID 删除失败、保存失败时 Cookie、旧 ID 重放及会话失效后缓存清理。
- [x] LR-02：已验证 Session 直接读写与 `try_*` 失败路径、广播授权、闪存去重、轮换与失效时序。
- [x] LR-02：已验证按值 Session 提取、嵌套读写、取消和短路、请求标识复用及缺省、框架和独立 InertiaLayer 必选与可选提取。
- [x] LR-02：已验收 `make:middleware` 生成物、手写按值实现与宏向辅助函数传递 Next、混合借用栈、会话及请求取消。
- [x] LR-02：已实测按值中间件的同名类型、元组配置、Axum 拒绝响应、流式正文、嵌套会话归还与旧借用签名。
- [x] LR-02：已覆盖 Web/API 组复用到 Route、RouteGroup 与 Axum 时的默认栈、嵌套名称、循环拒绝和无关组隔离。
- [x] LR-02：已验证[独立 Axum 中间件组](audits/00-02/lr-02-routing.md#2026-12-17-按值中间件和独立-axum)、Around 层、未命中与短路、正文重放、正文限制、超时及未解析别名。
- [x] LR-02：`test_response_json_matches` 已覆盖空路径 first、each、对象空键和带点键名及未检查项的完整路径。
- [x] LR-02：HTTP 响应已覆盖 JSON 嵌套缺字段、额外字段、数组长度、相似比较重复项和片段搜索的失败路径。
- [x] LR-02 验证 Web 身份嵌套路径、登录注销后的数据库归属、acting_as 隔离、Fortify 设备识别、具名守卫并存及 TestResponse 会话断言。[记录](audits/00-02/lr-02-authentication.md)

#### 身份、授权与验证

- [x] LR-02 验证不同用户类型同 ID 限流隔离、同类型请求与会话共用计数、包装用户唯一性排除、访客拒绝和提供器失败。[记录](audits/00-02/lr-02-authentication.md)
- [x] LR-02 用带列别名的模型验证登录、表单错误、邮箱重置与验证、会话恢复和令牌写入，验证主键类型不一致的编译失败。[记录](audits/00-02/lr-02-authentication.md)
- [x] LR-02 验收模型提供器 Registry 定义、独立 finish 与真实应用发现、重复标记、类型不匹配、模型更新钩子、并发改邮箱、只更新令牌及连接配置。[记录](audits/00-02/lr-02-authentication.md)
- [x] LR-02：实测认证页面启动诊断、Pages 解析与重置和验证链接。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫优先级与跨账号会话)。
- [x] LR-02 验收失效会话与其他账号 Cookie 并存、无效 Cookie 删除、同请求签发或删除后改密、改密时令牌已轮换、具名守卫隔离。[记录](audits/00-02/lr-02-authentication.md)
- [x] LR-02 验收签名格式、常规会话与 Sanctum 密钥轮换、记住登录、无效密钥、凭据版本撤销、跨密钥旧会话清理、重置令牌及访客跳转与普通 401 隔离。[记录](audits/00-02/lr-02-authentication.md)
- [x] LR-02：验证 Auth::of 匹配会话、无状态请求守卫、缺会话错误及非单例提供器复用、失败重试和跨请求隔离。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫优先级与跨账号会话)。
- [x] LR-02 验证纯原生用户的会话恢复、记住登录、测试身份、查无用户、旧密码写入冲突与 HTTP 错误传递，覆盖包装用户未验证邮箱拦截、重置令牌单次消费、复合 ID 和错误用户拒绝。[记录](audits/00-02/lr-02-authentication.md)
- [x] LR-02：验证 testing_request_identity 与 validation_database_exclusion 的模型主键、自定义提供器和不同类型请求身份。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫与测试身份复验)。
- [x] LR-02：核对 RequestGuard 共享请求跨 await 和统一错误映射，运行 native_request_guard、native_user_provider 与 testing_request_identity。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫与测试身份复验)。
- [x] LR-02：验证 Auth::of 请求隔离、路由与 Axum 提取、Request 门面借用与替换。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫优先级与跨账号会话)。
- [x] LR-02：集中验证 native_request_guard 中原生用户注入、替换、脱敏与请求隔离。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫与测试身份复验)。
- [x] LR-02：集中验证 typed_auth_configuration、derived_authenticatable、native_request_guard、authorization、broadcasting 和 test_response_auth 的类型化与通用标识读取。见[认证账本](audits/00-02/lr-02-authentication.md#请求守卫与测试身份复验)。
- [x] LR-02：验证 testing_request_builder 的来源设置顺序、跨协议地址及重定向回退。见[HTTP 测试账本](audits/00-02/lr-02-http-testing.md#来源覆盖与三种文件响应)。
- [x] LR-02：实测下载重复参数回退、失败诊断和 PHP 断言隔离，见 [HTTP 测试账本](audits/00-02/lr-02-http-testing.md#来源覆盖与三种文件响应)。
- [x] LR-02：实测原生下载、文件和存储响应的 ASCII 与 UTF-8 文件名、控制字符及显式头覆盖，见 [HTTP 账本](audits/00-02/lr-02-http-testing.md#来源覆盖与三种文件响应)。
- [x] LR-02：实测 InputValue::get、at、array、object 字面键、嵌套上传、精确数字及提交快照，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02：实测直接声明与别名集合中非法键和越界值并存、可空成员、大映射尾部错误及自定义键回退，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02：实测 JSON 与表单多个非法映射键、嵌套路径、选择性验证和诊断预算，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02：通过真实请求核对整数映射键、布尔别名冲突、时间键投影及错误路径，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02：实测候选规则跨时区等值、浮点溢出、包装 JSON 与枚举回退，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02：实测乱序稀疏列表的嵌套错误路径与诊断预算，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02：HTTP 验证多错误袋顺序、显式表单免读正文、408/413 无部分闪存，见 [验证账本](audits/00-02/lr-02-validation.md)。
- [x] LR-02/05：HTTP 验证广播授权 200 字节连接 ID 边界、400/403/408、回调顺序及会话闪存，见 [06-04](audits/06-04/README.md)。

#### 限流、请求解析与来源

- [x] Throttle 与连续限流的应用时钟、长周期额度、并发竞争、多周期回退、访客与用户分桶及响应头。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [x] 连续限流补验后端写入故障、持续比较交换冲突和嵌套限流响应头。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [x] CacheHeaders：验证日历跨度、负时长、条件请求快照、普通及 Inertia 响应 304。[路由账本](audits/00-02/lr-02-routing.md)
- [x] 输入转换：验证 TrimStrings::except、追加例外、Unicode 空白与 NUL、默认密码字段和按需解析。[路由账本](audits/00-02/lr-02-routing.md)
- [x] 请求来源：验证 IPv6、主机字符、端口边界和可信代理处理。[路由账本](audits/00-02/lr-02-routing.md)
- [x] 认证请求提取的守卫、邮箱验证、密码重置 `AxumParts` 入口及请求隔离通过本机 HTTP。 [认证消费者](audits/00-02/lr-02-authentication.md#rel-v01-axum-authentication)
- [ ] 类型化密码重置。自定义提供器的 `Passwords<U>` 注入、并发单次消费、回读和新登录已通过本机 HTTP，Eloquent 和正式投递组合继续按原矩阵核对。 [本机提取和重置](audits/00-02/lr-02-authentication.md#rel-v01-axum-authentication) · [认证账本](audits/00-02/lr-02-authentication.md)
- [x] `auth::user_id` 已验证混合守卫、动态主键列、访客和三库唯一性排除。[认证账本](audits/00-02/lr-02-authentication.md)
- [x] 类型化邮箱验证的 `auth::id_string` 序列化、重复签名拒绝且无写入、有效链接及刷新后的身份一致性通过本机消费者。 [签名链接与身份](audits/00-02/lr-02-authentication.md#rel-v01-axum-authentication)
- [x] 工作流恢复链接已通过内存和三库 HTTP 验收，覆盖默认和自定义入口、表单编码、来源规范化、全局忽略配置冲突、重复参数及失败后令牌可用性。[路由账本](audits/00-02/lr-02-routing.md#工作流恢复链接)
- [x] 处理器签名重定向。`5af36abe7` 的 Windows x64 使用实际 HTTP 内核核对重复签名拒绝、应用时钟到期、相对地址及查询顺序。真实 TCP 与 Artisan 复验已登记处理器的签名链接。 [当前回归](audits/rel-v01-msrv.md#rel-v01-5af36abe7-http) · [测试响应账本](audits/00-02/lr-02-http-testing.md#处理器签名重定向契约)

- [x] 嵌套原始 JSON 的对象和数组顺序、成员类型及混合字段比较已通过 HTTP。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] 金额与数字、普通文本、集合顺序及嵌套别名的跨字段比较已通过 JSON 和表单。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] `confirmed` 和 `distinct` 的金额精度与嵌套集合顺序已补验，复用密码及确认字段的旧输入脱敏证据。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] 集合成员的严格字符串、原始 JSON、等值金额和自定义类型回退已通过本机 HTTP。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] Decimal 条件与候选值已通过 JSON 和表单，另验普通字符串对照。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] 嵌套时间及条件在冻结候选的 Date／Timestamp 和 f32 基础上补验 SignedDuration、ExactDuration、原始 ULID 和嵌套映射。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] UUID、ULID、IPv6 键规范化、碰撞与提交错误路径通过 HTTP，NonZero 拒绝列表与映射值中的零。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] 外层 Vec、内层 IndexSet 的稀疏下标、重复成员投影与错误位置已通过冻结候选的实际 TCP 回归。 [类型化消费者](audits/00-02/lr-02-validation.md#rel-v01-nested-comparison)
- [x] 修复集合成员内有序列表的稀疏表单下标，实际 HTTP 核对大小写转换、去重成员、原映射键和各提交位置。 [定向回归](audits/00-02/lr-02-validation.md#rel-v01-sparse-set-members)
- [x] 重定向模板中的静态双斜杠、省略可选段、通配符和完整绝对地址通过缓存前后的实际 TCP 验收。 [缓存前后证据](audits/00-02/lr-02-routing.md#rel-v01-redirect-templates-cache)
- [x] 处理器通配符的连续斜杠、尾斜杠及普通和签名链接，连同旧按名路由，已通过本机 TCP 回访。 [路由消费者](audits/00-02/lr-02-routing.md#rel-v01-handler-links)
- [x] 临时签名链接的 `Moment`、同名 `expires` 占位符、重复过期参数和到期拒绝已通过本机 TCP。 [路由消费者](audits/00-02/lr-02-routing.md#rel-v01-handler-links)
- [x] 处理器签名链接的空值、重复键、空格及加号编码通过实际请求，字节和具名键改写被拒。 [路由消费者](audits/00-02/lr-02-routing.md#rel-v01-handler-links)
- [x] 处理器 URL 的自定义标量多层引用、可选参数及模型引用通过 TCP，手写字段选择已核对签名输出和模型重定向。 [路由消费者](audits/00-02/lr-02-routing.md#rel-v01-handler-links)
- [x] 默认连接和数据库会话的跨请求写后读取通过本机 HTTP 与 SQLite 主副本实测，覆盖隔离会话、窗口到期、会话清理及失败路径。生产主备单列 P0-03。 [本机证据](audits/00-02/lr-02-http-testing.md#rel-v01-session-read-after-write)
- [x] 动态可信代理名单与非可信转发头清理通过本机 HTTP，覆盖坏配置回退、地址族、空名单、通配符和缺少对端。 [本机证据](audits/00-02/lr-02-http-testing.md#rel-v01-host-proxy-security-headers)
- [x] 可信主机字面名单与全局栈编辑通过本机 HTTP，覆盖正常和提前响应、拒绝、替换、移除与开发测试环境。 [本机证据](audits/00-02/lr-02-http-testing.md#rel-v01-host-proxy-security-headers)
- [x] 全局 SecurityHeaders 已在本机实际 HTTP 验证正常和提前响应、显式覆盖、移除及 Web 组独用。 [本机证据](audits/00-02/lr-02-http-testing.md#rel-v01-host-proxy-security-headers)
- [x] CORS 在转交请求前检查来源。真实 TCP 核对处理器规范化请求头、预检、404 和 `Vary`。 [开发回归](audits/00-02/lr-02-http-testing.md#cors-incoming-origin)
- [x] 逐次恢复限流与多周期 Throttle 已用实际 HTTP、数组和隔离单机 Redis 验证并发额度、有效期、归还与 CAS 重试上限。生产 Redis 拓扑随目标部署验收。 [本机限流消费者](audits/06-04/lr-04-cache-native.md#continuous-throttle) · [开发记录](audits/00-02/lr-02-http-testing.md#逐次恢复限流)
- [x] LR-02 三库实测请求守卫优先的声明式和手写唯一性排除、同型自定义主键、异型同编号、访客和非法标识。 [三库验证](audits/00-02/lr-02-authentication.md#rel-v01-guard-unique-exclusion)
- [x] LR-02 请求守卫与会话并存时实测表单授权、当前密码及数字限流。 [身份与密码](audits/00-02/lr-02-authentication.md#rel-v01-native-guard-password)
- [x] Rust 视图资源函数和开发重启通知。Windows x64 实测热开发、清单、nonce、事件流、浏览器重连与跨进程刷新及取消。[浏览器验收](audits/00-02/lr-02-http-testing.md#rel-v01-vite-reload)
- [x] 集合键规则、确认密码诊断、视图及重定向表单错误入口通过候选 HTTP 回归。三语正文复验允许、必需与拒绝键，其他映射键种类按独立条目跟踪。 [本机实测](audits/00-02/lr-02-validation.md#rel-v01-lr02-validation-consumers)

#### 公开契约及平台复验

- [x] Windows x64 复验已缓冲正文的 `Request::json<T>()`、`FromInput` 转换、密码字节限制与敏感字段登记。 [50 项回归](audits/00-02/lr-02-validation.md#rel-v01-windows-buffered-json)
- [ ] macOS 及最终交付组合复验原生 JSON 读取。 [历史和接口说明](audits/00-02/lr-02-validation.md#已缓冲正文的原生-json-读取)

- [ ] macOS 与 REL-V01 路由回归。核对当前路由引用、应用路由表、JSON 协商、域名与路径同名参数和绝对链接验签。复用[路由组与 WSL2 证据](audits/todo-2026-12-16.md#路由与请求平台复验)。
- [x] 未启动会话的已匹配路由支持 Tower 并行下游。实际 HTTP 处理验证分支隔离、选中响应及取消，相关回归 26 项通过。[并行调用记录](audits/00-02/lr-02-routing.md#tower-parallel-route-calls)
- [x] 已启动会话的路由支持 Tower 并行下游。真实 HTTP 验证取消分支的会话失效和写入隔离，默认回归 58 项及两库定向回归通过。[会话分支记录](audits/00-02/lr-02-routing.md#tower-parallel-route-sessions)
- [x] 全局 Tower 层在路由匹配前支持并行调用。三库实测会话启动、选中写回、锁归还及整条请求取消，默认相关回归 69 项通过。[全局会话分支](audits/00-02/lr-02-routing.md#tower-parallel-global-sessions)
- [x] 原生路由处理器支持直接接收 Axum `Path<T>` 与 `Option<Path<T>>`。HTTP 验证域名隔离、编码路径、默认值和错误状态。[直接路径抽取](audits/00-02/lr-02-routing.md#direct-axum-path)
- [x] 原生路由处理器支持直接接收 `OriginalUri`、`Extension<T>` 和 `Option<Extension<T>>`。HTTP 核对嵌套挂载的原始 URI、扩展值及缺失路径。 [请求元数据抽取](audits/00-02/lr-02-routing.md#direct-axum-metadata)
- [x] 原生路由处理器直接接收 HTTP 方法、当前 URI、版本、请求头和 Axum 连接信息。TCP 与 TestApp 覆盖实际对端、模拟对端及缺失拒绝。 [传输信息抽取](audits/00-02/lr-02-routing.md#direct-axum-transport-parts)
- [x] Axum 路径抽取保留外层路由的 `MatchedPath`。实际 TCP 核对嵌入场景、独立路径、OpenRust 路由标识和编码参数。 [外层路由标识](audits/00-02/lr-02-routing.md#axum-outer-matched-path)
- [x] 原生路由处理器支持直接接收必需或可选的 Axum `MatchedPath`。实际 TCP 验证外层匹配、可选缺失和必需缺失的 Axum 500。 [直接匹配路径抽取](audits/00-02/lr-02-routing.md#direct-axum-matched-path)
- [x] 原生路由处理器的末尾参数支持直接抽取 `Bytes` 与 `String`。真实 TCP 核对二进制边界、文本空白、无效 UTF-8 的 400 及正文超限的 413。 [原始正文抽取](audits/00-02/lr-02-routing.md#direct-axum-raw-body)
- [x] 原生路由处理器的末尾参数可直接接收 Axum `Request` 或 `Body`。真实 TCP 验证逐帧读取、路径扩展、缓存正文及应用和路由的大小限制。 [原生传输正文抽取](audits/00-02/lr-02-routing.md#direct-axum-transport-stream)
- [x] 修复 Axum GET 表单过早轮询正文，并接入 `RawQuery` 和 `RawForm`。回归覆盖原始编码、POST 表单、400 和 415。 [GET 表单抽取](audits/00-02/lr-02-routing.md#direct-axum-form-query)
- [x] 原生路由处理器接入 `Parts`、`Extensions`、`NestedPath`、`State<T>` 和 `BytesMut`。回归覆盖挂载、编码路径、快照独立、派生状态及原生拒绝响应。 [Axum 部件快照与状态](audits/00-02/lr-02-routing.md#direct-axum-state-snapshot)
- [x] 全路径 PCRE 约束保留编码斜杠的原分段。真实 TCP 覆盖环视、反向引用、相邻参数、可选参数和拒绝路径，并核对缓存路由。 [编码路径上下文](audits/00-02/lr-02-routing.md#contextual-route-encoded-path)
- [x] 通用 Axum 请求部件、正文和路由中间件抽取器可读取实际路径捕获。真实 TCP 验证直接 `RawPathParams`、通配参数和失败响应。[通用 Axum 路径](audits/00-02/lr-02-routing.md#generic-axum-path)
- [x] 上传存储 `PendingStore` 的延迟写入、默认与具名磁盘及失败路径已有实际 HTTP 证据，构建器签名和磁盘选择已复核固定 v0.3.0。目标平台复验归入 multipart 与 REL-V01。[上传存储 Builder](audits/00-02/lr-02-routing.md#上传存储-builder)
- [ ] 类型化路由处理器。续核其他直接抽取签名、完整路径约束与编译路径、包模板及 Registrar。 [阶段证据](audits/todo-2026-12-16.md#记录-949)
- [ ] 类型化认证。联合 LR-03 实测借用型输入、原生模型装配及持久化钩子。MailFake 载荷转 LR-04。 [阶段证据](audits/todo-2026-12-16.md#记录-950)
- [x] 类型化校验在标准 `Vec` 部分解码时按提交位置检查成功成员。真实 HTTP 验证 JSON、稀疏表单、去重集合及自定义解码重排。 [有序列表部分解码](audits/00-02/lr-02-validation.md#ordered-list-partial-decoding)
- [x] 类型化校验在可恢复的部分解码中保留比较条件需要的成功字段默认值。真实 HTTP 验证 JSON、稀疏表单和查询，以及占位与实际提交的区别。 [部分解码的条件默认值](audits/00-02/lr-02-validation.md#recovered-conditional-defaults)
- [x] 类型化校验在部分解码中按类型化映射键关联恢复成员。真实 HTTP 验证 IPv6 展开写法、等价键冲突以及 JSON、表单和查询条件。 [部分解码的映射键](audits/00-02/lr-02-validation.md#recovered-typed-map-keys)
- [x] 类型化验证。HTTP 方括号解析、嵌套和相邻字段、候选值与严格 JSON 差异复用原证据。验证规则目录补验数据库写入、邮箱、规则构造器和标识符原值校验。 [三语消费者](audits/laravel-rust-navigation.md#lr06-validation-rule-catalog) · [阶段证据](audits/todo-2026-12-16.md#记录-951)
- [x] HTTP 测试应用与异常响应。Windows x64 默认组合复验原生和旧客户端、异常报告顺序、响应断言、传输失败、身份、Cookie、附件及实际消费者。[响应验收](audits/00-02/lr-02-http-testing.md#rel-v01-response-redirect-report) [历史范围](audits/todo-2026-12-16.md#记录-952)

- [ ] 路由表处理器目标。核对 MiniJinja 默认装配、配置、模板助手和路由表导出，补 macOS 及交付组合。 [阶段证据](audits/todo-2026-12-16.md#记录-964)
- [ ] macOS 与 REL-V01 请求回归。覆盖 Header 与 Bearer、客户端 IP、主机、Cookie、正文类型和重复读取、UTC 时钟及并发失效后的会话条件保存。见[逐项证据](audits/todo-2026-12-16.md#路由与请求平台复验)。

- [x] LR-02 Windows x64 实测启动前服务替换、Artisan 首次启动、TestApp::instance 和延迟服务失败路径。 [启动顺序](audits/00-02/lr-02-http-testing.md#rel-v01-testing-instance-order)
- [ ] 其余平台随正式候选复验服务替换组合。 [历史候选](audits/00-02/lr-02-http-testing.md#应用服务替换候选)

- [x] **会话读取与清理的过期边界**。macOS 复验三库 HTTP／Artisan、实际文件和数组、Cookie 到期与并发条件保存。[本机验收](audits/00-02/lr-02-authentication.md) · [WSL2 候选](audits/00-02/lr-02-http-testing.md#三库消费者复验)

- [x] multipart 流式上传已在 Windows x64 通过。覆盖公开权限拒绝、ACL 继承路径、请求体限额及异常清理。[上传落盘](audits/00-02/lr-02-routing.md#rel-v01-multipart-windows)
- [ ] multipart 流式上传。取得原生 macOS 和已选托管对象存储的隔离桶与授权后补验，保留 WSL2 与本机 S3 隔离结论。 [阶段证据](audits/todo-2026-12-16.md#记录-989)

### 3. LR-03 数据库、模型、Redis 与搜索

**依赖与范围**。依赖 LR-01 的配置、迁移与驱动装配。先核对 Query Builder、Schema、事务、迁移与种子，再核对模型关系、工厂、类型转换、分页、Redis 和搜索。保留应用模型、Repository、Service 的职责；数据库搜索与 Scout 的接口接缝交 LR-05 合验。

**验收标准**。公开消费者验证 SQL 与参数、迁移及回滚、事务和锁、模型读写及关联加载、分页边界、索引更新和搜索结果。共享数据库变更覆盖 SQLite、PostgreSQL 18、MySQL 8.4，Redis 路径使用独占 Redis 8；驱动专属行为按对应方言验收。

#### 模型、迁移与驱动

- [x] LR-03：默认事务回调支持直接传播类型化任务派发错误，Windows x64 已验独立编译、三库回滚、提交后错误、缓存锁及 SQLite 并发重试。[验收记录](audits/02-04/README.md#2026-12-19-默认事务的应用错误)

- [ ] **数据库物理挂起**。在独立主机验证当前原生连接池的实际挂起与唤醒。 [验收记录](audits/laravel-rust-v030-delta.md#sqlx-连接池的挂起时间计算)
- [x] 应用构建的多组迁移及服务提供者重名错误分类均有消费者。SQLite、MySQL 和 PostgreSQL 通过实际 Artisan 验证多组与扩展迁移、按文件和目录筛选、预演及迁移账本。 [三库证据](audits/00-02/lr-01-macos-skeleton.md#provider-migration-classification)
- [x] LR-03 类型化唯一值跨入口的历史、重置和耗尽已实测。MySQL 的两次 Artisan 播种验证应用内模型工厂共享历史及各应用隔离。 [Faker 回归](audits/02-04/README.md#faker-native-country-codes)
- [x] LR-03 应用工厂设种、实例 `reseed` 和测试名种子优先级已用并存应用、SQLite 工厂及真实 HTTP 实测。 [Faker 设种记录](audits/02-04/README.md#faker-application-seed)
- [x] LR-03 Faker 唯一文本已实测 1024 个互异单词、编号、重放及有限重试。 [Faker 回归](audits/02-04/README.md#faker-native-country-codes)
- [x] LR-03 Faker 默认文本、唯一值、种子重放和具名格式已通过框架与根应用回归。 [Faker 回归](audits/02-04/README.md#faker-native-country-codes)
- [x] LR-03：三库实测声明式 Model::upsert 异形行默认值、跨段回滚，模型查询 upsert_values 时间戳优先级、唯一 ID 和原 upsert 关系转发，见 [查询账本](audits/02-04/README.md)。
- [x] LR-03：自定义 `IntoRows` 插入、冲突更新、空批次、旧 `Record` 推断和 Eloquent 时间戳已通过三库实测。[查询账本](audits/02-04/README.md#custom-insert-rows)
- [x] LR-03：三库实测带别名及前缀的插入、冲突更新、聚合表达式和物理表清空，保留对带条件清空的拒绝。[查询账本](audits/02-04/README.md#aliased-prefixed-write-target)
- [x] LR-03：SQLite `truncate()` 已修复删除触发器与序列重置顺序，实测同名临时表、附加库和外层回滚。[查询账本](audits/02-04/README.md#sqlite-truncate-delete-triggers)
- [x] LR-03：`insert_using` 三库实测来源绑定、目标列限制、事务内复用 `upsert` 及模型查询；MySQL 另验证跨库来源。[查询账本](audits/02-04/README.md#insert-using-binding-transaction)
- [x] LR-03：`update_or_insert` 已通过 SQLite 读写分离，以及三库空赋值、多行匹配、默认值和事务回滚回归。[查询账本](audits/02-04/README.md#update-or-insert-writer)
- [x] LR-03：三库实测类型化插入 ID、具名列和事务回滚。Chat 应用 HTTP 内核通过两种写入及历史读取回归。[查询账本](audits/02-04/README.md#typed-insert-id-chat-http)
- [x] LR-03：三库实测 `IntoRows` 插入、冲突忽略、列重排、限定列名及旧 `Record` 消费者。[查询账本](audits/02-04/README.md#custom-insert-rows)
- [x] LR-03：三库验证借用写入、列运算、冲突更新的 JSON 路径顺序与事务回滚后拒绝延迟删除。[查询账本](audits/02-04/README.md#ordered-upsert-json-writes)
- [x] LR-03：Eloquent 类型化聚合、分组计数和逐组聚合投影覆盖作用域、空集及联结去重。标量聚合拒绝显式分组。[查询账本](audits/02-04/README.md#typed-grouped-aggregates)
- [x] LR-03：三库实测联合查询聚合及分页计数，覆盖跨分支别名、联结重名、排序、分页和事务。[查询账本](audits/02-04/README.md#union-count-projection)
- [x] LR-03：三库实测类型化聚合、分页别名、事务可见性和回滚后的查询失效。[查询账本](audits/02-04/README.md#typed-paged-numeric-aggregates)
- [x] LR-03：三库实测游标分页按回调后的排序双向翻页，覆盖事务内读取及回滚后失效。[查询账本](audits/02-04/README.md#cursor-callback-order)
- [x] LR-03：三库实测 Eloquent 在查询回调后选择游标分页的默认主键顺序，覆盖链式和显式参数入口。[查询账本](audits/02-04/README.md#model-cursor-order-fallback)
- [x] LR-03：三库实测 Eloquent 编号和简易分页遵循回调后的排序，覆盖链式及 `PageOptions` 入口。[查询账本](audits/02-04/README.md#model-offset-order-fallback)
- [x] LR-03：三库实测编号分页统计查询回调生成的分组，并按正确的总数读取后续页面。[查询账本](audits/02-04/README.md#numbered-page-callback-groups)
- [x] LR-03：三库实测联结同名别名的按键分块、事务可见性及回滚后的分块失效。[查询账本](audits/02-04/README.md#qualified-chunk-key-position)
- [x] LR-03：三库实测按键分块拒绝回调加入的直接联合，包装为子查询后可在事务中续页。[查询账本](audits/02-04/README.md#keyset-callback-union)
- [x] LR-03：三库实测事务内偏移分块，覆盖回调修改查询范围、模型懒加载与回滚失效。[查询账本](audits/02-04/README.md#offset-chunk-callback-window)
- [x] LR-03：修复 PostgreSQL 具名多态路径的缺失筛选。原生关系和三库 HTTP 实测覆盖空类型、悬空引用、作用域与嵌套路径。[查询账本](audits/02-04/README.md#postgres-named-morph-absence)
- [x] LR-03：链式多态预加载保留目标枚举，三库实测关系合并，独立编译拒绝枚举外的目标。 [开发记录](audits/02-04/README.md#chained-morph-target-types)
- [x] LR-03：三库实测事务内编号与简易分页、类型化读取同一会话、计数与预取差异及回滚后查询。 [事务分页](audits/02-04/README.md#rel-v01-transaction-pagination-and-typed-diagnostics)
- [x] LR-03：三库验证存在性检查后的查询复用、排序参数、事务可见性与模型作用域，修复执行回调重新引入无关排序。[查询账本](audits/02-04/README.md#exists-query-callback-order)
- [x] LR-03：手动事务异步作用域、回滚丢弃及关闭后拒绝登记已验证，迁移、队列 Worker 与事件复用实际消费者证据。 [手动事务](audits/02-04/README.md#rel-v01-transaction-pagination-and-typed-diagnostics)
- [x] LR-03：事务中断后拒绝登记父级提交与回滚回调，正常父级回调仍在最外层提交时执行。 [回调登记回归](audits/02-04/README.md#interrupted-transaction-callbacks)

#### 事务、连接与查询

- [x] LR-03：SQLite 实测 `Connection::transaction` 回滚、`transaction_boxed` 提交和 Artisan `schema:dump` 回放。活动日志复用实际 HTTP、Artisan 和最外层提交证据。 [查询账本](audits/02-04/README.md#rel-v01-database-runtime-shutdown)
- [x] LR-03：SQLite 验证开启失败、保存点重试边界和提交后错误。MySQL 和 PostgreSQL 验证异驱动错误隔离及回滚。 [事务账本](audits/02-04/README.md#rel-v01-module-transaction-retries)
- [x] LR-03：三库实测 SQL 字面量往返及输入拒绝。修复 MySQL BLOB 默认值表达式，SQLite、MySQL、PostgreSQL 和 MariaDB 实测 Schema 建表、加列及字节读回。 [字面量与 Schema 回归](audits/02-04/README.md#schema-blob-default)
- [x] LR-03：SQLite 已实测连接 close、disconnect、purge、管理器 shutdown 和配置快照。MySQL 与 PostgreSQL 已实测写库版本、服务端断连和主从提升，覆盖常驻 HTTP 的原数据库会话及 Artisan 迁移。见[最低工具链账本](audits/rel-v01-msrv.md)及[查询账本](audits/02-04/README.md)。
- [x] LR-03：三库复验普通游标的首响应、空流和响应前失败。SQLite 复验首行后及事务中途错误，PostgreSQL 复验跨批取行错误定位。 [普通游标证据](audits/02-04/README.md#rel-v01-ordinary-cursor-error-boundaries)
- [x] LR-03：保留 Schema 会话的驱动错误诊断。SQLite、MySQL、PostgreSQL 与 SQL Server 均实测会话读写失败、调用位置、参数隐藏及失败后继续查询。SQL Server 连接与事务的错误源、绑定和事务恢复通过七项实际回归。 [会话失败诊断](audits/02-04/README.md#schema-session-query-errors)
- [x] LR-03：PostgreSQL 临时表使用会话自己的模式，三库复验创建、读取及关闭，PostgreSQL 验证目录、改名和同名永久表保护。 [临时表回归](audits/02-05/README.md#rel-v01-postgres-temporary-schema)
- [x] LR-03：三库验证类型化查询的驱动失败、实际构造行、事务归属、默认隐藏与显式可见绑定。 [类型化诊断](audits/02-04/README.md#rel-v01-transaction-pagination-and-typed-diagnostics)
- [x] LR-03：三库验证事务控制语句的 `QueryInfo` 通知、两级查询监听、事务前置钩子及事件消费者。修复连接和事务查询别名的应用来源，Telescope 实际 HTTP 与仓储通过。 [事务诊断回归](audits/02-04/README.md#transaction-control-query-diagnostics)
- [x] LR-03：`Db` 门面延迟查询保留应用创建位置。三库验证命名连接、逆序轮询、成功事件和驱动错误，Telescope 复验最近应用来源。 [门面查询来源](audits/02-04/README.md#db-facade-query-callers)
- [x] LR-03：实测终端前置失败期间无数据库解析、借出连接关闭超时，以及 HTTP 监听、伴随服务、数据库依次关停。 [查询账本](audits/02-04/README.md#rel-v01-database-runtime-shutdown)
- [x] LR-03：具名连接的并发作用域、取消恢复及三库播种已有实测。并行测试库与 Fortify、Passport 的本地 HTTP 和安装消费者复用既有证据。 [具名连接消费者](audits/02-04/README.md#rel-v01-named-connection-consumers)
- [x] LR-03：三库实测 purge 的在途事务、旧句柄、新池、sticky 路由和独立关闭。 [连接账本](audits/02-04/README.md#rel-v01-connection-purge-and-shutdown)
- [x] LR-03：SQLite、MySQL、PostgreSQL 通过配置副本、驱动设置及具名 Artisan 迁移与回滚。 [查询账本](audits/02-04/README.md#rel-v01-cross-driver-connection-replacement)
- [x] LR-03：三库实测数据库管理器关闭、取消等待、已退役和按需连接归还后重试等待。其他驱动按目标矩阵验收。 [连接账本](audits/02-04/README.md#rel-v01-connection-purge-and-shutdown)
- [x] LR-03：三库实测连接注册表并发替换、跨驱动事务、角色缓存和按需连接隔离。独占测试库所有权及重建沿用既有证据。 [查询账本](audits/02-04/README.md#rel-v01-cross-driver-connection-replacement)
- [x] LR-03：SQLite、MySQL、PostgreSQL 通过运行时连接替换与移除、旧句柄和按需池隔离、关闭与归还。其他目标驱动按部署矩阵复验。 [查询账本](audits/02-04/README.md#rel-v01-cross-driver-connection-replacement)
- [x] PostgreSQL 预备语句命中复用原键。实际 PostgreSQL 核对 16／17 个参数、参数类型、LRU 和失效恢复。 [开发回归](audits/laravel-rust-v030-delta.md#postgres-statement-lookup)
- [x] LR-03：验证 boolean 直接百分比、可选参数和共享唯一值历史。 [工厂账本](audits/02-04/README.md#rel-v01-factory-cached-seed)
- [x] LR-03 验证 UUID 版本、文件名、应用时间及种子重放。 [工厂账本](audits/02-04/README.md#rel-v01-factory-cached-seed)
- [x] LR-03 验证模型工厂显式设种、缓存命中时默认种子与去重历史。 [工厂账本](audits/02-04/README.md#rel-v01-factory-cached-seed)
- [x] LR-03 已实测唯一整数跨类型去重、范围耗尽、定长编码与重置。 [Faker 回归](audits/02-04/README.md#faker-native-internet-fixtures)
- [x] LR-03 类型化 Faker 的邮件、URL 和 IP 使用保留域名及文档网段，地区模板由 Provider 方法和具名 formatter 保留。 [Faker 原生网络样本](audits/02-04/README.md#faker-native-internet-fixtures)
- [x] LR-03 类型化 Faker 的电话号码使用保留的虚构号码段，地区展示模板及具名 formatter 保留。实测原生唯一号码的编号和有限重试。 [原生虚构电话号码](audits/02-04/README.md#faker-native-phone-fixtures)
- [x] LR-03 类型化 Faker 国家代码对齐固定 Rust 目录，经实际 HTTP、SQLite 模型工厂及原目录耗尽测试验证。 [国家代码回归](audits/02-04/README.md#faker-native-country-codes)
- [x] LR-03：根应用已实测 Faker 数值与日期边界、种子重放及实际 TCP HTTP 消费。唯一整数、文本、国家代码的耗尽与重置沿用已有回归。 [Faker 回归](audits/02-04/README.md#faker-native-country-codes)
- [x] LR-03：MySQL 与 PostgreSQL 验证双事务行锁、`SKIP LOCKED`、`NOWAIT` 和分页聚合，三库验证联合结果拒绝加锁。[查询账本](audits/02-04/README.md#typed-aggregate-row-locks)
- [x] LR-03：`to_sql()` 迁移至 `Sql`，三库实测预览和绑定，SQLite 与 MySQL 验证多对多约束匹配。[查询账本](audits/02-04/README.md#native-sql-preview)
- [x] LR-03：三库实测动态排序、模型可空列及非法方向 HTTP 400。 [查询账本](audits/02-04/README.md#rel-v01-provider-lists-and-savepoints)
- [x] LR-03：三库实测模块级联合查询去重、保留重复、模型作用域和空输入延迟报错。 [查询账本](audits/02-04/README.md#rel-v01-union-and-json-parameters)
- [x] LR-03：三库实测模块级异步事务、方言、具名连接、真实并发冲突重试与提交回调。 [事务账本](audits/02-04/README.md#rel-v01-module-transaction-retries)
- [x] LR-03：三库实测借用保存点、父层回滚和丢弃后继续查询，覆盖默认与具名连接、回调和开始钩子拒绝路径。 [查询账本](audits/02-04/README.md#rel-v01-provider-lists-and-savepoints)
- [x] LR-03：实测精确小数聚合转整数、派生类型解码、小数位与范围拒绝路径。[查询账本](audits/02-04/README.md#typed-paged-numeric-aggregates)
- [x] LR-03：三库验证显式、包装、集合和派生 JSON 参数的 Debug 脱敏、类型化查询错误来源和事务继续查询。 [查询账本](audits/02-04/README.md#rel-v01-union-and-json-parameters)

#### 类型、搜索与分页

- [x] LR-03：三库实测 JSON 编码失败时模型整数列表、字符串主键和调试脱敏，核对失败后正常查询。 [查询账本](audits/02-04/README.md#rel-v01-invalid-json-keys)
- [x] LR-03：三库实测显式 JSON 参数与无效键写入，原事务继续写入、提交并读回。 [查询账本](audits/02-04/README.md#rel-v01-invalid-json-keys)
- [x] LR-03：验证当前原生 PostgreSQL 的无限日期、时间戳、24 点、合法微秒及 NULL，并实测拒绝已移除的 SQLx 模式。 [日期时间账本](audits/02-04/README.md#rel-v01-native-temporal-boundaries)
- [x] LR-03：实测 MySQL 和 MariaDB 全零日期、午夜、负时长、跨天时长及微秒。 [日期时间账本](audits/02-04/README.md#rel-v01-native-temporal-boundaries)
- [x] LR-03：实测当前 SQLite 原生适配器的 Jiff 负秒、儒略日、偏移跨日及无效日期。记录旧配置仍使用同一适配器。 [日期时间账本](audits/02-04/README.md#rel-v01-native-temporal-boundaries)
- [x] LR-03：验证 SQLite 原生驱动的时间戳跨日、精度截断和类型化读回。 [日期时间账本](audits/02-04/README.md#rel-v01-native-temporal-boundaries)
- [x] LR-03：实测 PostgreSQL 原生驱动的向量 OID、NULL、缓存开关、游标及搜索路径切换。 [向量账本](audits/02-04/README.md#rel-v01-native-vector-bindings)
- [x] LR-03：实测 MariaDB 原生驱动的向量绑定、空值、非有限分量及 SQLite、MySQL 拒绝路径。 [向量账本](audits/02-04/README.md#rel-v01-native-vector-bindings)
- [x] LR-03：PostgreSQL／pgvector 和 MariaDB 验证混合搜索排名窗口、SQL 次数、空页和自定义分页参数。 [搜索账本](audits/02-04/README.md#rel-v01-search-hybrid-windows)
- [x] LR-03：Search 整体注册配置、驱动工厂延迟初始化及原类型借用、错类型拒绝、初始化后拒绝替换、跨应用隔离与 JSON 配置缓存读回均通过实际消费者。 [搜索配置消费者](audits/02-04/README.md#search-runtime-cached-consumers)
- [x] LR-03/04 普通任务和搜索同步均验证无效 UUID、等价写法、合法替换、缓存故障和派发回滚。 [搜索同步](audits/02-04/README.md#rel-v01-search-debounce-retention) · [普通任务](audits/06-04/lr-04-workflows.md#rel-v01-queued-dispatch-commit)
- [x] 搜索同步：SQLite 实测长窗口替换、缩短配置和派发失败后恢复去重记录。 [搜索同步账本](audits/02-04/README.md#rel-v01-search-debounce-retention)
- [x] LR-03 Redis 具名连接、TTL 与原生消费者。独立 Redis 8.12.0 通过三种 TTL 返回、过期快捷入口、脚本缓存、类型化连接、管道、事务失败、独占阻塞连接及订阅重连。 [实际消费者](audits/02-04/README.md#redis-native-consumer-recovery)
- [x] LR-03 Redis 模块级快捷命令。实际 HTTP 覆盖字符串、计数器、哈希、列表、集合、有序集合和多键读删，核对与旧门面共用键前缀。集群与正式部署继续沿运行环境账本验收。 [实际消费者](audits/02-04/README.md#redis-native-consumer-recovery)
- [x] 类型化搜索配置、配置缓存、亚秒派发、最长等待、重复导入和事务回滚。 [搜索配置](audits/02-04/README.md#rel-v01-search-subsecond-imports)
- [x] 分页公开契约。四库 HTTP 实测回调、关系入口、计数、链接和游标，分页测试目标 16 项全部通过。Scout 模型回调和三库事务分页沿用已验消费者。 [分页复验](audits/05-06/README.md#rel-v01-pagination-public-contracts)

- [x] 数据库模型搜索的本地 Hugging Face 嵌入。Meilisearch 1.15.2 载入校验过的公开模型，经 Artisan 导入、真实 HTTP 语义分页并删除索引。三个外部搜索驱动的 Cargo 测试目标已显式声明 `search` 依赖。 [实际消费者](audits/02-04/README.md#meilisearch-hugging-face-consumer)
- [ ] 数据库模型搜索的 OpenAI 直连和托管向量服务。OpenAI 需要获授权的嵌入密钥，托管 Turbopuffer 需要可创建和删除测试命名空间的凭据。Scout 的扩展契约继续归 LR-05。 [阶段证据](audits/todo-2026-12-16.md#记录-1027)
- [ ] Query Builder。核对工厂构建器签名及直接插入关联语义、子查询、具名关系、写入表达式和 macOS 回归。 [阶段证据](audits/todo-2026-12-16.md#记录-1028)
- [x] 连接与事务的本机范围。Windows x64 与既有 WSL2 消费者覆盖三库事务、保存点、取消、流式读取、在途连接替换及关停恢复。 [本机证据](audits/02-04/README.md#rel-v01-connection-platform-boundaries)
- [ ] macOS 原生连接与事务消费者。提供 macOS 实机及隔离数据库后执行事务、保存点、取消和流式读取。 [实机条件](audits/02-04/README.md#rel-v01-connection-platform-boundaries)
- [x] 类型化 SQL 与模板的本机范围。复用三库 `query!` 和 `raw!` 消费者，覆盖原始绑定、中立标识符、JSON、标量派生及实际事务内诊断。适用的查询构建器表达式沿用五库三语示例证据。 [本机证据](audits/02-02/README.md#rel-v01-lr03-local-sql-contracts)
- [ ] 类型化 SQL 与模板的 macOS 消费者。其余新增构建器表达式按相应方言实测。 [实机条件](audits/02-04/README.md#rel-v01-connection-platform-boundaries)
- [ ] 模型查询和关系。复核多态关系宏、序列化往返、关系字段赋值、更新表达式与静默钩子、类型化创建、异步别名、Socialite 凭据及 macOS 消费者。 [阶段证据](audits/todo-2026-12-16.md#记录-1031)

- [x] 绑定多对多关系的本机范围。当前候选复跑三库、真实 HTTP 和独立 Artisan，复用 WSL2 已验的借用及类型化关联键、写入范围和失败路径。 [本机证据](audits/02-04/README.md#rel-v01-lr03-bound-many-to-many)

### 4. LR-04 核心服务与运行生命周期

**依赖与范围**。依赖 LR-01 的配置、容器和进程入口。涉及事务、共享状态或持久化任务时使用 LR-03 对应契约。按调用链核对缓存、存储、事件、队列、调度、广播、通知、邮件、Slack、短信、HTTP 客户端、进程、哈希／加密、日期／字符串／Lottery、错误／日志／Tracing 和渲染。先确定 Context、Task、Workflow、Inertia、Head 的本地对应和缺口。

**验收标准**。从应用、独立 Worker 和 Scheduler 验证提交后派发、重试、失败恢复、作用域隔离及正常关停。共享缓存按 Redis、database、file 覆盖；视图及前端入口验证真实渲染响应和所支持的协议；持久任务覆盖暂停、恢复和重复执行。

#### 工作流、队列与 Redis

- [x] P0-04／LR-04 验证清理后复用运行编号时拒绝旧租约，并在 Windows x64 三库复验强制终止和双 Worker 接管。[记录](audits/06-04/lr-04-workflows.md#清理后复用运行编号的租约隔离)
- [x] LR-04 运行 wakeups_respect_rescheduling_and_cancellation，验证 Worker 租约冲突后重试通知遇到取消和改期时的队列计数。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 验证工作流调度错误链、损坏载荷首次失败和三库恢复。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 验证租约冲突后重试入队前的状态竞争。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 最低工具链执行 Deleted 的 compile_fail 文档测试并核对队列监听器诊断提示。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 验证队列监听器生成代码、Horizon runtime、queue_worker 默认 missing_models 与显式 failed 两条路径。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 运行 declared_model_updates_dispatch_through_http_and_independent_worker，验证监听器损坏载荷不重试。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 执行 malformed_model_keys_identify_the_field_before_querying 和 Worker 损坏模型载荷不重试回归。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 验证 Worker 子进程返回已注册模型名、主键和 failed_jobs 诊断，回归旧式 MissingModel。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 执行 typed_queue_job 的 RequiredPerson 缺行、默认删除及 Worker 失败回归。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 运行 replaced_error_is_dropped_after_unlocking_attempt、typed_queue_job，并用 Worker 验证先失败再删除。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 运行 typed_queue_job，核对嵌套批次名称、按类型读取及失败诊断。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 运行 typed_queue_job，核对嵌套模拟、错误链诊断和载荷隔离。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 运行 typed_queue_job，核对模拟批次链内总数、取消前后快照和批次选项。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 运行 job_batches、migrations 和 Telescope provider，核对批次 JSON、进度与时间戳。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 运行 typed_queue_job 的最大计数回调，复核三库批次写入上限、完成和重试事件。[记录](audits/06-04/lr-04-workflows.md)
- [x] LR-04 运行 typed_queue_job，核对无投递驱动的隔离尝试、显式队列和真实 Worker 路由。[记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04 验证 Redis 自定义连接器嵌套解析、跨线程循环、失败后重试和替换配置时旧结果隔离。[记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 验证 Redis 类型化连接名与骨架保留字段隔离、空白 URL 和集群节点错误按名称返回。[记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 验证 Redis 命令、管道、重试和错误码日志的条数及脱敏，复测 OpenTelemetry 开关。[记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 验证单机 Redis 空闲探活、READONLY 后重连可写节点、断线读恢复、超时及写入回执丢失不重放，覆盖管道和事务。[记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 回归 RedisManager 类型化解析、连接替换、清除与移除，覆盖缓存、队列、Horizon 和集群消费者。[记录](audits/06-04/lr-04-cache-native.md)

#### HTTP 客户端与执行边界

- [ ] LR-04：验证 HTTP 客户端缓冲、流、文件、Fake 快照和原始头值，回归邮件、AI、网关、Scout、Telescope、OIDC 和 Socialite。
- [x] LR-04 原生 HTTP 构造、连接、状态和解码错误。四项指定回归已在实际应用作用域中通过，核对首错、超时、响应保留和脱敏。真实回环流式拒绝同步通过。 [实际消费者证据](audits/06-04/README.md#native-http-error-consumer-evidence)
- [ ] LR-04 核对 Webhook、搜索、翻译和观测扩展消费状态、解码与连接错误时的分类、脱敏与重试。 [框架已验范围](audits/06-04/README.md#native-http-error-consumer-evidence)
- [x] LR-04 验证模拟回调接收完整请求、录制副本脱敏及放行的真实流可独立消费。[记录](audits/06-04/README.md)
- [x] LR-04：验证 native_fake_restores_outer_sequence_and_records_uploads、显式放行和跨应用隔离。[记录](audits/06-04/README.md)
- [ ] LR-04：验收 HTTP 扩展消费者的中间件类型迁移。
- [x] LR-04：验证 Client 应用替换、钩子次数、克隆连接复用、请求配置隔离及供应商禁止重定向。[记录](audits/06-04/README.md)
- [x] LR-04 实测 native_upload_replays_files_and_reuses_the_configured_transport，补完全模拟请求和重定向策略覆盖。[记录](audits/06-04/README.md)
- [x] LR-04 原生 `body_file` 补齐固定长度，回环 HTTP 复现 411 后实测通过普通文件、空文件、multipart 和 503 重试。[记录](audits/06-04/README.md#native-file-content-length)
- [x] LR-04 空 POST、PUT、PATCH 在原生网络入口补 `Content-Length: 0`。直接回环复现并修复 411，覆盖省略正文、空原始正文、空表单及无正文 GET、DELETE。 [开发记录](audits/06-04/README.md#native-empty-write-content-length)
- [x] LR-04 通过真实 HTTP 验证原始文件和 multipart 的模拟录制与重试正文一致，覆盖首次 503 后文件内容变化及 multipart boundary 重放。 [开发记录](audits/06-04/README.md#native-recorded-upload-replay)
- [x] LR-04 修复 HTTP 重试次数耗尽仍调用重试条件。实际 503 核对剩余次数、条件调用、原生失败序号和最终响应。[记录](audits/06-04/README.md#http-retry-condition-budget)
- [x] LR-04 原生 HTTP 在单次及总超时都关闭时，`Retry-After` 仍受退避约束。回环实测超预算保留原 429、零等待重试和有限超时内的等待。 [开发记录](audits/06-04/README.md#native-retry-after-without-attempt-timeout)
- [x] LR-04 实测 Telescope 空参数回退到请求中间件改写后的缓冲正文，并在重试中保留非空原始参数。[记录](audits/telescope/README.md#client-request-original-parameters)
- [ ] LR-04：继续核对原生 HTTP 文件重放、multipart 和传输配置；验收 PendingRequest 与 RequestBuilder 的扩展消费路径。
- [x] LR-04：原生 HTTP 客户端支持直接转发 `&UploadedFile`，保留文件名、检测类型及暂存文件生命周期。 [开发记录](audits/06-04/README.md#forward-received-upload)
- [x] LR-04 原生 HTTP 传输配置与 multipart 媒体类型保留底层构造错误。回环及 Fake 复验共享错误、单次请求配置、有效上传及模拟命中。 [开发记录](audits/06-04/README.md#native-http-builder-causes)
- [x] LR-04 验证 HTTP 最终地址在重定向、模拟、错误和事件脱敏路径中的行为。[记录](audits/06-04/README.md)
- [x] LR-04 实测流式 HTTP 客户端的 SSE 分块、断流、空闲超时及累计字节限制。[记录](audits/06-04/README.md)
- [x] LR-04 原生流式拒绝保留原状态与最多 8 KiB 的诊断。真实 TCP 和 Fake 验证超时保留片段、录制一致与成功正文继续串流。 [开发记录](audits/06-04/README.md#native-stream-rejection-diagnostic)
- [x] LR-04 验证 HTTP 总时限、Retry-After 日期和秒数、指数退避及模拟与真实网络行为。[记录](audits/06-04/README.md)
- [x] LR-04 验证未跟随的重定向、HTTP 拒绝分类及 Slack Worker 重试，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04 验证 Placement 路由优先级及邮件、短信、通知提交和回滚行为，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。

#### Worker、调度与恢复

- [x] LR-04 核对 queue:work 文本和 JSON 的主动释放、异常重试和取消批次跳过状态，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：验证损坏载荷不重试、临时查询错误可重试、必需模型缺失时链回调仅执行一次（同步、普通及隔离 Worker）。[派发账本](audits/06-04/lr-04-queue-dispatch.md)
- [x] LR-04：验证冻结时钟下 SQLite Worker 的限流与锁冲突释放延迟，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：验证冻结时钟下 SQLite 普通延迟任务的到期领取，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：实测冻结时钟下的派发、Worker 重试、限流和回拨，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04 核验 RunsJobs 记录与 Worker 实际派发隔离，覆盖释放、失败和成功，见 [队列账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：独立自定义驱动验证枚举分页、取消、错误传播、递归与默认回退，见 [存储账本](audits/06-04/lr-04-storage.md)。
- [x] LR-04：验证签名上传下载保留字面量 %2F、百分号、井号及平台支持的问号，覆盖 mount 和 serve，见 [存储账本](audits/06-04/lr-04-storage.md)。
- [x] LR-04：实测自定义盘长短流、回填失败、跨盘移动保留源文件及 HTTP Range 短流，见 [存储账本](audits/06-04/lr-04-storage.md)。
- [x] LR-04：实测恢复令牌换主竞争、排序规则冲突及等待编号 0，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测 Manager 独立构造、Artisan 与 HTTP 共享存储、并发首次解析及失败重试，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测工作流续租与恢复、零租期竞争和溢出，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测工作流同秒非零租约到期前及到期时的纳秒边界，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测工作流驱动缺失、混合大小写覆盖、并发解析与运行时参数隔离，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测工作流顶层数据库存储、签名恢复路由、冻结时钟及公开与隐藏上下文恢复，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：核对恢复扫描后改期、重试任务晚到、通知与过期租约即时恢复，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测三库同秒改期相差 1 纳秒的领取与恢复边界、步骤重放及表结构，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：三库及内存实测旧定时任务晚到、改期竞争与新排期领取，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测延迟启动和睡眠的提前投递、改期、取消及到期后推进，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测工作流已记录失败时的 Worker 输出、失败表、报告次数、链与批次及存储异常重试，见 [工作流账本](audits/06-04/lr-04-workflows.md)。
- [x] LR-04：实测 TooManyAttempts 的普通及隔离释放时间、异常次数、retry_for 期限和显式失败回调，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：核对异常重试告警、最终失败报告次数、主动释放及 Artisan JSON 和 New Relic 分类，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：核对普通及隔离 Worker 跳过被替代任务、模型缺失的两种策略、链后继与观测状态，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：实测显式删除的 Worker 结果、Artisan JSON、New Relic、任务链、批次与延迟回调，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。
- [x] LR-04：实测隔离进程及失败回调的队列记录 ID 一致性和同步任务空值，见 [派发账本](audits/06-04/lr-04-queue-dispatch.md)。

#### 广播、进程与存储

- [x] LR-04/05：实测 Reverb 100/101 频道、分批签名、重定向拒绝与队列重试，见 [06-04](audits/06-04/README.md)。
- [ ] LR-04/05：验收类型化广播配置、Reverb 端点与超时、代理路径、私有及在线频道授权签名，见 [06-04](audits/06-04/README.md)。
- [x] LR-04：验收进程 run/start 大输出、quietly 回调、超时部分结果和工厂重复读取，见 [06-04](audits/06-04/lr-04-workflows.md)。
- [x] LR-04 原生进程 PID 与替身断言位置。Windows 实测真实子进程的退出后 PID、旧式替身编号隔离及应用回调的调用位置。 [开发记录](audits/06-04/lr-04-workflows.md#native-process-fake-contracts)
- [x] LR-04：实测 macOS 原生进程退出后继承管道、后台任务存活、取消与超时清理、输出回调和流，见 [06-04](audits/06-04/lr-04-workflows.md)。
- [x] LR-04 调度完整命令及别名、缩写拒绝、自定义 schedule: 命令与不同秒级频率锁隔离。 [调度回归](audits/06-05/README.md#rel-v01-scheduler-command-names)
- [x] LR-04 调度类型化事件顺序、锁异常、监听器错误隔离和后台完成命令已通过 Artisan 回归。 [调度记录](audits/06-05/README.md#rel-v01-typed-schedule-events)
- [x] LR-04 任务组环境继承、空列表和不匹配、双运行器分钟选举与旧入口共锁。 [选举记录](audits/06-05/README.md#rel-v01-redis-runner-compatibility)
- [x] LR-04：已有重叠锁的任务保留本分钟选举机会。独立 Artisan 在文件、Redis 和三库缓存通过跨分钟持锁及同分钟接手回归。 [调度选举](audits/06-05/README.md#overlap-before-runner-election)
- [x] LR-04 同步跳过条件遵循调度准入顺序。Artisan 已验证任务、任务组和错误传播。 [同步跳过条件](audits/06-05/README.md#synchronous-skip-order)
- [x] LR-04 广播任务注册、匿名和类型化显示名、三次尝试与退避、Reverb 拒绝及失败清单。 [广播任务](audits/06-04/README.md#rel-v01-reverb-queued-delivery)
- [x] LR-04 即时监听器错误被捕获后仍提交、广播顺序、嵌套事务回滚及队列监听器。 [三库提交时序](audits/06-04/README.md#rel-v01-event-failed-dispatch)
- [x] LR-04：验证读穿盘回填失败报告、暂存清理、范围请求及元数据和流大小限制，见 [存储账本](audits/06-04/lr-04-storage.md)。
- [x] LR-04：通过两个应用和 HTTP 实测 `mount`／`serve` 同名盘隔离、并发解析、旧句柄、延迟等待及签名上传下载。 [磁盘归属验收](audits/03-01/README.md#storage-signed-disk-owner)
- [x] LR-04：集中验收独立存储管理器、读穿盘复制与移动的目标保护和故障路径，见 [存储账本](audits/06-04/lr-04-storage.md)。

#### 邮件、通知与 Slack

- [x] LR-04 同步邮件预览通过真实 HTTP 语言、HTML、纯文本、空正文、无收件人、非法字段和传输隔离验证。发送仍需收件人。 [邮件账本](audits/06-06/README.md#rel-v01-typed-mail-preview-fake)
- [x] LR-04 验证手写邮件只实现 build、单次构建、派生主题与双视图、地址集合、附件、HTTP 响应及断言。 [邮件账本](audits/06-06/README.md#rel-v01-typed-mail-preview-fake)
- [x] LR-04 重新生成三种分段邮件并编译，本机 SMTP 按主题和收件人核对投递。 [生成及投递](audits/06-06/README.md#rel-v01-generated-mail-smtp)
- [x] LR-04 两种通知模板已生成并编译，通过骨架 User 空邮箱、即时发送、入队、独立 Worker、旧门面与已发布模板覆盖。 [生成通知](audits/06-06/README.md#rel-v01-generated-notification-smtp)
- [ ] LR-04：实测类型化通知替身嵌套、跨应用隔离、独立通知宏、邮件短信与 Slack 多接收人、重复渠道、整批地址校验、无效队列、延迟和回滚。
- [ ] LR-04：接续类型化通知派发入口，验收独立渠道宏、加密队列、Slack 路由转换、凭据脱敏、工作区令牌覆盖和缺失路由跳过。
- [ ] LR-04：验收 Slack 类型化按钮、菜单、Markdown 转义、签名和时间窗口、非法表单、动作解码、依赖注入、加密队列与交互回复。
- [x] LR-04 Slack OAuth 链接编码、会话 state 消费、出站表单、令牌与 Webhook 脱敏、拒绝与缺字段。 [安装回调](audits/06-06/README.md#rel-v01-slack-installation-callback)
- [ ] LR-04 实际 Slack 工作区安装须有获准应用、工作区及回调地址。取得授权后核对真实回调、令牌和受控频道送达。 [安装回调](audits/06-06/README.md#rel-v01-slack-installation-callback)
- [x] LR-04 Slack 配置缓存、调试脱敏、无效配置及 Bot/Webhook 超时。 [配置与超时](audits/06-06/README.md#rel-v01-slack-config-timeouts)
- [x] LR-04 独立 Worker 已验证 Slack Bot 和 Webhook 的临时错误、永久拒绝、脱敏、令牌优先级和显式重试覆盖。 [Worker 实测](audits/06-06/README.md#rel-v01-slack-worker-retries)
- [x] LR-04：独立 Artisan Worker 验证邮件和通知邮件的永久拒绝、408/409/429/503、失败记录及通知重试配置覆盖。附件超限沿用 25 MiB 实测，正式供应商按真实服务范围验收。 [重试矩阵](audits/06-06/README.md#rel-v01-mail-worker-retry) · [附件限额](audits/06-06/README.md#remote-attachment-size-limit)
- [x] LR-04：修复远程邮件附件超限仍重试。独立 Artisan Worker 验证 25 MiB 边界、两种超限响应和 503 恢复。[开发记录](audits/06-06/README.md#remote-attachment-size-limit)
- [x] LR-04：保留纯文本直发及托管模板的附件 Content-ID。回环 HTTP 和独立 Artisan Worker 验证 Resend 负载和普通 MIME 分组。[开发记录](audits/06-06/README.md#resend-content-id)
- [x] LR-04：异步邮件预览读取 HTML 实际引用的统一内嵌附件。真实 HTTP 验证路径、URL、重复 ID、缺文件和纯文本。[开发记录](audits/06-06/README.md#deferred-inline-preview)
- [x] LR-04：交错声明 URL、内嵌图和同名文件。预览、解密、独立 Worker、自定义传输、Resend 数组及 MIME 组内顺序均已实测。[开发记录](audits/06-06/README.md#mail-mixed-attachment-order)
- [x] LR-04：统一附件 API 和旧门面已通过混合附件、预览、解密、重复内容 ID、路径内嵌和 Resend URL 内嵌回归。[混合附件](audits/06-06/README.md#mail-mixed-attachment-order) · [HTTP 预览](audits/06-06/README.md#deferred-inline-preview)
- [x] LR-04：无收件人 MIME 已通过附件、邮件头、空正文及投递拒绝回归，同时覆盖多 Reply-To 和仅密送收件人的传输信封。[开发记录](audits/06-06/README.md#mail-mixed-attachment-order)
- [x] LR-04：MIME 日期使用应用时钟。真实 HTTP 复验预览和发送，下载延迟附件后保留已组装邮件的日期。[开发记录](audits/06-06/README.md#mime-application-clock)
- [x] LR-04：实际回环 Resend 验证附件 path 与 content 互斥，503 后 SMTP 收件验证完整 MIME 与 Message-ID。自定义传输及独立 Worker 重试通过，包含显式 Message-ID 和稳定投递键。 [附件及投递标识](audits/06-06/README.md#mail-attachment-https-and-relative-path)
- [x] LR-04：附件 HTTP 夹具已纳入 Rust `mail_notifications`。复用实际 Worker 的重定向拒绝、远端 503、缺失文件与 SMTP 投递，以及混合来源和 25 MiB 限制的实测证据。 [Rust 夹具](audits/06-04/lr-04-queue-dispatch.md#mail-attachment-rust-fixture) · [混合附件与 MIME](audits/06-06/README.md#deferred-mime-provider-receipt) · [附件限额](audits/06-06/README.md#remote-attachment-size-limit)
- [x] LR-04：附件真实 HTTPS 验证信任链与证书主机名拒绝，含凭据 URL 失败且脱敏。真实 HTTP、MySQL、Redis 与 Mailpit 验证上传及应用根相对路径。Resend 托管端下载继续按真实供应商验收。 [本地附件回归](audits/06-06/README.md#mail-attachment-https-and-relative-path) · [真实服务](#external-acceptance)
- [ ] LR-04：验证邮件与通知邮件真实入队、密文篡改、密钥轮换、事务回滚、模板变化、附件读取和重试 ID。
- [x] LR-04：核对 SentMessage 与 DeliveredMessage 的返回契约、邮件头、无 ID 回执及 Telescope 观测。 [投递回执回归](audits/06-06/README.md#lr-04-投递回执迁移)
- [x] LR-04：重建含延迟附件的 MIME 时保留已投递邮件的供应商回执头。Resend 回环复验完整 MIME、回执及投递 ID。[开发记录](audits/06-06/README.md#deferred-mime-provider-receipt)
- [x] LR-04：Email 国际化域名匹配、MIME 与回环 API 一致性、Worker 重试幂等键、独立投递 ID 及回环供应商回执通过。正式供应商验收继续单列。 [本地投递标识](audits/06-06/README.md#mail-attachment-https-and-relative-path) · [真实服务](#external-acceptance)
- [ ] LR-04：验收标签、传输选项排队回放、Resend 模板冲突和故障切换、SES 标签、Message::view 请求隔离、纯文本生成、显式覆盖、Email 传输迁移及附件。
- [ ] LR-04：后台邮件验收覆盖模板失败、无收件人、事务回滚、替身、异步附件错误及关停等待。
- [ ] LR-04：验收邮件按值发送、未等待、事件取消、排队提交与回滚、批量收件人、认证用户、显式邮件器优先级、Worker 回放及密送隔离。
- [ ] LR-04：验证 Mail 整体配置、默认发件人、Jinja mail_logo、队列路由及 MIME/API 国际化地址一致性。
- [x] LR-04 邮件工厂借用参数、JSON 设置、内置驱动替换、并发与取消、Worker 初始化和 Resend 超时、SES v2 回环投递已通过。[邮件器工厂](audits/06-06/README.md#rel-v01-registrar-mail-factory)
- [x] LR-04：SES v2 使用当前邮件头接口。实际 AWS SDK 回环验证邮件器默认选项及逐封邮件覆盖租户、联系人列表和主题。 [开发记录](audits/06-06/README.md#ses-v2-materialized-email-headers)
- [ ] LR-04：验证同驱动多连接的参数隔离、内置连接替换、类型错误、缓存重载和独立 Worker 重建，见 [类型化队列连接迁移](audits/06-04/lr-04-queue-dispatch.md#类型化队列连接迁移)。
- [x] LR-04：验收工作流自定义存储的进程参数、JSON 缓存、独立 Worker 及具名实例隔离，见 [存储参数迁移](audits/06-04/lr-04-workflows.md#自定义存储参数迁移)。
- [ ] LR-04：验证通知队列任务显示名、事务内目标与加密错误、短信退避和 Worker 失败记录，见[邮件与通知账本](audits/06-06/README.md)。
- [x] LR-04 验证类型化邮件记录、嵌套守卫、事务提交与回滚、队列配置错误和延迟附件。 [邮件账本](audits/06-06/README.md#rel-v01-typed-mail-preview-fake)

#### 缓存、日志及服务注册

- [x] 类型化 flexible：验证 memory、独立字符串驱动回退、array、三库和单机 Redis 刷新、memo 双键失效、并发改写、删除、过期、重建、事务回滚和回调失败。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [x] 数据库缓存双键更新等待第二把行锁时，验证首行过期后跳过写入。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [x] 字符串缓存：验证无效 JSON 不切换后端，覆盖批量读取、pull 和 remember 重建。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [x] 故障转移：验证成员运行期替换前后的读写、锁归属、重建链及循环保护。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [x] 类型化缓存：验证具名 memo 句柄跨作用域隔离、写入失效和锁克隆的所有权、续租与释放。[缓存账本](audits/06-04/lr-04-cache-native.md)
- [ ] 待实测客户端 DNS／TLS 与延迟解码、邮件短信拒绝和故障转移、三库 SQL 脱敏和错误码、HTTP 父链路、健康检查、客户端重试、缓存、Redis、命令与调度、同步队列、普通及隔离 Worker 重试、字段过滤、默认关闭、显式提供器、OTLP 自动导出、配置缓存、与 New Relic 组合和失败退出。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)
- [ ] 待实测 HTTP／Artisan／Worker 默认通道切换、缓存重配、堆叠输出独立 span 过滤、分输出后台写入与退出排空、队列满和写入失败、log 门面、自定义层、宿主已有订阅器。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)
- [x] Registrar 路由和中间件。实测多扩展与应用顺序、提前建内核、API 前缀和健康路径覆盖、嵌入资源、冲突、route:list、路由缓存、命令与频道默认值。[装配实测](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-http)
- [x] `db::Migrations` 与 `Registrar::migrations`。三库实测扩展追加、Artisan 状态和回滚、包覆盖规则及测试库构建标识，另验启动阶段重名失败。[三库迁移](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-migrations)
- [x] Registrar::events 和 with_events 的 Provider 启动、显式监听及自动发现顺序、重复发现、队列监听和跨应用隔离。 [事件注册](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-typed-event-order)
- [x] LR-04 使用实际 API 验证自定义缓存工厂的 503 和 Retry-After: 30、普通后端错误的 500 及重试成功路径。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 实测首次读写或加锁超时后工厂只创建一次、并发等待、失败后重试、循环依赖和应用释放。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 验证故障链并发恢复、冷却和事件去重、值错误透传、最后成员失败及锁操作不切换。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 验证 StoreDefinition::config() 替换内置驱动、非序列化 DriverSettings、类型不匹配、配置缓存拒写、JSON 往返、环境覆盖、Redis 锁连接、跨来源故障转移和自定义工厂。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 三库验证数据库缓存配置、亚秒清理间隔、禁用清理、事务内锁可见性、回滚后锁和值的差异及 SQLite 单写者行为。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 验证类型化普通写、批量、计数、清空和 flexible 刷新使同一作用域的 memo 命中与未命中失效，覆盖跨作用域复用与并发读写。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] LR-04 实测 memory 的冻结时钟、过期扫描、清空保锁、克隆共享和计数器，覆盖 CacheManager::store 新旧入口、空名称、维护模式、队列唯一锁及故障转移。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] Registrar::cache 实测字符串 Store、ErasedStore、运行期替换与旧句柄、名称枚举、共用后端的键与锁前缀隔离、旧 extend_value、批量、比较交换、discard、add_to_integer、首次标签访问、记忆缓存、cache:clear --tags、预设锁重试间隔、首次并发操作、工厂重试、循环依赖、故障转移和锁恢复。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [x] Registrar::sessions 与 MemoryStore 通过实际 HTTP 的跨请求复用、登录与退出身份、加密、并发注销、工厂错误和 panic 后重试、时间推进、回收和独立实例隔离。 [会话工厂消费者](audits/00-02/lr-01-macos-skeleton.md#rel-v01-registrar-session-store)
- [x] `Registrar::mail` 首次发送、并发失败、panic 后重试、取消、组合与直接发送共享、清除缓存、Worker 与替身隔离均通过。[邮件器工厂](audits/06-06/README.md#rel-v01-registrar-mail-factory)
- [x] console::commands 程序名、嵌套与跨应用隔离、定义副本、CommandResult 非零退出码及错误传播，含手写 Command、结构体宏注入与动态 ArtisanCommand 模板。 [命令定义](audits/00-02/lr-01-macos-skeleton.md#rel-v01-console-definition-scopes)
- [x] 双参数 with_commands 的配置与覆盖顺序、with_artisan_commands 生成清单、Commands::add、结构体宏、扩展仅发现命令、HTTP 启动冲突、延迟服务与 ArtisanStarting 隔离。 [实测](audits/00-02/lr-01-macos-skeleton.md#rel-v01-command-http-discovery)
- [x] Artisan 同 crate 重名、重复发现、跨 crate 覆盖、显式替换、无效 Clap 定义及注册失败缓存。 [命令发现](audits/00-02/lr-01-macos-skeleton.md#rel-v01-command-discovery-failure)
- [x] 周期任务组内校验、跨组冲突与缺失依赖，嵌套全局参数别名，迁移、填充和密钥生成的前后置 -n 与程序化调用。 [验收](audits/00-02/lr-01-macos-skeleton.md#rel-v01-ticks-global-options)
- [ ] 短信及哈希待实测 SMS_SENDER 优先级、默认发送方、自定义驱动、队列 Worker、bcrypt 边界与执行预算。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)
- [ ] 广播待实测默认连接、未注册驱动、普通与类型化事件分别覆盖连接和队列、立即广播及 Worker 投递。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)
- [ ] 邮件及 Pennant 待实测组合邮件器、自定义传输、队列优先级与 Worker、功能表跨组覆盖和存储错误。 [开发记录](audits/00-02/lr-01-macos-skeleton.md)
- [x] LR-01／LR-04 缓存启动在 `booted` 后校验默认存储和驱动。HTTP 读写与 MySQL／Redis 下的 Artisan 启动、隔离锁及迁移回归通过。[缓存启动回归](audits/06-04/lr-04-cache-native.md#default-cache-startup-check)
- [ ] 最终组合复验缓存启动校验与故障转移链。具名缓存默认项、自定义工厂和会话的大小写匹配、memory 跨请求开发回归分别见 [缓存启动](audits/06-04/lr-04-cache-native.md#default-cache-startup-check)和[驱动名解析](audits/00-02/lr-01-macos-skeleton.md#session-driver-name-case)。
- [x] 工作流拒绝数组形式的配置段。实际 Artisan Worker 和 HTTP 惰性解析均已回归。 [开发记录](audits/06-04/lr-04-workflows.md#workflow-config-object)
- [x] 工作流在 `booted` 后校验服务注册器提供的存储配置。HTTP、Artisan 和 Worker 开发回归通过。 [开发记录](audits/06-04/lr-04-workflows.md#registrar-final-workflow-config)
- [x] 搜索、队列和工作流通过最终启动配置回归。自定义驱动注册与首次按需解析、配置错误分类、Artisan 与 Worker 启动均有实际消费者。 [启动校验](audits/00-02/lr-01-macos-skeleton.md#search-workflow-booted-settings) · [当前定向复验](audits/02-04/README.md#search-runtime-cached-consumers)

#### 事件、队列驱动与其他公开契约

- [x] 搜索队列同步通过事务回滚、派发失败恢复、零等待窗口去重、同步连接、长窗口和独立进程 Worker。 [开发记录](audits/06-04/lr-04-workflows.md)
- [x] 搜索自动同步通过普通保存、计数器、静默范围、回滚、软删除恢复与独立 Worker。 [开发记录](audits/06-04/lr-04-workflows.md)
- [x] 模型生命周期事件、无监听器替身、显式事务派发、嵌套回滚、空更新、删除和独立 Worker 缺行处理。 [三库回归](audits/06-04/lr-04-workflows.md#rel-v01-model-fake-commits)
- [x] LR-04 Windows 在构造队列截止时间后先核实亚毫秒精度，Redis 首次派发和链式后继均向上取整。 [Redis 延迟](audits/06-04/lr-04-queue-dispatch.md#rel-v01-redis-absolute-precision)
- [x] LR-04 三库绝对重试期限和原错误，Redis 并发重试的唯一派发及失败保留，MySQL 和 Redis 独立 Worker 上下文恢复。 [重试验收](audits/06-04/lr-04-queue-dispatch.md#rel-v01-jan-worker-retries)
- [x] 类型化队列监听器的事件级 at_dispatch 与连接级 after_commit 分别生效。三库已验提交、回滚及独立 Worker。 [事件账本](audits/06-04/lr-04-workflows.md#rel-v01-queued-dispatch-commit)
- [ ] storage 默认盘和具名盘已接入限量读取、JSON、路径、本地增量列举、S3 目录、文件流、元数据、跨盘传输、上传、签名 URL、HTTP 文件响应、原生范围读取、manager、build 和配置总入口，默认及显式挂载、读穿盘和自定义流元数据已接入，FakeDisk 与 ManagedCloudDisk 已开发，已接入应用路由优先、最长挂载前缀和严格到期秒校验，待集中验收。 [开发记录](audits/06-04/lr-04-storage.md)
- [x] FakeDisk 的 HTTP 上传、挂载下载、跨应用隔离、重复安装和首次解析后拒绝已通过 Windows x64 的独立消费者。 [假磁盘验收](audits/06-04/lr-04-storage.md#fake-disk-http-consumer)
- [x] ManagedCloudDisk 的托管配置、配置缓存、独立 S3 对象读写、私有读取保护与真实签名上传下载已通过本机消费者。正式托管服务随外部权限验收。 [本机托管磁盘验收](audits/06-04/lr-04-storage.md#managed-disk-local-s3)
- [ ] 类型化缓存读写、计数器、flexible、锁及取消时等待事务提交、cache:prune、数据库自动清理及毫秒过期已接入，待集中验收。 [开发记录](audits/06-04/lr-04-cache-native.md)
- [ ] Queue 总入口、数据库、Redis、批次、失败任务、SQS 与 Cloud 设置已开发，待集中验收。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)
- [ ] 队列自定义连接设置、异步工厂、启动检查、清空与类型投影已接入，待验收独立扩展与 Horizon。 [开发记录](audits/06-04/lr-04-queue-dispatch.md)
- [x] Windows x64 三库提交后派发、保存点、独立 Worker 与调度器借用任务的目标及调用位置通过定向验收。事务回调的错误签名单列于 LR-03。[验收记录](audits/06-04/lr-04-queue-dispatch.md#借用任务的派发时机与事务边界)
- [x] 队列启动配置与重复注册在 Windows x64 已通过类型化入口、HTTP、Artisan 和独立 Worker 定向验收，含 booted 最终配置和自定义驱动。[验收记录](audits/06-04/lr-04-queue-dispatch.md#队列启动配置与重复注册)
- [x] 三库已验普通超时的重试、任务与链终态回调、独立 Worker 退出后嵌套批次的超时类型及时限恢复。[超时验收](audits/06-04/lr-04-queue-dispatch.md#类型化超时与嵌套批次恢复)
- [x] Windows x64 三库已验绝对与相对重试期限、限流等待、主动释放、异常次数，以及失败记录、任务回调、链尾跳过和批次结果。[重试验收](audits/06-04/lr-04-queue-dispatch.md#2026-12-19-绝对重试期限与失败结算)
- [x] 类型化派发的 SQS FIFO 与标准队列请求通过本机协议验收，托管服务按外部组合另验。[SQS 请求](audits/06-04/lr-04-queue-dispatch.md#sqs-类型化派发)
- [x] Windows x64 三库及 Redis 已验类型化任务硬超时的执行进程回收、失败回调和重启无重复消费。[硬超时验收](audits/06-04/lr-04-queue-dispatch.md#类型化任务硬超时与重启)
- [x] Windows x64 独立任务批量派发已验 HTTP、QueueFake、三库、Redis、独立 Worker 和 SQS 回环部分拒绝。事务内单条与批量派发均保留派发时的上下文。[验收记录](audits/06-04/lr-04-queue-bulk.md)
- [x] Windows x64 三库已验自定义驱动默认 `bulk` 的部分写入、事件顺序和确认后监听器失败，Horizon 已验 Redis 批量写入与任务链。[验收记录](audits/06-04/lr-04-queue-bulk.md#默认批量写入与入队事件)
- [ ] 托管 SQS、跨主机及最终制品按交付组合复验批量派发。[接续范围](audits/06-04/lr-04-queue-bulk.md)
- [x] 队列状态计数及过期租约分类已在 Windows x64 通过三库和 Redis 的 HTTP、Artisan 及独立 Worker 验收，SQS 估算标记通过本机协议夹具。[验收记录](audits/06-04/lr-04-queue-sizes.md)
- [ ] 追踪跨度。托管监控摄取与最终制品转 LOG-S01，复用本地字段及协议证据。 [阶段证据](audits/todo-2026-12-16.md#记录-1127)

- [ ] **Context**。原生类型化数据、公开及隐藏字段和捕获作用域通过实际 HTTP、日志和任务消费者及三语验收。`once` 和 `once_for` 通过 HTTP、应用作用域、并发等待、错误缓存及取消和 panic 重试。属性宏和捕获变量编译负例已通过。Application::scope 独立生命周期、HTTP 作用域切换、数据库默认连接和 RunsJobs 回归已通过。跨应用、独立 Artisan／SQLite Worker 已实测。应用部件的实际公开入口、最终平台组合和 macOS 复验仍待完成。 [原生 Context 验收](audits/06-04/lr-04-workflows.md#原生-context-数据与作用域)
- [ ] macOS 与候选制品复验 Strings、Decimal、Lottery，短信真实账号转 P3-01、驱动组合转 P0-06。见[服务实测](audits/todo-2026-12-16.md#服务与平台复验)。

- [x] Time。`Sleep::until` 复用应用时钟，实际 HTTP 核对独立应用冻结时间、亚秒期限和过期回零。 [绝对等待回归](audits/07-01/README.md#absolute-sleep-clock)
- [ ] Time。核对其余时间参数与外部缓存驱动，补适用平台回归。 [阶段证据](audits/todo-2026-12-16.md#记录-1153)
- [x] Windows x64 三库已验定时工作流领取后存储报错、原通知自动重试、已完成步骤重放、重复唤醒及进程中断后双 Worker 接管。[验收记录](audits/06-04/lr-04-workflows.md#定时推进在领取后发生存储故障)
- [x] Windows x64 三库实测存储故障阻断租约释放、持有期延后投递、到期接管和新排期丢失投递后的恢复扫描。[验收记录](audits/06-04/lr-04-workflows.md#租约释放失败与新排期丢失投递)
- [x] WSL2 三库实测定时唤醒写入后丢失确认，覆盖恢复预演、实际补派、旧通知与重复通知以及独立 Worker 消费后的终态稳定性。[验收记录](audits/06-04/lr-04-workflows.md#workflow-wakeup-acknowledgement)
- [x] 持久化 Workflow 在 Windows x64 默认配置下完成签名恢复、Artisan 运维、替身和独立 Worker 验收。 [工作流复验](audits/06-04/lr-04-workflows.md#rel-v01-jan-workflow-consumers)
- [ ] 持久化 Workflow 接续剩余队列公开契约、交付组合、跨主机与最终平台复验。[阶段证据](audits/todo-2026-12-16.md#记录-1154)

### 5. LR-05 可选扩展

**依赖与范围**。依赖 LR-01 的包发现与资源发布。分别用 LR-02 的身份和 HTTP、LR-03 的模型和搜索、LR-04 的上下文和广播／队列契约支撑相应包。第一轮处理 Reverb、Scout、Pennant、Socialite，其余扩展按[专项优先级](#专项开发优先级)及各自账本收口。

**验收标准**。逐包核对公开类型、配置和消费者，验证 feature 关闭、单独和相关组合启用，检查资源发布、配置缓存及迁移。从 HTTP、Artisan、Worker 或协议客户端运行适用路径，覆盖鉴权失败、状态隔离、错误传播和恢复；保留外部服务未验项。

- [x] LR-05：Windows 包内回归和候选 Linux Redis 多节点均验证缺失统计回复。带 `info` 发布在等待超时后返回 503，已发布事件仍送达，恢复后返回完整统计。 [Redis 多节点](audits/08-02/README.md#rel-v01-16b3311bd-reverb-redis)
- [x] LR-05：验证本地和 Redis 双节点的用户连接终止，覆盖未订阅的登录连接、仅有在线频道成员身份的连接，以及用户和应用隔离。 [Redis 多节点](audits/08-02/README.md#rel-v01-16b3311bd-reverb-redis)
- [x] LR-05：实际 Redis 双节点验证订阅超时清理和重试、最后退订后的跨节点计数，以及旧退订在新订阅完成后执行的竞争。 [Redis 客户端超时](audits/08-02/README.md#redis-configured-timeout) · [订阅竞争](audits/08-02/README.md#rel-v01-fa485da85-presence-races)
- [x] LR-05：实际 Redis 双节点验证续租期间同连接重新订阅，旧结果晚到后新租约仍有效，当前租约过期时仅关闭目标连接。 [续租竞争](audits/08-02/README.md#rel-v01-fa485da85-presence-races)
- [x] LR-05：`only_latest_presence_join_can_acknowledge_once` 已通过。实际 Redis Pub/Sub 的旧确认延后至新订阅完成后送达，客户端只收到当前订阅的一次确认。 [订阅竞争](audits/08-02/README.md#rel-v01-fa485da85-presence-races)
- [x] LR-05：Windows 通过 `presence_resubscription_replaces_the_signed_member`。候选 Linux Redis 双节点核对成员身份切换，并以新身份转发客户端事件的 `user_id`。 [Redis 多节点](audits/08-02/README.md#rel-v01-16b3311bd-reverb-redis)
- [x] LR-05：Reverb `transport`、`channels` 和候选 Linux Redis 双节点均保留客户端 JSON 类型与 REST 字符串，复验节点本地缓存缺失和缓存重放。 [Redis 多节点](audits/08-02/README.md#rel-v01-16b3311bd-reverb-redis)
- [x] LR-05：真实 WebSocket 通过 164 字符订阅边界、超长拒绝后同连接继续订阅，以及 4001、4009、4004 消息与关闭帧顺序。 [候选 Windows 协议回归](audits/08-02/README.md#rel-v01-16b3311bd-reverb-windows)
- [x] LR-05：候选停服后按序收到两批共 20 条消息和关闭帧。实际测试发现并通过 `cancelled_writer_releases_active_count` 与 `slow_writer_yields_its_turn`。 [候选 Windows 协议回归](audits/08-02/README.md#rel-v01-16b3311bd-reverb-windows)
- [x] LR-05：候选 Linux 镜像的两个并发 WebSocket 消费者均按序收到两批共 20 条签名发布消息。 [实际 WebSocket](audits/06-04/README.md#reverb-direct-tls-linux)
- [x] LR-05：实际 Linux 制品验证慢连接达到约 10 秒写入超时后清理，其他连接保持投递。单连接关停排空和内部写入调度已通过。 [慢连接实测](audits/08-02/README.md#rel-v01-fa485da85-backpressure) · [候选 Windows 协议回归](audits/08-02/README.md#rel-v01-16b3311bd-reverb-windows)
- [x] LR-05：实际 Linux 制品验证标准错误阻塞下的 WebSocket、REST 投递和用户频道脱敏。原生 Windows x64 通过 `debug_log_skips_formatting_when_unavailable`。 [慢诊断输出实测](audits/08-02/README.md#rel-v01-fa485da85-backpressure)
- [x] LR-05：候选 Linux Release 的独立及托管模式均拒绝无效应用配置，退出 1 且保留凭据脱敏。 [启动与退出](audits/08-02/README.md#rel-v01-16b3311bd-reverb-start)
- [ ] LR-05：候选 Linux Release 实测独立进程文件软上限提升，两种模式均提前拒绝非法主机名。macOS 目标实机继续按相同入口复验。 [启动与退出](audits/08-02/README.md#rel-v01-16b3311bd-reverb-start)
- [x] LR-05：Windows Cargo 命令测试检查捕获输出时的退出码 1。候选 Linux 独立制品接受 `reverb:restart`，命令及监听进程均退出 0。 [启动与退出](audits/08-02/README.md#rel-v01-16b3311bd-reverb-start)
- [x] LR-05：三库验证 Socialite 提供商借用列表的 IN、NOT IN 与空列表，以及自定义名称的绑定和读回。 [查询账本](audits/02-04/README.md#rel-v01-provider-lists-and-savepoints)
- [x] LR-05 Pennant 数据库并发修复已通过三库实测，覆盖损坏 JSON、丰富值类型变化、先写入的有效值及旧门面解码错误。 [冲突值修复](audits/02-04/README.md#pennant-concurrent-value-repair)
- [x] LR-05 Pennant 的外部特性名在共享页面批量读取时排序去重，通过自定义存储、HTTP 和 Blade 验证独立作用域的值。 [开发记录](audits/pennant/README.md#external-feature-batch)
- [x] LR-05：Redis 连接管理器应用配置的命令超时。实测未订阅连接、多频道去重、最后退订、在线订阅确认时机和成员查询错误体。 [Redis 客户端超时](audits/08-02/README.md#redis-configured-timeout)
- [x] LR-05：真实签名发布实测 400、422、批量错误索引及整批零投递。 [Redis 客户端超时](audits/08-02/README.md#redis-configured-timeout)
- [x] LR-05：实测签名时效正负 600 秒边界、成员多连接断开、跨应用隔离和 Redis 两节点清理。 [Redis 客户端超时](audits/08-02/README.md#redis-configured-timeout)
- [x] LR-05：候选 Linux 镜像实测文本与二进制混合限流、控制帧刷新心跳、握手重发、4301 及 4201 后关闭，以及心跳超时后从在线频道移除成员。 [实际 WebSocket](audits/06-04/README.md#reverb-direct-tls-linux)
- [ ] LR-05：验收 Reverb 来源匹配、重复订阅与退订、Redis 在线频道、限流窗口和终止选项，见 [06-04](audits/06-04/README.md)。
- [x] LR-05：候选 Linux x86_64 镜像的 Reverb 直接 TLS 通过两种启动模式、独立与合并 PEM、错误密钥、慢握手、HTTPS 发布、WSS 订阅、SIGTERM、配置发布和默认关闭组合。正式环境随部署矩阵验收。 [直接 TLS](audits/06-04/README.md#reverb-direct-tls-linux)
- [x] LR-05：Windows x64 的 Rust 和 Nginx 两套 TLS 代理通过真实浏览器的 Reverb／Pusher 频道、签到、Artisan 投递、重连及客户端证书拒绝路径。 [候选 Windows 协议回归](audits/08-02/README.md#rel-v01-16b3311bd-reverb-windows)

- [ ] Scout。保留三库及本地协议证据，补授权 Turbopuffer 与 Algolia 实测。 [阶段证据](audits/todo-2026-12-16.md#记录-1164)
- [ ] Pennant 类型化特性。按交付组合核对公开契约与已有测试的覆盖范围，保留已通过的存储、守卫和注入证据。 [阶段证据](audits/todo-2026-12-16.md#记录-1165)
- [ ] **Socialite**。普通与 Inertia 跳转、类型化配置及 OAuth2 核心流程已通过实际应用入口验收。原生 Google／Microsoft OIDC 与 `Tokens::id_token` 已通过 HTTP 路由和签名回调。原生测试替身已验收跳转、回调、取消、应用隔离和释放恢复。加密令牌通过实际 OAuth2 回调写入及三库读回验收。真实供应商登录待测试账号。 [令牌加密持久化验收](audits/02-04/README.md#lr-05-socialite-令牌加密持久化) · [原生测试替身验收](audits/02-04/README.md#lr-05-socialite-原生测试替身) · [原生 OIDC 验收](audits/02-04/README.md#lr-05-原生-google-与-microsoft-oidc) · [原生授权验收](audits/02-04/README.md#lr-05-socialite-原生-oauth2-授权与回调) · [跳转验收](audits/02-04/README.md#lr-05-socialite-的-inertia-授权跳转) · [配置验收](audits/02-04/README.md#lr-05-socialite-类型化-oauth-客户端配置) · [供应商名称验收](audits/02-04/README.md#lr-05-socialite-的类型化供应商名称)

### 6. LR-06 三语文档与交付准备

- [ ] **LR-06 逐章契约与示例**。随 LR-01 至 LR-05 逐项记录实际行为，对照 v0.3.0 的 68 个入口核对等价性和缺口。最终交付组合依赖适用批次闭合。

- [x] 三语测试入门 18 个 Rust 片段和正文命令已验，覆盖 Windows x64 原生并行进程、失败状态、Artisan 生成和 Cargo 发现。 [测试入门实测](audits/laravel-rust-navigation.md#lr06-testing-getting-started-examples)
- [x] 三语容器、进程及限流全章 114 个 Rust 片段与 Windows 或 Docker Linux 的通过记录逐段匹配。 [现有消费者对账](audits/laravel-rust-navigation.md#lr06-container-process-and-limiter-coverage)
- [x] 三语前端全章 33 个 Inertia Rust 片段通过 Windows x64 应用内核或广播消费者。三语站点双前缀通过，真实 Reverb、SSR 和原生 CSRF 沿用专项回执。 [前端示例实测](audits/laravel-rust-navigation.md#lr06-inertia-guide-examples)
- [x] 三语 Vite 全章 15 个 Rust 与六个 Blade 片段通过实际服务、模板及双前缀站点。覆盖生产与热模式、字体、预取和宏。 [Vite 示例实测](audits/laravel-rust-navigation.md#lr06-vite-guide-examples)
- [x] 三语安装与部署全章 57 段命令及配置与冻结候选逐段对账。独立程序补验重载、配置缓存与保留应用缓存，Compose 配置及双前缀站点通过。 [安装与部署实测](audits/laravel-rust-navigation.md#lr06-installation-deployment-examples)
- [x] 三语本地化 57 个 Rust、三个 Blade 和九个 JSON 片段有消费者证据。修正路由注册示例，补验语言选择、翻译加载、SQLite 刷新及独立 Artisan。 [本地化示例实测](audits/laravel-rust-navigation.md#lr06-localization-guide-examples)
- [x] 三语升级与目录结构补验目标文档定位、两项失败、SQLite 标量读取、启动钩子以及 Artisan 调度执行。制品回滚沿用冻结候选。 [升级与启动契约](audits/laravel-rust-navigation.md#lr06-upgrade-structure-contracts)
- [x] 三语 Redis 和控制台全章。Redis 15 个 Rust 及三个集群 JSON 片段通过单机和三节点，控制台六个 Rust 片段通过实际 Artisan。HTTP 客户端 27 个 Rust 片段摘要与先前实测一致。 [Redis 与控制台](audits/laravel-rust-navigation.md#lr06-redis-and-console-testing-examples) · [HTTP 客户端](audits/laravel-rust-navigation.md#lr06-http-client-examples)
- [x] 三语 HTTP 测试全章 57 个 Rust 片段通过应用内核，覆盖请求、Cookie、上传、失败流、身份与会话、签名重定向、视图及 Inertia 局部重载。 [HTTP 测试全章](audits/laravel-rust-navigation.md#lr06-http-testing-guide-examples)
- [x] 三语数据库测试与替身全章 63 个 Rust 片段有实际消费者，实测托管 MySQL 恢复和多连接隔离，以及三库的适用测试入口。五个测试子章节合计 144 个 Rust 片段有运行证据。 [数据库测试与替身](audits/laravel-rust-navigation.md#lr06-database-testing-and-mocking)
- [x] 三语查询指南全章 141 个 Rust 片段及 85 项实际消费者通过，覆盖五库适用的读取、写入、检索、绑定和锁。三语站点双前缀通过。 [读取及条件](audits/laravel-rust-navigation.md#lr06-query-builder-read-examples) · [检索及写入](audits/laravel-rust-navigation.md#lr06-query-builder-write-examples)
- [x] 三语数据库入门全部 72 个 Rust 片段完成逐项核对，三库及实际 Artisan 共 53 项通过。连接管理的具名迁移、连接替换和关闭亦有三库证据。 [数据库入门示例](audits/laravel-rust-navigation.md#lr06-database-guide-examples) · [连接管理证据](audits/laravel-rust-navigation.md#lr06-database-connection-lifecycle)
- [x] 三语模型序列化和门面共 21 个 Rust 示例通过实际消费者，覆盖模型响应、字段可见性、作用域、回调及服务单例。 [序列化与门面证据](audits/laravel-rust-navigation.md#lr06-model-serialization-and-facades)
- [x] 三语 Eloquent 集合全章 42 个 Rust 片段及三库十二项消费者通过。修复声明式模型的延迟聚合，保留既有字段并同步计数、存在性和求和。 [集合示例](audits/laravel-rust-navigation.md#lr06-eloquent-collection-guide-examples)
- [x] 三语 Eloquent 属性转换全章 66 个 Rust 片段及三库 21 项消费者通过，覆盖值对象、编解码、存储类型及类型化凭据。三语站点双前缀通过。 [属性转换示例](audits/laravel-rust-navigation.md#lr06-eloquent-attribute-casts-guide-examples)
- [x] 三语 Eloquent 入门的模型声明与读取 57 个 Rust 片段及三库 21 项消费者通过，覆盖具名连接、生成列、刷新和显式事务。 [模型声明与读取](audits/laravel-rust-navigation.md#lr06-eloquent-getting-started-reads)
- [x] 三语 Eloquent 入门的实例写入与钩子 24 个 Rust 片段及三库十二项新增消费者通过，覆盖默认值、工厂、拒绝和批量保存。 [实例写入与钩子](audits/laravel-rust-navigation.md#lr06-eloquent-getting-started-model-writes)
- [x] 三语 Eloquent 入门共 144 个 Rust 片段、三库 54 项消费者全部通过，涵盖关系写入、观察者、事务与实际数据库 Worker，修正联结更新和作用域示例。 [完整章节验收](audits/laravel-rust-navigation.md#lr06-eloquent-getting-started-guide-examples)
- [x] 三语 Eloquent 关系的声明与穿透读取共 30 个 Rust 片段及三库九项消费者通过，覆盖默认模型、父级缓存、择一及穿透查询。 [关系声明与读取](audits/laravel-rust-navigation.md#lr06-eloquent-relationships-intro-examples)
- [x] 三语 Eloquent 多态关系、路径及聚合共 42 个 Rust 片段及三库 15 项新增消费者通过，覆盖类型化关联、动态继承、通配别名及延迟聚合。 [多态与路径实测](audits/laravel-rust-navigation.md#lr06-eloquent-relationships-morph-filters)
- [x] 三语 Eloquent 绑定查询与预加载共 51 个 Rust 片段及三库 15 项新增消费者通过，修正声明式穿透查询的返回类型。 [绑定查询与预加载](audits/laravel-rust-navigation.md#lr06-eloquent-relationships-bound-eager)
- [x] 三语 Eloquent 嵌套预加载与列投影共 33 个 Rust 片段及三库六项新增消费者通过。评论投影保留关联匹配键 `post_id`。 [嵌套投影](audits/laravel-rust-navigation.md#lr06-eloquent-relationships-nested-projections)
- [x] 三语 Eloquent 关系全章 324 个 Rust 片段、三库 81 项实际消费者通过，补齐中间表、类型化键、游标批次与时间戳触碰。 [关系全章验收](audits/laravel-rust-navigation.md#lr06-eloquent-relationships-guide-examples)
- [x] 三语 Eloquent 工厂全章 462 个 Rust 片段及三库 51 项消费者通过，覆盖批量状态、具名播种、关联复用、中间表和地区格式。 [工厂全章实测](audits/laravel-rust-navigation.md#lr06-eloquent-factories-guide-examples)
- [x] 三语 API Resource 全章 39 个 Rust 片段通过 SQLite 与 MySQL HTTP 验收。补验普通包装、分页、Pivot、JSON:API 模型与映射、关系和应用级配置。 [API Resource 实测](audits/laravel-rust-navigation.md#lr06-eloquent-resource-response-examples)
- [x] 三语扩展开发的三个编译期资源示例通过 HTTP，验证命名空间、GET／HEAD、ETag、缺文件及应用覆盖。 [扩展资源示例](audits/laravel-rust-navigation.md#lr06-compiled-package-assets)
- [x] 三语迁移指南全章 195 个 Rust 片段、116 项实际消费者通过。覆盖迁移注册、生产禁令、快照、表列变更、索引、外键和事件，使用 SQLite、MySQL、PostgreSQL、MariaDB 及 SQL Server 的适用方言。 [迁移运行](audits/laravel-rust-navigation.md#lr06-migration-registration-and-execution) · [三语 Schema 示例](audits/laravel-rust-navigation.md#lr06-migration-schema-guide-examples)
- [x] 三语数据库播种章节全部 18 个 Rust 片段通过摘要核对及三库 Artisan 实测，覆盖具名连接、编译期发现、工厂和事件抑制。 [播种账本](audits/laravel-rust-navigation.md#lr06-seeding-guide-examples)
- [x] 三语控制器章节 60 个 Rust 示例及 Artisan 生成命令均有消费者证据。修正基础分发回调的返回类型，补验单动作、浅层路由和作用域绑定。三语站点双前缀通过。 [控制器账本](audits/laravel-rust-navigation.md#lr06-controller-guide-examples)
- [x] 三语验证章节剩余 195 个 Rust 示例通过，合计 246 个 Rust 示例覆盖全章。六份 Blade 与三份语言文件示例也通过 Web 渲染和实际 422 响应。修复类型化 ULID 接受溢出输入，修正表单请求注册签名的三语示例。 [完整目录证据](audits/laravel-rust-navigation.md#lr06-validation-rule-catalog)
- [x] 三语 URL 章节 33 个 Rust 及三个 Blade 示例全部有实际消费者证据。补验模型和处理器链接、签名失败、请求级默认值、动作与嵌入资产。 [三语 URL 示例](audits/laravel-rust-navigation.md#lr06-url-guide-examples)
- [x] 三语分页与服务提供者全部 51 个 Rust 示例通过。隔离 SQLite、HTTP 和 Blade 验证分页关系、游标和链接，修正分页视图返回类型。服务提供者通过注册、首个请求及事件触发消费者。 [分页与 Provider 证据](audits/laravel-rust-navigation.md#lr06-pagination-and-providers)
- [x] 三语生命周期和限流全部六个 Rust 示例通过实际 Windows HTTP 与隔离应用。验证启动失败的健康状态、额度耗尽和恢复。 [生命周期与限流示例](audits/laravel-rust-navigation.md#lr06-lifecycle-rate-limiting)
- [x] 三语视图的全部 Rust 示例及 Provider 启动共享数据通过本机实测。包含框架修复的候选按 REL-V01 重新冻结并复验。 [本机视图消费者](audits/laravel-rust-navigation.md#lr06-view-examples)
- [x] 三语配置的全部 Rust 示例及配置、URL 指南的双前缀浏览器回归通过。Windows 文件维护模式的并发与错误恢复已通过源码回归。 [配置及站点证据](audits/laravel-rust-navigation.md#lr06-configuration-and-handler-urls) · [维护模式专项](audits/00-02/lr-01-macos-skeleton.md#rel-v01-windows-maintenance-file)
- [x] 核对固定索引的全部 68 个章节，222 个三语目标和 113 条本地消费者证据链接通过。各章其余示例和目标部署按原账本跟踪。 [完整三语导航账本](audits/laravel-rust-navigation.md)
- [x] 从三语正文执行字符串、辅助函数、并发和测试替身的 108 项示例及两项补充契约探针，修正借用、应用时区与会话清理抽样说明。站点双前缀通过。 [实测示例账本](audits/laravel-rust-navigation.md#lr06-utilities-examples)
- [x] 直接执行容器全部 87 个三语示例及 Context、Prelude、Artisan、限流、URL 和进程的 51 个示例。 [容器与入口示例](audits/laravel-rust-navigation.md#lr06-container-and-entry-examples)
- [x] HTTP 客户端三语各九个 Rust 示例通过回环 HTTP、HTTPS、WebSocket 或替身消费者。正式 `wss://` 地址按部署范围单独验收。 [HTTP 客户端示例](audits/laravel-rust-navigation.md#lr06-http-client-examples)
- [x] 使用冻结应用骨架执行三语应用测试、SQLite 和 HTTP 正文示例，共 45 项。Faker 实例的 `reseed` 已在三语修正并复验。 [应用测试示例](audits/laravel-rust-navigation.md#lr06-application-test-examples)
- [x] 三语 HTTP 响应章节中的构造、原生及自定义响应、Blade、HEAD、流式 JSON 与 SSE 共 48 项通过真实 HTTP 内核。 [HTTP 响应示例](audits/laravel-rust-navigation.md#lr06-http-response-examples)
- [x] 三语响应余下 75 项及会话与 CSRF 21 项通过 HTTP 内核，响应章节全部 123 个 Rust 示例已有运行证据。会话缓存前置配置已补充，修订站点通过双前缀验收。 [响应与会话实测](audits/laravel-rust-navigation.md#lr06-response-and-session-followup)
- [x] 三语中间件与异常全部 87 个 Rust 示例实测通过。异常替身直接核对原始错误，超时取消沿用专项证据。 [中间件与异常正文示例](audits/laravel-rust-navigation.md#lr06-middleware-and-errors)
- [x] 三语 HTTP 请求、路由全部 144 个 Rust 示例及额外主机契约通过。修正请求头与显式 HEAD 示例并通过双前缀页面验收。 [请求与路由实测](audits/laravel-rust-navigation.md#lr06-requests-and-routing)
- [x] 三语缓存 60 个 Rust 示例及 51 个类型化验证示例通过。关联 LR-02 的 17 个 Cargo 目标通过 110 项。 [缓存和验证消费者](audits/laravel-rust-navigation.md#lr06-cache-and-validation)
- [x] 三语日志 36 个 Windows 适用的正文示例通过，含实际文件、HTTP 和回环 UDP。Unix Datagram 和 Pail 沿用专项证据。 [日志示例](audits/laravel-rust-navigation.md#lr06-logging-examples)
- [x] 三语事件全部 18 个 Rust 示例通过，实际生成的监听器编译后从 Artisan 列出。具名广播与事件替身通过。 [事件示例](audits/laravel-rust-navigation.md#lr06-event-examples)
- [x] 三语 Unix Shell、伪终端和信号的 12 个例子在 Linux x86_64 容器实际运行。Windows 延迟回调和 Artisan 交互提示另验六项。九份修订指南接入冻结 39 库 Rustdoc，双前缀三语浏览器通过。 [生命周期与 Rustdoc 集成](audits/laravel-rust-navigation.md#lr06-process-lifecycle-and-rustdoc)
- [x] 核对固定版的上游发行记录、升级指南、CI 客户端和骨架依赖变更。现行路径依赖与三语升级沿用已有消费者证据。 [固定版差异账本](audits/laravel-rust-v030-delta.md#框架发布差异)
- [x] 核对骨架的模型排序、测试身份及模型填充示例。Windows x64 默认组合与真实 MySQL、PostgreSQL 的消费者通过。 [集中验收](audits/rel-v01-msrv.md#rel-v01-16b3311bd-windows-consumers)
- [x] Windows x64 通过三语的 255 个 Artisan 示例、表单请求及自定义规则生成发布和实际 HTTP 消费者。 [教程验收](audits/testing-rust.md#windows-artisan-tutorials)

- **验收标准**。简中、繁中和英文的章节、命令、配置与支持边界一致。运行相关教程与生成模板，完成三语内容、链接、站点构建和浏览器检查；固定提交、锁文件、目标和 feature 后进入 [REL-V01](#平台与发布条件)。

- **链接和消费者证据**。历史 67 章的三语目标和 v0.3.0 新增的 Upgrading 入口均已核对。浏览器 scope 检查在两个站点前缀中核对正文指向导航章节的片段。逐章账本已补入框架启动、HTTP、认证、数据库、模型、队列、观测、扩展和通讯等范围的实际消费者。最新十二章覆盖开发环境、目录、日志、追踪、扩展、限流、WebSocket、授权、加密、哈希和字符串。剩余契约与示例继续核对。 [三语导航账本](audits/laravel-rust-navigation.md)

## 待认领的缺口

以下为跨批协调入口。接手前核对[当前交接](current.md)、并行改动与专项负责人，登记实际承接范围，避免重复认领。

| 待认领范围 | 接手入口 |
| --- | --- |
| LR-01 之后的对齐工作 | [LR-01 至 LR-06](#laravel-rust-对齐开发与接续)。LR-01 P0 至 P2 的当前平台验收已记录。LR-02 及以后以实际交接、账本和工作区为准。 |
| 最终快照、发布回归与目标平台 | [REL-V01、Windows 矩阵与分发](#平台与发布条件)，结合已验制品确认剩余真机路径。 |
| 剩余真实供应商及正式部署条件 | [真实服务验收](#external-acceptance)与[供应商专用能力](#供应商专用能力)，按授权身份、目标环境及协议逐项复验。 |

## 专项开发优先级

同一优先级内按实际依赖安排，各专项沿用既有编号与验收清单。需要真实账号、跨主机环境或发布制品的项目可先完成本地可控路径。

| 优先级 | 专项与依赖 | 验收标准 |
| --- | --- | --- |
| 最高 · 共享接缝 | **WH-00 Webhook**。先收口可供内容审核使用的可靠接收，再推进剩余发送与运维。依赖 HTTP／签名、数据库、队列、锁和 Storage。 | 按 WH-V01 至 WH-V27 关闭适用项。HTTP、Artisan、独立 Worker 与 Scheduler 验证签名、隔离、去重、重试、重放、共享附件及失联恢复；同一实现通过单机和真实跨主机共享后端功能验收。[Webhook 计划](plans/webhooks.md) |
| 高 · 联合验收 | **CM-00 内容审核**。外部驱动与提交／查单可继续核对；回调联调依赖 WH-00 的可靠接收和待关联恢复。 | 按 CM-V01 至 CM-V19 核对阿里云、腾讯云、Sightengine、Hive 的支持矩阵和独立驱动。验证文本／图片／视频、伪造或提前回调、跨进程恢复、父子终态与发布门禁。记录真实账号上的模态、回调及结果证据。[内容审核计划](plans/content-moderation.md) |
| 高 · 独立推进 | **E07 AI SDK 与模型网关**。G22 本地兼容路径已关闭。接续 G04 和 SDK、网关及账务清单的其余协议与供应商能力，复用已验的持久响应、资源归属、计量和结算。 | HTTP／SSE 和实际消费者覆盖后台流式创建、按游标续读、断流、重启、重复终帧和费用快照。按实际影响对三库验收归属、持久状态与结算，并逐家登记真实权限和账单证据。[AI 专项待办](audits/ai/todo.md) |
| 常规 · 可并行 | **Tinker**。正式应用适配依赖 LR-01 的容器与 Console 入口。Windows x64 标准 Release 在发布阶段验证。 | 通过正式应用入口使用服务和已注册命令，覆盖表达式只求值一次、退出码、命令允许清单、模型事务及终端行为。[Tinker 验收范围](plans/tinker-native-repl.md#正式交付与验收) |
| 常规 · 可并行 | **Pulse、Telescope、Horizon**。依赖相应数据库／Redis 和 LR-04 的日志、事件、任务与关停契约。 | 按账本实测 Pulse Recorder／面板、Telescope Watcher／查询和 Horizon 真实 Redis 的 Worker、选主、恢复与排空。目标 Redis、服务管理器与最终制品随发布验收。[观测扩展账本](audits/extension-parity.md) |
| 条件性 · 上游或发布 | **PCRE2 与 New Relic**。PCRE2 等固定上游提供等价接口；New Relic 实机需要授权租户及目标制品。 | 替换 PCRE2 补丁前复验受影响的选项、许可及三语支持矩阵。New Relic 核对真实摄取、NRQL、APM、错误及日志页面。[PCRE2 待办](#laravel-对齐后续边界) · [供应商验收](#供应商专用能力) |

## Laravel 对齐后续边界

- [x] **Artisan 历史占位命令。** 21 项已实现，默认应用 222 个命令均可用。`db` 已实测四种数据库客户端及 Linux 候选的 SQL Server 客户端，后者通过真实 IPv6 TLS、标准输入、回显和错误 CA 拒绝。其他目标平台组合按专项跟踪。 [专项计划](plans/artisan-planned-commands.md) · [SQL Server 客户端](audits/00-03/README.md#sqlsrv-client)

原 PHP 优先的候选账本已归档，保留已有证据和用户确认的专项要求。旧 Validation／PCRE、TestResponse、Query／ORM 和日期余项按所属契约归入上方各批。先按 Rust 源码与测试重新裁决，Rust 未定义的部分再核对适用的 PHP 契约。

- [x] **Tinker 正式应用适配与 Windows x64 标准 Release 验收**。冻结候选 `5af36abe7` 的公开应用模型、四项真实引擎测试、普通 `PATH` 和 ConPTY 通过。其他平台及正式分发依原范围继续验收。 [本机标准 Release](plans/tinker-native-repl.md#windows-standard-release-lockfile)
- [ ] **PCRE2 补丁上游跟进**。2026-12-25 核对最新公开 API，仍为 0.2.11。上游还缺本地补丁提供的 anchored、caseless_restrict、dollar_endonly、duplicate_names、never_backslash_c、no_auto_capture 和 ungreedy，以及编码路径使用的受作用域管理的捕获范围回调。待上游提供等价接口后移除补丁，复验全部受影响选项及三语支持矩阵。分发时复核 MIT／Unlicense 选择和 notice。[上游 RegexBuilder](https://docs.rs/pcre2/0.2.11/pcre2/bytes/struct.RegexBuilder.html) · [路由回调用途](audits/00-02/lr-02-routing.md#contextual-route-encoded-path)

## Webhook独立扩展（持续实施中／完整收发未闭合）

- [x] WH-00 逐类型账本已修复 54 条旧入口证据引用，并核对现行 Rust 消费者路径和 Cargo 发现结果。 [证据索引](audits/webhooks/README.md#rust-contract-evidence)
- [x] WH-06 出站诊断按签名消息 ID 和端点查询。三库实测作用域隔离、跨修订端点、重放关联和快照清理后的有界分页。 [开发记录](audits/webhooks/outbound-diagnostics.md#delivery-lookup)
- [x] WH-06 出站批量重放显式选取投递，逐项授权与登记。三库实测部分失败、成功结果保留、历史恢复授权及独立 Worker。 [开发记录](audits/webhooks/outbound-replay.md#batch-replay)
- [x] WD-06 / WH-V23 已取消或到期的出站投递经专用策略建立恢复代次。三库实测登记与发送前的二次授权、终态保留和端点限制。 [开发记录](audits/webhooks/outbound-replay.md#restore-terminal-delivery)
- [x] WD-06 / WH-V23 经应用授权复制为新消息。SQLite、MySQL、PostgreSQL 实测当前订阅扇出、独立消息 ID、并发幂等及清理保护。 [开发记录](audits/webhooks/outbound-replay.md#copy-publication)
- [x] WH-03 / WH-06 接收补派限制单轮外部等待。SQLite、MySQL、PostgreSQL 和 Redis 实测迟到确认、不领取超出预算的意图、下一轮恢复及三条任务完整消费。 [开发记录](audits/webhooks/dispatch-recovery.md#dispatch-recovery-batch-budget)
- [x] WH-V08 / WS-07 重复 `Retry-After` 回到配置退避。SQLite、MySQL、PostgreSQL 真实投递复验重复行、单行非法合并值、秒数、日期和截止。 [开发记录](audits/webhooks/first-delivery.md#duplicate-retry-after)
- [x] WH-05 出站有界恢复不会反复优先选择较早的暂停投递。SQLite、MySQL、PostgreSQL 实测健康投递入队、到期收尾、暂停解除和积压预览。[开发记录](audits/webhooks/outbound-backlog.md#paused-endpoint-recovery-order)
- [x] WH-05 / WH-06 出站具名端点凭据轮换后可按授权重放至同一目的地。SQLite、MySQL、PostgreSQL 通过端点正反例和原有直接 URL 重放。[开发记录](audits/webhooks/outbound-replay.md#managed-endpoint-credential-rotation)
- [x] WH-06 接收端业务终态失败已接入独立授权重放。SQLite、MySQL、PostgreSQL 均通过签名 HTTP、Artisan 和 Worker 开发回归，SQLite 的独立 Redis 补派回归通过。[开发记录](audits/webhooks/manual-replay.md#terminal-processing-replay)
- [ ] WH-00 / WH-06 已接入接收凭据的有期保留与重放修订检查，包 Provider 四项和 SQLite 独立 Redis 补派开发回归通过。正式跨主机和最终部署按原门禁复验。[开发记录](audits/webhooks/manual-replay.md#retained-credential-revisions)
- [x] Webhook 共享请求快照：复验默认与自定义 HTTP 入口原文、请求目标、414／431／413 无持久副作用和 408 读取超时。[接收账本](audits/webhooks/receiver.md) · [多进程验收](audits/webhooks/topology.md)
- [x] Webhook 验收原始方法覆盖、请求目标预算、431／414／413、手动处理器 400 及拒绝观测和副作用隔离。[验收记录](audits/webhooks/receiver.md#2026-12-18-请求快照拒绝观测)
- [x] WH-00 三库按实际 jobs 记录复算领取摘要，验证同载荷重复投递、跨队列及迟到失败隔离。
- [x] WH-00 三库 Worker 验证未登记和核对异常期间过期、任务替换及迟到失败，见 [接收账本](audits/webhooks/receiver.md)。
- [x] WH-00 三库核对提示任务重复投递失败、失去领取权的旧尝试、持有者超时和恢复收尾，见 [接收账本](audits/webhooks/receiver.md)。
- [x] WH-00 三库实测提示在登记核对期间过期、终态并发保护和正常查单，见 [接收账本](audits/webhooks/receiver.md)。
- [x] WH-00 三库验证提示查询脱敏、范围隔离、宽限与收尾前后状态，见 [接收账本](audits/webhooks/receiver.md)。
- [x] WH-00 三库验证过期提示恢复命令的范围、宽限、幂等及并发清理，见 [接收账本](audits/webhooks/receiver.md)。
- [x] Webhook 实测快照克隆、原始字节验签、multipart 附件回放、408/413 和内容审核回调，见 [接收账本](audits/webhooks/receiver.md)。
- [x] WH-00 三库复验收发、[单机与多节点故障恢复](audits/webhooks/topology.md)、[代理映射](audits/webhooks/proxy-map.md)和[批量清理事务](audits/webhooks/retention.md#mass-prunable)。
- [x] WH-00 Windows x64 三库分别搭配数据库队列和 Redis 验证[自动补派确认迟到与人工重放竞争](audits/webhooks/manual-replay.md#2026-12-19-自动补派确认迟到与人工重放)，复验[批量清理异常和事务回滚](audits/webhooks/retention.md#mass-prunable)。
- [x] WH-00 WSL2 三库通过业务快照与版本门禁同事务回滚、重复及乱序竞争，另复验三库接收提示任务的恢复和清理。[验收记录](audits/webhooks/receiver.md#2026-12-22-business-snapshot-ordering)
- [ ] WH-00 Webhook。按[原计划](plans/webhooks.md)逐项核对固定 Spatie Client／Server 契约与 WH-V01 至 WH-V27。继续跨主机附件共享、托管存储和目标部署组合验证。 [阶段证据](audits/todo-2026-12-16.md#记录-1212)

## 内容安全与内容审核（实施中）

- [x] Hive 提示结果三库通过入队后过期、重复关联和默认处理器验收。[审核账本](audits/content-moderation/README.md#2026-12-22-terminal-replacement-local)
- [x] Hive 提示写入失败、重复消费、恢复后新提示及退避保留三库通过。[Hive 失败恢复验收](audits/content-moderation/README.md#2026-12-22-hive-write-failure)
- [x] 内容审核查单与通知并发三库通过。覆盖在途仅一次提前调度、重复通知隔离、供应商与本地退避及取消后诊断。[审核账本](audits/content-moderation/README.md#2026-12-22-terminal-replacement-local)
- [x] 签名视频回调三库通过首次缺失、写入前任务消失、清理、重号、转绑、正常竞争及迟到诊断。[签名回调验收](audits/content-moderation/README.md#2026-12-23-signed-deferral-race)
- [x] 审核回调与 Hive 提示三库通过写入前任务号变更、同账号重号、跨账号同号、清理标记和到期保护。[签名回调](audits/content-moderation/README.md#2026-12-23-signed-deferral-race) · [Hive 写回](audits/content-moderation/README.md#2026-12-23-hive-lookup-write-race)
- [x] Hive 查单提示三库覆盖入队后新增重号、清理标记、正常提前查单和重复消费，验证审核状态与查单时间。 [开发记录](audits/content-moderation/README.md)
- [x] 阿里云点播回调三库通过重复 Content-Type、无效转义、无效 UTF-8 与合法加号编码验收。 [开发记录](audits/content-moderation/README.md)
- [x] CM-00 三库验证配置替换后的取消确认、远端租约、升级和回滚保护，见[审核账本](audits/content-moderation/README.md)。
- [x] CM-00 三库验证配置替换后的送审与查单写回隔离，见[审核账本](audits/content-moderation/README.md)。
- [x] CM-00 三库验证复合审核清理失败回滚及八路并发清理，见[审核账本](audits/content-moderation/README.md)。
- [x] CM-00 三库通过查单中途替换任务后的事务回滚、迟到查单和签名回调诊断隔离。[审核账本](audits/content-moderation/README.md#2026-12-22-terminal-replacement-local)
- [x] CM-00 三库真实 Worker 通过签名回调确认与查单写回竞争、二次延期、后续恢复、取消及重号。[签名回调验收](audits/content-moderation/README.md#2026-12-23-signed-deferral-race)
- [x] CM-00 / WH-00 三库通过 Hive 提示写入前过期、任务替换与版本冲突后补写一次，见 [内容审核账本](audits/content-moderation/README.md)。
- [x] CM-00 / WH-00 三库核对 Hive 版本冲突重试时刚好到期的提示和供应商退避保护。
- [x] CM-00 三库通过 Hive 提示与实际查单两种写回顺序、重号和到期拒绝、失败退避保留。[Hive 查单竞争验收](audits/content-moderation/README.md#2026-12-23-hive-lookup-write-race)

恢复调度的非注入故障未复现。若再次出现，按[补派诊断](audits/laravel-rust-v030-delta.md#补派诊断三库复验)分阶段定位。

- [ ] CM-00 内容审核。按[原计划](plans/content-moderation.md)和[四家驱动账本](audits/content-moderation/README.md)复核 CM-V01 至 CM-V19，补 Hive 正式账号、公开回调、真实模态及四家实测。回调依赖 WH-00，独立驱动可先验。翻译和语言加载器独立跟踪。 [阶段证据](audits/todo-2026-12-16.md#记录-1221)

<a id="e07-ai-handoff"></a>

## E07 AI SDK 与模型网关接续

- E07 从 Windows 交接基线 `e96e767b7` 接续，未闭合条目移交独立对话，以[专项待办](audits/ai/todo.md)为准。S13、S14 和 S15 已完成本地验收。

- [x] **S15 Windows 后台广播。** 2027-01-01 复核专项记录和 `build.rs`。默认 PE 栈的独立夹具曾因栈溢出退出。应用 `main` 沿用 16 MiB 栈，既有 Debug 和 Release 验收都通过 Artisan 启动两个子进程，核对两条连接的凭据、模型和私有频道事件。调试夹具和应用结果分别见[队列与广播组合](audits/ai/todo.md#ai-sdk)。

- **当前停点。** Responses 压缩、持久响应、输入条目分页、后台流式续读与后台 JSON 的提交、查询、取消及终态结算已完成本地三库验收。后台批次的 HTTP、Artisan、计量和预算证据见[网关账本](audits/ai/gateway.md#responses-后台执行与终态结算)。E07 保持未完成。

- [x] **G22 本地兼容路径。** 专项账本已记录路由、开关、授权、账号隔离和相关三库回归。正式账号与资源协议继续见 G04、B01 和 E11。 [网关逐项待办](audits/ai/todo.md)
- [x] **G04 后台流式响应本机复验。** 断流续读、重启、重复终帧、原费用快照、无人轮询恢复及明确过期。 [网关复验](audits/ai/gateway.md#rel-v01-windows-background-stack)
- [ ] **接续 G04。** 仅返回 404 的生产上游过期信号、真实报价与账单、供应商实机回放及其余共享资源按[专项待办](audits/ai/todo.md)逐项核对。
- [ ] **接续 E07 其余任务。** 从[逐项清单](audits/ai/todo.md)认领余项，按[原计划](plans/laravel-ai-sdk.md)的固定基线、批次顺序和关闭条件推进。核对 [SDK 契约账本](audits/ai/README.md)及[网关契约账本](audits/ai/gateway.md)。实机矩阵需相应生产上游权限、地区、模型或正式账单。

## 供应商专用能力

- [ ] **LOG-S01 发布实机验收**，使用授权租户核对 New Relic 摄取、NRQL、APM 与错误和日志页面；[Windows ARM64](plans/log-supplier-integrations.md#windows-arm64-otlp) 已通过原生 OTLP 协议验收；Windows x86_64 发布制品及托管 SQS 身份按发布环境复核。[验收边界](plans/log-supplier-integrations.md#合成业务数据与实际-otlp-模拟验收)

## 条件性后续与已知限制（不是新增功能缺陷）

以下是最近几轮已发现、此前仅留在专项记录的限制索引。当前原任务已验收的范围保持；这些条件项不授权自动扩展任务、启用原型或发布产品。

- **路由编译原型后续评估（仅在继续推进或评估生产接入时）**：原型优化本轮目标已通过，正式Router未替换；[同基线三版记录](audits/route-registration-allocations/compiled-prototype/refinement/README.md)仍保留退化：万条overlap靠后静态优先命中22.08→77.5ns、万条static首次编译573.79→851.88µs、128条static完整注册相对基线增加13.02%。后续若推进，先定位这些代价，再补真实业务命中权重、分散前缀、多种前缀长度／根动态密集、多方法／域名、并发、旧路由缓存冷热、跨平台与长期RSS测量；保持注册／重复覆盖、方法／Allow、约束、默认值、绑定、Unicode／解码、隔离及缓存格式。不得把旧固定负载的零预热分配当成整个HTTP零分配，或直接据此更换生产Router。

- **crates.io等注册表发布（仅在另行确定发布方式后）**：[统一版本管理](audits/workspace-versions/README.md)已完成，21包继承、业务版本独立、三语自动片段及叶子包归一化／独立构建已验；不是待重做的版本同步任务。当前publish=false是保留策略，现有path依赖没有全部声明注册表版本约束，也未验证20个官方包逐包独立发布。若以后选择注册表分发，另行核对依赖版本来源／发布顺序、归档包含文件与许可、工作区元数据归一化及独立消费者，再按当次授权处理；不能仅打开publish或搬出成员目录就称可发布，不要重复手填散落版本号。

<a id="external-acceptance"></a>

## 真实服务验收（等待条件，不纳入本轮本地收尾）

2026-11-21 用户确认真实服务验收目前无法执行，待条件具备后继续。以下项目均未验收；本地协议模拟、测试容器或浏览器虚拟设备不能替代实际目标结果。每项使用授权的隔离账号和测试数据，记录运行版本、失败恢复及资源收尾。

- [ ] **支付与订阅**：提供微信支付、支付宝、Stripe、Paddle 的授权测试商户、回调地址和适用客户端；验证下单、支付／SCA、订阅变更、退款、签名与重复／乱序通知、最终账单和资金结果。涉及真实资金的操作单独取得授权。
- [ ] **身份登录与生产 SSO**：提供已登记回调的 OAuth／OIDC、微信／QQ／小程序测试应用和受控账号；验证真实授权、撤销、账户归属、会话及受支持的退出边界。Passkeys 使用实际设备／平台验证器，不以虚拟认证器代替真机。
- [ ] **邮件、短信与通知**：提供已验证的发件域名、SMTP／供应商凭据及受控邮箱、号码或 Slack 工作区；逐驱动验证实际投递、回执、TLS、拒绝与重试，确认最终收件人收到。
- [ ] **AWS 与对象存储**：提供隔离的 S3 bucket、SQS 标准／FIFO 队列、DynamoDB 表及实际 IAM／STS／KMS 权限；验证真实签名、角色授权、对象操作、队列顺序／去重／重试及持久化行为。
- [ ] **WH-00 跨主机与托管后端**。WH-V26／WH-V27 需要两台获准的独立物理主机、两端共用的隔离数据库与 Redis、托管私有对象桶和目标 TLS 入口。条件具备后，用同一候选验证跨机附件读取、接管、断连恢复及滚动部署。[拓扑账本](audits/webhooks/topology.md)
- [ ] **CM-04 四家真实供应商**。需要阿里云、腾讯云、Sightengine、Hive 的授权测试账号、开通地区及审核模态、可达的测试回调、受控样本和费用边界。按实际提供的能力分别核对回调、结果覆盖与费用。[四家复核账本](audits/content-moderation/four-provider-recheck.md#真实验收的前置条件)
- [ ] **Admin R7 现场与实体设备**。需要用户确认复验站点、分角色测试账号、验收人员和目标实体终端。按 R7-10.02 复核 66 页及六组空站流程的触控、键盘、暗色、语言和现场操作。Admin、CMS、Blog、Forum 的最终发布组合另按 REL-V01 核对目标平台和制品。[R7 逐页账本](audits/admin-r7-pages.md) · [平台与发布条件](#平台与发布条件)
- [ ] **托管广播与商业服务**：提供 Pusher 应用／集群及实际商业 embedding 等已承诺驱动的测试端点；验证 HTTPS／WSS 发布订阅、鉴权、重连、错误传播和供应商实际响应。
- [ ] **文本机器翻译发布验收**：使用授权测试账号和端点逐家验证 DeepL、腾讯云、阿里云、百度、Azure、Google Cloud 的实际译文、账号／地区／模型权限、源语种识别、额度／计费和超时。LibreTranslate 已验 1.9.6 en→es 本机模型，部署所用模型、远端认证和 TLS 仍随实际环境复核。见[真实环境验收](audits/localization-and-text-translation/README.md#真实环境验收)。
- [ ] **正式 HTTPS 与文档地址**：提供授权测试域名、受信任证书、反向代理及最终托管地址；核对部署版本、转发、HTTP／Artisan／Worker、正常关停、三语与 API 链接。生产部署、推送、版本发布仍需用户单独授权。

执行范围和历史本地结果见[发布验收账本](audits/core-closure-ledger.md#v010-acceptance)。明确不支持的能力不列作待真实服务验收，按开发者文档的支持边界处理。

## 平台与发布条件

REL-V01 对应 P0-08 至 P0-12。按同一候选提交复验。开发与 WSL2 的历史通过项保留原平台边界。

<a id="rel-v01-candidate-matrix"></a>

### 首发候选验收矩阵

按应用清单和安装器确定两套组合。在 P0-08 固定源码 SHA、Cargo.lock 摘要及安装后解析的实际 feature。两套组合均用 Rust 1.99.0 与 `--locked` 验收，稳定版用于复验。

| 组合 | 应用与后端 | 入口与制品 |
| --- | --- | --- |
| 默认轻量 | 根应用默认 feature，SQLite 迁移、数据库队列和数据库缓存。另验显式文件缓存与数据库队列组合，以及 MySQL 8.4、PostgreSQL 18 的共享持久化逻辑 | 独立源码启动、HTTP、Artisan、Worker。制品构建附加 `standalone`，验证离开源码目录和无 Rust 工具链的运行 |
| 完整安装 | 干净源码运行 `install:full`，以[安装测试的预设断言](../../tests/acceptance/tests/install_full.rs)及安装后的 Cargo 清单核对应用 feature。自备 MySQL 8.4 和 Redis 8，再按适用驱动补单开和组合测试 | 预检、首次安装、重编、跨副本、故障恢复及原位重跑。制品使用安装后清单并附加 `standalone` |

macOS 做本地开发与安装回归。Linux x86_64 原生环境验证 Release 制品及容器部署。Windows x64 和 ARM64 在对应原生环境验证独立制品、终端与服务生命周期。各平台记录运行时资源和依赖。生产 TLS、真实供应商及签名公证按专项账本补充环境、授权及范围。容量与跨主机性能、非首发供应商和暂缓的自动多平台打包工作流继续按现有计划跟踪。

[REL-V01 预检](audits/08-04/docker.md#rel-v01-preflight)已核对 Compose 三种后端配置。冻结候选 `968058847` 已完成本机集中验收，包括 Windows 与 Linux 两套预设、Rustdoc 和三语站点以及六组收件。 [候选门禁](audits/rel-v01-msrv.md#rel-v01-968058847-workspace) · [六组收件](audits/rel-v01-distribution.md#rel-v01-968058847-all-downloads) · [目标实机、权限与正式分发](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)

- [x] **本机完整安装子项**。固定 `968058847`，Windows x64 的完整首装、原位重装和故障恢复通过。安装后 44 项默认 feature、生成清单及根锁文件与冻结发布投影一致。 [同候选安装证据](audits/00-03/init-full.md#rel-v01-968058847-windows-install-reinstall)
- [x] **本机完整预设制品子项**。`968058847` 的 Windows x64 独立 ZIP 通过实际解包、MySQL 94 条迁移、Redis Worker、HTTP、缓存、关停及许可核对。目录搬迁证据沿用先前快照。 [当前制品与摘要](audits/extension-release-licenses.md#rel-v01-968058847-windows-full-zip) · [目录搬迁](audits/extension-release-licenses.md#rel-v01-8e97c-windows-full-zip)
- [x] **本机轻量预设制品子项**。`968058847` 的 Windows x64 独立 ZIP 通过 SQLite、MySQL、PostgreSQL 迁移、数据库 Worker 重启、HTTP、关停、ConPTY 安装取消及许可核对。 [制品与摘要](audits/extension-release-licenses.md#rel-v01-968058847-windows-default-zip)
- [x] **P0-09 本机 Linux 默认镜像与 Compose 子项**。`968058847` 的 `linux/amd64` Release 经 Docker Desktop 实测。SQLite 独立容器及 PostgreSQL、MySQL 的 Compose 部署通过迁移与重跑、HTTP、Artisan、Worker、缓存、关停恢复和许可核对。 [镜像、部署与摘要](audits/08-04/docker.md#rel-v01-968058847-linux-default)
- [x] **P0-09 本机 Linux 完整镜像与 Compose 子项**。`968058847` 复用已验 `install:full` 生成结果构建 `linux/amd64` Release。MySQL 94 条迁移、Redis 独立与常驻 Worker、实际 HTTP、Artisan、Reverb 多节点、关停、容器重建恢复和许可随附通过。 [镜像、部署与摘要](audits/08-04/docker.md#rel-v01-968058847-linux-full)
- [x] **P0-10 本机 Windows x64 Docker WSL2 后端**。原生 Docker CLI、Compose 及 Buildx 通过。候选应用自动拉起、在途任务排空、显式停止、HTTP 和 Worker 恢复均已验。 [同候选后端与运行证据](audits/rel-v01-windows-hosting.md#rel-v01-968058847-wsl2-hosting)
- [x] **P0-10 本机 Windows x64 登录会话托管**。`968058847` 的两套 ZIP 实测定时拉起、应用异常退出后的自动换进程、正常关停退出 0、重启后 HTTP 与实际 Worker 恢复。 [轻量托管](audits/rel-v01-windows-hosting.md#rel-v01-968058847-windows-default-hosting) · [完整托管](audits/rel-v01-windows-hosting.md#rel-v01-968058847-windows-full-hosting)
- [x] **P0-11 本机 Rustdoc 与三语站点子项**。`968058847` 的 39 库独立 Rustdoc 和集成站点通过双前缀验收。接入独立旧站点归档后，根路径和 `/docs/` 均用 Chrome 实测三语来回切版、保留定位及两版 API 搜索和源码页。 [快照与验收](audits/laravel-rust-navigation.md#rel-v01-968058847-docs) · [独立版本演练](audits/laravel-rust-navigation.md#rel-v01-968058847-independent-versions)
- [x] **P0-12 本机制品与摘要核查**。三套构建输入及来源与主线对应。两套 Windows ZIP、两套 Linux OCI 镜像、Rustdoc 和三语站点 ZIP 摘要已复算。[分发前候选账本](audits/rel-v01-distribution.md#rel-v01-p0-12-artifacts)
- [x] **P0-12 本机升级及回滚演练**。`968058847` 完整 Linux 镜像配 MySQL 和 Redis，轻量 Linux 镜像配 PostgreSQL，轻量 Windows x64 ZIP 配 SQLite，分别实测从旧版升级并切回。验证迁移与业务数据保留、实际 HTTP 和适用的队列恢复或 SQLite 备份恢复。 [Windows 轻量](audits/rel-v01-distribution.md#rel-v01-968058847-windows-sqlite-rollback) · [Linux 轻量](audits/rel-v01-distribution.md#rel-v01-968058847-linux-postgres-rollback) · [Linux 完整](audits/rel-v01-distribution.md#rel-v01-968058847-rollback)
- [x] **P0-12 本机依赖许可盘点**。四套 Cargo 图、实际 Debian 运行包和文档依赖均已核对，补充许可与 MPL 对应源包已校验。需确认的原声明和正式随附条件单独登记。[依赖许可与证据包](audits/rel-v01-distribution.md#rel-v01-p0-12-licenses)
- [x] **P0-12 本机许可随附及源码取件**。补入维护者原文和仓内嵌套声明。六份候选的许可随附包、四套应用的离线 MPL 源码获取及全部制品摘要通过。[随附材料与摘要](audits/rel-v01-distribution.md#rel-v01-p0-12-attachments)
- [x] **P0-12 本机下载入口**。`968058847` 的两套 Windows ZIP、两套 Linux OCI、Rustdoc、三语站点和六份匹配许可通过回环下载、错配拒绝和 14 项摘要校验。八份不同 MPL 源码、75 个 Debian 源版本和 241 个文件均已复核。 [同候选六组取件](audits/rel-v01-distribution.md#rel-v01-968058847-all-downloads)
- [ ] **P0-12 正式许可随附**。由发布责任人核准三项上游归属，在实际分发渠道复验许可和 MPL 源码入口、Debian 对应源码托管及站点最终公开资源。[正式分发条件](audits/rel-v01-distribution.md#rel-v01-p0-12-approval)
- [ ] **候选现场环境**。原生 Linux x86_64 需要隔离主机及非交互 Docker 权限。Windows 需要 ARM64 目标机、无 Rust 工具链的独立环境，以及已选定的服务托管方式和 SCM 权限。macOS 目标机、正式 TLS、真实服务与分发授权分别按平台和专项账本接续。
- [ ] **P0-11 正式文档托管**。需要确认用于分发的独立 `0.x` 版本来源及目标域名、部署前缀、TLS 和获准的部署权限。条件具备后，在实际托管地址复验版本切换、三语入口、Rustdoc 源码页与搜索、资源路径和 404 行为。
- [ ] **REL-V01 最终交付快照与项目生产回归**。按 P0-08、P0-09 在原生 Linux 环境记录各组合的提交、依赖、工具链、制品、命令和结果。[历史回归](audits/project-validation-2026-11-23.md)仅覆盖当时 21 包、403 目标。
- [ ] **最终 Windows 矩阵**。`968058847` 的两套 ZIP 与登录会话托管通过，Windows x64 Docker Desktop WSL2 后端已有同版本实测。系统级 SCM、开机拉起、正式服务账号、独立无工具链主机、ARM64 和纳入交付的其他 Docker 后端继续待验。 [本机两套制品](audits/rel-v01-windows-hosting.md#rel-v01-968058847-windows-full-hosting) · [恢复条件](audits/rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external)
- [ ] **最终分发批准**：确定发布版本与目标硬件、复核实际交付物的依赖许可和升级说明，完成用户验收后，再按明确授权改版本、打 tag、推送、创建 Release 或部署。当前 `0.0.0` 仍为开发版本，本地验收不代表已发布。

<a id="webhook-recovery-handoff"></a>

## 顺序 2–10 交接（Webhook 恢复事件与组合制品验收）

已通过的恢复事件、跨后端复验和候选制品见[历史验收](audits/completed-todo.md#webhook-恢复事件与候选制品验收)。

- [ ] **实机与外部条件**。最终 Windows 组合仍需在选定快照上复验，并补齐 x64 服务管理器自动拉起及无编译工具链的安装环境。原生 Linux x86_64 需已核实的隔离主机登录及非交互 Docker 权限。macOS Developer ID 与公证、生产 TLS、托管 SQS 和真实审核／翻译／短信／支付／订阅／New Relic 环境按[顺序 2–10 验收账本](audits/extension-goal-gates.md)分项推进。先确认测试身份、范围、回调和费用授权，再核验真实服务。协议模拟和虚机证据按各自范围保留。

<a id="observability-handoff"></a>

## 2026-11-26 观测扩展对齐暂停交接

- [x] Pulse 原生指标端点拒绝已选卡片的非字符串查询选项。SQLite、MySQL 和 PostgreSQL 复验实际 HTTP 与未选卡片参数隔离。 [开发记录](audits/pulse/README.md#pulse-query-option-types)
- [x] Pulse 的六类明细表统一显示前 100 项。实际应用的桌面与移动 Chrome 验证 100／101 项、截断提示及原有看板流程。 [明细表浏览器回归](audits/pulse/README.md#dashboard-table-row-limit)
- [x] Telescope 记录显式关闭 Schema 会话时的清理 SQL 和应用调用行。SQLite 与 MySQL 通过真实 HTTP 和连接归还回归，PostgreSQL 复验现有 Schema 查询。 [Schema 会话清理](audits/telescope/README.md#schema-session-close-callers)
- [x] Horizon 原生面板显示分组负载。真实 Redis、Artisan 和 Chromium 验证数字队列排序、最大等待并列、授权和刷新恢复。 [开发记录](audits/horizon/README.md#workload-dashboard)
- [x] Telescope 记录查询构建器直接写入的应用调用行。三库验证生成主键、子查询插入、冲突更新与批量增减，并按驱动核对返回列和 `UPDATE FROM`。 [开发记录](audits/telescope/README.md#direct-query-write-callers)
- [x] Telescope 记录存在性检查与更新或插入的应用调用行。SQLite、MySQL、PostgreSQL 验证条件分支、回调查询及最终写入。 [开发记录](audits/telescope/README.md#compound-query-callers)
- [x] Telescope 记录集合普通与多态关联浏览、重读和显式预加载的应用调用位置。SQLite、MySQL 和 PostgreSQL 核对实际 SQL、缓存复用及失败路径。 [开发记录](audits/telescope/README.md#collection-navigation-callers)
- [x] Telescope 记录 `RelatedBatch` 下一层普通与多态查询的应用来源。三库核对实际 HTTP、缓存复用和未知别名拒绝。 [开发记录](audits/telescope/README.md#nested-related-batch-callers)
- [x] Telescope 记录 Eloquent 单值读取的应用调用位置。SQLite、MySQL、PostgreSQL 覆盖实际取值、空列、找不到记录、多个匹配和反序等待。 [开发记录](audits/telescope/README.md#model-value-callers)
- [x] Horizon 等待告警按上游比较小数阈值与数值文本，整数零停用。独占 Redis 验证七条队列和四条告警。 [开发记录](audits/horizon/README.md#numeric-wait-thresholds)
- [x] Pulse 组合请求记录器隔离采样和匹配配置错误。SQLite、MySQL 和 PostgreSQL 实测单次报告及其他请求指标入库。 [开发记录](audits/pulse/README.md#combined-request-recorder-errors)
- [x] Pulse 组合队列记录器分别报告采样错误。三库验证 HTTP 入队、保留健康的队列或用户任务指标及 Artisan Worker 消费。 [开发记录](audits/pulse/README.md#combined-queue-recorder-errors)
- [x] Pulse 默认及独立注册共用出站与异常采集接入。SQLite、MySQL 和 PostgreSQL 实测延迟解析、已解析服务及跨应用共享客户端归属。[开发记录](audits/pulse/README.md#independent-service-recorders)
- [x] Telescope 记录类型化多对多关系 `sync` 和 `toggle` 的应用调用行。SQLite、MySQL 和 PostgreSQL 实测读取与写入归属。[开发记录](audits/telescope/README.md#typed-join-write-callers)
- [x] Telescope 记录普通与多态集合关联批次的应用调用行。三库核对首次加载及复用关联时的实际查询数量。 [开发记录](audits/telescope/README.md#collection-relationship-batch-callers)
- [x] Telescope 入站响应上限支持从环境配置小数。三库核对实际启动、HTTP 正文及 1,999／2,000 字符的仓储记录。 [开发记录](audits/telescope/README.md#request-response-limit-environment)
- [x] Telescope 记录数据库版本和会话统计的应用调用点。三库覆盖 HTTP，MySQL 和 PostgreSQL 复验 `db:monitor` 告警去重。 [开发记录](audits/telescope/README.md#connection-diagnostic-callers)
- [x] Telescope 记录模型工厂直接插入的应用调用位置。三库核对默认与显式连接、父模型状态、单条、批量和空批次。 [开发记录](audits/telescope/README.md#factory-insert-callers)
- [x] Telescope 记录模型工厂 `create_one`、`create_many` 和静默变体的调用位置。三库核对属性覆盖及批次默认数量延迟消耗。 [开发记录](audits/telescope/README.md#factory-create-callers)
- [x] Telescope 记录模型工厂父模型、最终状态及静默创建入口的调用位置。三库验证实际父模型、属性及单条和批量写入。 [开发记录](audits/telescope/README.md#factory-state-callers)
- [x] Telescope 记录模型工厂延迟回调的创建位置。三库核对重复调用、父模型、批量操作及丢弃未等待 Future 后零写入。 [开发记录](audits/telescope/README.md#factory-lazy-callers)
- [x] Horizon `PruneTerminatingProcesses` 支持独立注册。真实 Worker 验证宽限期、退出回收、进程名额和其他队列隔离。[开发记录](audits/horizon/README.md#independent-termination-pruning)
- [x] Horizon `MarshalFailedEvent` 支持独立注册。实际 Worker 和独立分发器验收 Redis 失败确认、载荷及目标分发器隔离。[开发记录](audits/horizon/README.md#independent-failure-marshalling)
- [x] Horizon 释放、完成与完成指标可独立注册。真实 Redis 验证状态和指标的两种处理顺序、迟到释放及与默认 Worker 的重复计数保护。[开发记录](audits/horizon/README.md#independent-settlement-listeners)
- [x] Horizon 保留、迁移及计时监听器支持独立注册。真实 Redis 验证旧保留重放、已结算重放、索引过期和新尝试顺序。[开发记录](audits/horizon/README.md#independent-reservation-listeners)
- [x] Horizon 待处理详情和监控标签监听器支持独立注册。真实 Redis 验证监控筛选、重复事件和默认入队生命周期。[开发记录](audits/horizon/README.md#independent-enqueue-listeners)
- [x] Horizon 失败状态和失败标签监听器支持独立注册。真实 Redis 验证各自写入、重复事件去重和默认 Worker 结算。[开发记录](audits/horizon/README.md#independent-failure-listeners)
- [x] Pulse `Servers` 修复 Windows 卷路径解析与挂载点匹配。原生 `pulse:check --once` 验证带空格路径、缺失目录和持久化磁盘用量。[开发记录](audits/pulse/README.md#windows-volume-sampling)
- [x] Telescope 补齐显式路由关联绑定及三种关系身份查询的 SQL 来源。SQLite、MySQL、PostgreSQL 均经实际 HTTP 确认文件和行号。[开发记录](audits/telescope/README.md#relationship-binding-and-identity-callers)

- [x] **Pulse 动态入库配置**。SQLite、MySQL 和 PostgreSQL 经真实 HTTP 验证同一请求内切换缓冲上限、清理赔率、配置回落和错误报告。 [开发记录](audits/pulse/README.md#dynamic-ingest-config)
- [x] **Pulse 位置开关**。SQLite、MySQL 和 PostgreSQL 验证慢查询和异常按显式 `false`、`null`、`0` 和 `"0"` 关闭来源位置，仍保存指标。 [开发记录](audits/pulse/README.md#recorder-location-values)
- [x] **Telescope 多态类型发现**。三库通过实际 HTTP 和诊断仓储核对 11 条发现查询的来源，覆盖不同关系筛选、预加载和未知别名拒绝。 [开发记录](audits/telescope/README.md#morph-discovery-callers)
- [x] **Pulse 请求终止采样**。三库实测两个请求 Recorder 读取终止后的配置，并将采集归入首个 Livewire 组件的页面。[开发记录](audits/pulse/README.md#request-termination-sampling)
- [x] **Pulse 请求终止用户归因**。延后工作保留的身份可参与普通和慢用户请求计数，已有认证身份优先。 [开发记录](audits/pulse/README.md#termination-remembered-user)
- [x] **Pulse 登出请求归因**。SQLite、MySQL 和 PostgreSQL 通过实际会话登出核对两个请求 Recorder 及后续访客请求隔离。 [开发记录](audits/pulse/README.md#logout-request-attribution)
- [x] **Pulse Livewire 快照类型**。三库通过有效页面快照、空结构回退和非空结构错误，核对 HTTP 响应、两个请求 Recorder 及实际仓储。 [开发记录](audits/pulse/README.md#livewire-snapshot-input-shape)
- [x] **Pulse Livewire 页面路径类型**。三库实测数字与布尔路径、null 回退、对象和数组错误，以及认证用户计数及慢请求归因。[开发记录](audits/pulse/README.md#livewire-memo-path-values)
- [x] **Pulse 上游 Livewire 浏览器请求归因**。固定 Pulse 在实际 Livewire 和 Chrome 中通过原页面归因、忽略规则、认证用户计数、面板授权、周期切换及轮询。 [浏览器对照](audits/pulse/README.md#livewire-browser-request-oracle)
- [x] Pulse 单个记录器统一处理采集开关。三库复验启动注册与实际 HTTP，SQLite 复验 Artisan 心跳恢复。 [开发记录](audits/pulse/README.md#individual-recorder-switch-values)
- [x] Pulse 缓冲区上限接受数字文本。三库实测同一请求内的有效、无效设置和实际入库。 [开发记录](audits/pulse/README.md#numeric-ingest-buffer)
- [x] Telescope 采集开关与面板统一读取配置。三库实测实际 HTTP 和仓储，独立 Watcher 注册复验停用。 [开发记录](audits/telescope/README.md#recording-switch-values)
- [x] Telescope 入站与出站响应的大小比较接受布尔配置。SQLite、MySQL 和 PostgreSQL 实测零上限、默认及允许超过默认上限的情形。 [开发记录](audits/telescope/README.md#boolean-response-size-limits)
- [x] Telescope 识别带非 ASCII 引号参数的纯文本响应。三库实测入站、回环出站、正文上限和 HTML 对照。 [媒体类型回归](audits/telescope/README.md#plain-response-media-type)
- [x] Telescope 诊断 URL 及重定向应用请求字段脱敏。三库实测实际 HTTP、重复和嵌套查询字段，以及诊断存储。 [开发记录](audits/telescope/README.md#request-uri-query-redaction)
- [x] Pulse 慢查询长度上限接受数字文本，三库实测完整 SQL 的忽略规则、截断和零值。 [开发记录](audits/pulse/README.md#numeric-query-length)
- [x] Pulse 慢操作支持数字文本阈值，三库实测直接值、匹配规则和默认回退。 [开发记录](audits/pulse/README.md#numeric-thresholds)
- [x] Pulse 记录器与指标面板共用采样率转换，三库实测数字文本和科学计数法。 [开发记录](audits/pulse/README.md#numeric-sampling-rates)
- [x] Pulse 实例采集与默认 Recorder 共用应用配置开关，三库实测关闭、启用和历史数据读回。 [开发记录](audits/pulse/README.md#provider-recording-enabled)
- [x] Pulse 数据库存储在入库和清理时读取当前批大小与保留期，SQLite、MySQL 和 PostgreSQL 的实际消费者通过。 [开发回归](audits/pulse/README.md#pulse-database-runtime-settings)
- [x] Pulse 数据库存储批大小接受正整数数字文本。三库核对批分割、无效配置拒绝及保留期。 [开发回归](audits/pulse/README.md#pulse-database-chunk-values)
- [x] Pulse 测试环境的迁移读取应用采集开关。SQLite、MySQL、PostgreSQL 和 MariaDB 实测 Artisan 跳过、拒绝及账本恢复。 [迁移回归](audits/pulse/README.md#pulse-migration-switch)
- [x] Telescope 请求采集按解码后的应用路径匹配。SQLite、MySQL 和 PostgreSQL 经实际 HTTP 核对规则优先级与诊断入库。 [开发回归](audits/telescope/README.md#request-path-policy)
- [x] Telescope 按有效主机判断独立诊断域名。SQLite、MySQL 和 PostgreSQL 实测端口、大小写、可信代理及诊断入库。 [开发回归](audits/telescope/README.md#request-domain-policy)
- [x] Telescope 慢查询按固定上游规则比较启动阈值。SQLite、MySQL 和 PostgreSQL 实测数字文本、布尔值和空值对应的标记及标签。 [开发回归](audits/telescope/README.md#telescope-query-slow-threshold)
- [ ] **Pulse、Telescope、Horizon 剩余开发与发布验收**。Pulse 的 Recorder 与余下卡片边界、Telescope Watcher 的异步来源链及剩余响应契约按专项账本推进。Horizon 待目标 Redis 拓扑、故障转移端点、服务管理器（含 Windows SCM）、物理 x86_64 和最终交付矩阵验收。见[专项账本](audits/extension-parity.md)及[过往平台验收](audits/completed-todo.md#观测扩展已完成验收)。

<a id="artisan-controllers-handoff"></a>

## 固定教程逐章对齐交接（2026-11-26，Artisan REPL 与 Controllers）

已交付的核心和控制器章节见[教程验收入口](audits/completed-todo.md#artisan-核心与控制器教程验收)。正式 Tinker 应用入口与 Windows Release 仍见[开发待办](#laravel-对齐后续边界)。
