# 项目计划

应用、框架和三语文档以[固定 Laravel Rust 基线](plans/laravel-rebuild-baseline.md)为主。执行范围、跨批依赖和验收标准见[Laravel Rust 对齐方案](plans/laravel-rust-alignment.md)。阶段顺序见[路线图](roadmap.md)，任务排程和接手条件分别见[待办](todo.md)与[当前交接](current.md)。

[旧分批交付归档](plans/archive/laravel-php-delivery.md)保留 **00–08、T、Sanctum、Passport 和第一代 API** 原编号、前置依赖与验收入口。按原编号查询实际结果，见[核心闭合账本](audits/core-closure-ledger.md)和[PHP 文档对照](plans/laravel-docs-delivery-map.md)。

## 管理后台与应用分支计划

2026-12-20 [Admin](plans/admin.md#本轮交付目标)、[CMS](plans/cms.md)、[博客](plans/blog.md)、[论坛](plans/forum.md)已开工。官方后台框架位于 `vendor/openrust-admin`，三个业务模块分别在 `modules/` 独立安装与组合使用。通用验收优先使用博客和论坛，第三方模块只做隔离扩展回归。见[项目待办](todo.md#cms)。

## 主线复用参考

按[主线实现复用规范](conventions.md#主线实现复用)从以下入口核对 `main` 的实现与回归用例。

| 范围 | 主线入口与核对重点 |
| --- | --- |
| [T-03 测试数据库](plans/archive/laravel-php-delivery.md#unit-t-03) | 从 `vendor/openrust-framework/src/testing/` 的 `database.rs`、`test_slot_lease.rs` 和 `refresh_database.rs` 核对独占租约、并行隔离、失败清理和事务生命周期。 |
| [04-05 验证](plans/archive/laravel-php-delivery.md#unit-04-05) 与 [04-07 限流](plans/archive/laravel-php-delivery.md#unit-04-07) | 主线已有通配路径、空值边界、上传 MIME、固定窗口及 Redis 并发场景的复用记录。剩余的 FormRequest 注入、数据库规则边界和认证模型属性限流可按当前接口继续。见[验证验收](audits/04-05/README.md)和[限流验收](audits/04-07/README.md)。 |
| [02 数据库](plans/archive/laravel-php-delivery.md#02-数据库与通用集合) | 结合 `vendor/openrust-framework/src/database/` 和 `vendor/openrust-framework/tests/` 核对 Schema、SQLite 表重建和迁移锁的失败路径。 |
| Passport 与 Fortify 扩展 | 分别核对 `vendor/openrust-passport/` 和 `vendor/openrust-fortify/` 下的源码与测试，覆盖授权码、PKCE、令牌轮换、登录和认证挑战。OIDC 与双应用 SSO 按各自范围验收。 |

采用这些线索时，可在该单元的验收记录中记录主线提交、对应路径、实际提取范围和当前验证结果，方便下一轮接续。

## 多平台二进制打包工作流（暂缓）

2026-11-20 用户要求记录后续方案，**目前暂不需要实施**。本条仅保存计划，不创建或启用工作流，不触发构建，不自动创建标签、Release 或部署；恢复实施须等待用户明确指令。原任务为 [08-04](plans/archive/laravel-php-delivery.md#unit-08-04)，恢复时按现行发布门禁验收，复用已有 [standalone 部署契约](../../docs/en/getting-started/deployment.md)及[发布验收记录](audits/08-04/README.md)。

### 需求、理解与建议的边界

- **用户需求与当前决定：** 希望 GitHub 工作流能为常用操作系统生成可下载的 OpenRust 二进制发布包，方便实际使用和部署；用户认为这类交付比此前的文档自动检查更实用。文档检查工作流的移除按原请求单独处理，本计划不恢复它。当前只记录方案，暂不实施。
- **需求理解：** 可交付的是包含框架及应用入口的完整运行包，用户解压并完成环境配置后，无需 Rust／Cargo 即可启动。可执行文件按构建时的应用源码与特性生成；修改 Rust 业务代码、路由或编译特性仍需重新构建，不能承诺一个预编译文件适配任意应用。运行时视图、静态文件及必要说明必须随包提供。
- **优化建议与待核定事项：** 以下六平台矩阵、先手动构建再正式发布、原生 Runner、打包后验收及短期产物保留，是建议实施方案，不等于用户已逐项确认的固定契约。恢复时结合项目状态核定支持版本、编译特性集合、外部依赖、Runner 可用性及费用；代码签名／公证是否提供另行明确，未实现时不得标为已签名发布。默认不增加每次 push／PR 的自动多平台构建，避免无必要的运行及存储开销。

### 建议实施与验收范围

- **交付对象：** 将框架与根应用编译成可独立运行的发布包；Rust 配置、路由及迁移注册随应用编译，运行时模板和静态资源随包分发。明确编译特性与外部服务前置，不把包生成视为所有扩展已安装或已验收。
- **目标矩阵：** Linux、Windows、macOS 各覆盖 x86_64 与 ARM64，共六个平台，优先使用目标系统与架构的原生 Runner。实施时重新核实 GitHub Runner 可用性、预览限制、Rust 工具链和系统依赖；明确 Linux glibc、最低操作系统及 Windows 运行库要求，不承诺所有系统版本通用。
- **触发与构建：** 第一阶段提供手动 `workflow_dispatch`，选择源码版本并固定提交、工具链与 Cargo.lock。按候选源码的最低支持版本核定工具链，当前命令为 `cargo +1.99.0 build --locked --release --features standalone --bin main`。各平台独立报告结果。
- **包内容：** 可执行文件（Windows 为 main.exe）、必要 resources/views 与 public 资源、所需空 storage 目录、.env.example、许可证、运行说明及包含版本／提交／平台／编译特性的 build-info.json。排除生产 .env、密钥、凭据、数据库、日志、缓存和无关源码。
- **产物验收：** 在源码目录外从最终包目录运行 Artisan list／inspire、启动应用、请求首页和 /up、读取模板／静态资源、验证可写目录、关停及动态库依赖。测试环境隔离，不连接生产服务；数据库验收沿用项目日常 PostgreSQL 18 规则，其他驱动按发布矩阵验证。失败平台明确标红，不作为已验收发布包上传。
- **命名与下载：** Linux／macOS 使用 tar.gz，Windows 使用 zip；命名为 openrust-<版本>-<系统>-<架构>，生成 SHA256SUMS。手动构建产物上传 Actions Artifacts，设置较短保留期并核定存储成本；缓存按平台和依赖隔离，不缓存敏感数据。
- **后续正式发布：** 手动构建和六平台验收稳定后，再考虑经明确授权的版本标签与 GitHub Release 资产上传；与现有 v0.1.0 发布门禁一致，不因加入本计划获得推送、标签或发布授权。
