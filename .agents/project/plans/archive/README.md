# 已完成开发计划

2026-12-03 将已有实现和验收记录的计划移入本目录。原方案用于追溯交付范围和设计决定，当前待办与发布条件见[项目待办](../../todo.md)。

| 计划 | 已完成范围与证据 |
| --- | --- |
| [应用数据访问与服务骨架](application-data-services.md) | 模型、仓储和服务公开入口已接入。三库及真实 HTTP、Artisan 通过。[基础入口验收](../../audits/model-layering/README.md#应用基础入口验收) |
| [完整初始化](init-full.md) | 非交互安装、单机和双副本、幂等重跑通过，包含 Prelude 改动后的组合复验。[完整初始化验收](../../audits/00-03/init-full.md) · [组合复验](../../audits/00-02/lr-01-health-routing.md#组合复验与用户套件安装修复) |
| [运行时 18 语](localization-18-locales.md) | 语言资源、框架默认值和应用覆盖已通过技术验收。母语编辑审校仍按专项记录跟进。[18 语验收](../../audits/03-07/localization-18-locales-2026-11-23.md) |
| [本地化与机器翻译拆分](localization-and-text-translation.md) | 默认 Loader、自定义驱动及七个翻译适配器完成本地交付。供应商真实译文按发布待办验收。[拆分验收](../../audits/localization-and-text-translation/README.md) |
| [Rust 原生命名统一](rust-naming-unification.md) | N-01 至 N-06 已验收并本地提交，源码、调用方、生成器、三语与命名门禁有记录。[命名验收](../../audits/rust-naming/README.md) |
| [用户认证入门套件](user-auth-starter-kit.md) | A01-01 至 A01-05 已通过本地组合验收。真实账号、设备和正式部署按发布待办验收。[最终记录](../../audits/user-auth-starter/README.md#a01-final-closure) |
| [Web3 与 EVM 靓号钱包](web3.md) | 首版的本地链、Windows 制品与靓号任务恢复已验收。[Web3 验收](../../audits/web3/README.md) |

## 已替代的计划与路线图

- [Laravel PHP 分批交付](laravel-php-delivery.md)保留原编号、依赖和验收入口。
- [旧阶段路线图](legacy-roadmap.md)保留旧阶段和交付单元的映射。现行里程碑见[项目路线图](../../roadmap.md)。
