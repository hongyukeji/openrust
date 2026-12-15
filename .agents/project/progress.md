# 项目进度

更新于 2026-12-15。本页记录近期交付、验收结果和实际停点。完整未完成任务与验收标准由[项目待办](todo.md)维护，接手步骤和协作边界见[当前交接](current.md)。

## 近期交付

| 批次 | 进展与证据 |
| --- | --- |
| REL-V01 工具链 | macOS arm64 已完成 Rust 1.99.0 工作区锁定检查、1.100.0 严格 Clippy、应用与三库定向回归。各平台发布验收仍在待办中。 [首发编译账本](audits/rel-v01-msrv.md) |
| LR-01 应用骨架、容器和启动 | macOS 上的 P0 至 P2 已完成定向验收。组合复验发现的 Prelude 安装回归由 `adb706d4a` 修复，隔离 MySQL／Redis 的 `init:full` 首装和重跑重新通过。 [安装与启动](audits/00-02/lr-01-health-routing.md#组合复验与用户套件安装修复) · [容器](audits/00-02/lr-01-macos-container.md) · [骨架](audits/00-02/lr-01-macos-skeleton.md) |
| LR-02 HTTP、认证、验证与测试 | 路由、类型化认证与验证、HTTP 测试分批交付并入账。最近已提交的 `740da3e21` 通过套件与资源路由 Head 元数据、真实 HTTP 及九个三语 Artisan 示例验收。LR-02 整体仍在推进。 [路由](audits/00-02/lr-02-routing.md) · [认证](audits/00-02/lr-02-authentication.md) · [验证](audits/00-02/lr-02-validation.md) · [HTTP 测试与 Head](audits/00-02/lr-02-http-testing.md#head-套件与资源路由) |
| LR-06 三语文档准备 | `cc2f78c44` 已按固定 Laravel Rust 章节重排三语导航。逐章 API、示例及最终发布文档仍随实现验收。 [固定文档目录](plans/laravel-rebuild-baseline.md#文档导航核对) |

## 当前停点与验收边界

- **Inertia 仍在开发验收。** 已复现固定版适配器的发布清单要求 Rust 1.99，隔离源码探针可用 1.95 编译。正式应用接线和协议消费者仍待通过，不能从探针推定发布组合兼容。其余 LR-02 工作按[批次待办](todo.md#2-lr-02-http认证验证与测试)继续。
- **全仓及发布仍待验。** 已有定向证据按固定源码复用，已知基线失败、Linux 64 位生产与 Windows 发布实测，以及真实供应商和部署环境，按[当前交接](current.md)与[发布验收](todo.md#平台与发布条件)处理。
- **专项进展随各自账本更新。** Webhook、内容审核、AI、Tinker 及观测扩展的剩余范围与前置依赖见[专项开发优先级](todo.md#专项开发优先级)。

## 历史验收入口

- [早期进度归档（2026-11-10 至 2026-11-22）](audits/progress-history-2026-11-10-to-22.md)保留原逐批验收、提交和当时的停点。
- [历史交接归档](audits/handoff-history-2026-12-03.md)保留后续开发交接和专题验收入口。[核心功能历史对账](audits/core-closure-ledger.md)用于追溯原单元范围。
