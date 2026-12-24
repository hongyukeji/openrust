# REL-V01 分发前核查

<a id="rel-v01-p0-12-artifacts"></a>

## 候选快照与制品校验

2026-12-24 快进同步远程主线，核查基准 `b0d415efd2af60b6ffdedd39fd9d880fa37d8b8f`。应用、Linux 容器和文档制品各自保留已经验收的构建提交。三者均为该主线的祖先，根 Cargo.lock SHA-256 均为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。复核 Windows 到 Linux 候选之间的应用清单、应用目录、配置、迁移和部署配方一致。Rustdoc 批次修改了文档工具和部分 Rust 注释。Linux 容器候选到同步基准的应用、框架、锁文件和 Docker 配方一致。当前工作区版本为未发布的 `0.0.0`。

| 制品 | 固定构建提交 | 复算 SHA-256 或 OCI 索引摘要 |
| --- | --- | --- |
| Windows x64 轻量 ZIP | `8e97ccf109618dffea9d497e25602836d0b75e40` | `eb25a548e1e632ac76c151582254be766941b5054d9b2f2ec47e516878deecdb` |
| Windows x64 完整 ZIP | `8e97ccf109618dffea9d497e25602836d0b75e40` | `9d617a5f40923f94a666b58aebd6fb25c7db431b494f5edc20fe88d515109db6` |
| Linux x86_64 轻量镜像 | `2063985449eebc660b84011acf166208ba6279b0` | `sha256:0cd0bd9b122313572714ad246ae6fe75b7abe54022caf4c8fbc8dcd081a03269` |
| Linux x86_64 完整镜像 | `2063985449eebc660b84011acf166208ba6279b0` | `sha256:f5ee116fa5208d91f75e1c84d4e17fca3b1693e501b368ac06f682d6d2f6d855` |
| 独立 Rustdoc ZIP | `b833244414beed7b4f6551bf7bd211f64e24e228` | `df0f4dfb33a66b6e59afb628e634b704021c98ee1696d8c6a146fce284fdbd58` |
| 三语站点 ZIP | `b833244414beed7b4f6551bf7bd211f64e24e228` | `8301b04d5c2c484b07dee2c85fce9f16fad2a9461b1873a787c794b1f82c989a` |

- 两套 Windows ZIP 逐项校验 CRC、归档路径和构建清单。程序摘要、Rust 1.99.0、目标架构、1／45 个实际 feature、应用清单和迁移源文件摘要一致。轻量及完整预设分别逐字节核对 3／11 份随附许可和声明。[Windows 制品证据](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [P0-10 托管及后端](rel-v01-windows-hosting.md#rel-v01-p0-10-windows-task-host)
- 两套 Linux 镜像临时导出 OCI 归档，逐个核对 23 份唯一索引、清单、配置和层描述符的大小及 SHA-256。实际容器内 `/app/main` 和 3／11 份许可文件与已验记录一致。临时镜像归档已回收，既有本机镜像保留。[P0-09 镜像与运行证据](08-04/docker.md#rel-v01-p0-09-linux-default)
- Rustdoc 和站点 ZIP 分别检查 14,498 和 31,270 个条目。独立 Rustdoc 的 39 库清单和 4,368 项源码指纹与冻结源码一致，根目录与本地 `0.x` 目录中的两份嵌入清单均与独立快照匹配。正式 `0.x` 来源按发布矩阵继续跟踪。[P0-11 三语站点与浏览器证据](laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

守卫 `rel-v01-p012` 执行 `target/tmp/rel-v01-p012/verify-artifacts.py` 退出 0，日志位于同目录 `artifacts.log`。P0-09 至 P0-11 的部署、托管和浏览器实测复用原账本。制品和锁文件摘要均按现存本地文件复算。

<a id="rel-v01-p0-12-rollback"></a>

## 升级说明与回滚演练

核对 `CHANGELOG.md` 的未发布章节、三语升级指南的源码与配置迁移入口，以及部署页的更新和恢复步骤。原说明已经区分制品切换与数据库恢复。用目标源码的升级文档定位脚本确认本仓自带框架与文档目录对应。本轮按既有说明在隔离环境实测，并补齐下列发版操作顺序。[简中升级与部署](../../../docs/zh-Hans/prologue/upgrade.md) · [繁中升级与部署](../../../docs/zh-Hant/prologue/upgrade.md) · [英文升级与部署](../../../docs/en/prologue/upgrade.md)

1. 在变更前记下上一版和目标制品的实际摘要，保留配置及现用 `APP_KEY`。备份含业务行的数据库和持久存储，在隔离副本确认可恢复。`schema:dump` 用于结构和迁移账本，业务数据使用数据库备份。涉及不兼容迁移时，先排空并停止应用、调度器及 Worker 等写入方。[数据库迁移](../../../docs/zh-Hans/database/migrations.md) · [部署回滚](../../../docs/zh-Hans/getting-started/deployment.md#更新与回滚)
2. 选定已校验的目标制品，使用本次部署配置集中运行一次 `artisan migrate --force`，再检查 `migrate:status --pending=1`。处理挂载目录中的旧配置和路由缓存，使用目标制品重新生成。启动后检查 `/up`、业务 HTTP、Artisan 和启用的 Worker。
3. 优先确认旧程序能否读取升级后的结构、配置和队列任务。需要数据库恢复时先停止写入并确定备份后产生的业务写入如何保留，再恢复对应的业务快照、存储和旧环境设置。使用已验逆向迁移的前提是该迁移可安全保留所需数据。重新启动上一版时复核迁移账本、业务数据及实际入口。

| 本机演练 | 结果 |
| --- | --- |
| Windows x64 轻量 ZIP `803ba3d61` → `8e97ccf10` → `803ba3d61` | 核对两份程序摘要。三项 SQLite 迁移和业务行经过升级保留，新版 Artisan、HTTP 和实际数据库 Worker 通过。切回旧程序后，正向结构及数据探针仍存在。恢复 SQLite 备份、旧环境文件及存储标记后，三项迁移、旧版 HTTP 与 Worker 再验通过。四次 HTTP 进程均以 Ctrl+C 退出 0。 |
| Linux x86_64 Compose 轻量镜像 `cc91033ef` → `206398544` → `cc91033ef` | 核对每次运行的实际镜像摘要。PostgreSQL 18.7 使用 `pg_dump -Fc` 保存迁移与业务数据，更新后账本仍为三项。仅换回镜像时保留升级期间写入的结构、业务值和存储标记。停止应用后用 `pg_restore --clean --if-exists --single-transaction --exit-on-error` 恢复隔离库，再恢复配置和存储，旧版 Nginx 的 `/up`、首页及 API 404 均通过。 |

两轮使用独立测试数据，模拟的正向结构变更由验收夹具创建。完整预设的安装、重装及运行按 P0-09、P0-10 的既有证据复用。Windows 首轮控制台继承了忽略 Ctrl+C 状态，恢复控制台处理后全量重跑。两个守卫阶段均退出 0，日志见 `target/tmp/rel-v01-p012/{windows-rollback,compose-rollback,upgrade-doc-path}.log`。已回收测试数据库、临时部署及容器网络。

<a id="rel-v01-p0-12-licenses"></a>

## 依赖许可与分发随附材料

对实际安装清单和根锁文件分别运行 Rust 1.99.0 的 `cargo tree --locked --offline` 及 `cargo metadata --locked --offline`，按目标和依赖边去重。普通依赖图包含根包及其可达的过程宏，加计构建依赖时继续排除开发依赖。包数用于追溯 Cargo 解析结果。最终制品随附清单还要核对实际链接内容、运行环境及发行形态。[Cargo tree 字段说明](https://doc.rust-lang.org/nightly/cargo/commands/cargo-tree.html)

| 实际候选 | 普通依赖图 | 含构建依赖 |
| --- | ---: | ---: |
| Windows x64 轻量 | 450 | 471 |
| Windows x64 完整 | 850 | 871 |
| Linux x86_64 轻量 | 440 | 461 |
| Linux x86_64 完整 | 831 | 852 |

- 四组共 881 个包标识，许可字段有声明。834 份 registry `.crate` 实际摘要与锁文件一致。包内采集到的许可、声明文本逐项与已校验的原始归档比较。缺少独立文本时追溯包记录的上游提交，补齐可取得的原文。`selectors 0.35.0` 有原始源码中的 MPL 声明、确切源包和 Mozilla 许可原文。`eventsource-stream 0.2.3`、`kbkdf 0.1.0-rc.1`、`serde-save 0.1.1`、`simd_helpers 0.1.0` 的许可表达式已核对，锁定包及其固定上游源码尚未定位到可随附的原声明文本。分发责任人须确认对应声明或批准替换并复验。[Apache 2.0 许可](https://apache.org/licenses/LICENSE-2.0.html) · [MPL 2.0 第 3 节](https://www.mozilla.org/en-US/MPL/2.0/#responsibilities)
- 随附的 OpenRust、Rust 标准库及可选 Webhook 许可已在实际 ZIP 和镜像逐字节核对。补充证据包含普通依赖图中 8 项 MPL 对应源码，其中 7 份来源为经锁校验的 crate，1 份为与制品一致的仓内 `crypto-glue` Git 归档。正式分发时需把适用的第三方声明和源码获取说明纳入交付。两套 Windows `main.exe` 都实际导入 VCRUNTIME140 与 UCRT，ZIP 中无 DLL。两套 Debian 镜像各有 106 个相同版本的已装系统软件包，逐项核对随附版权文件并读取真实动态链接结果。[Debian 版权文件说明](https://www.debian.org/doc/debian-policy/ch-docs.html#copyright-information)
- 站点锁文件有 130 项 npm 包记录，与原构建环境对照确认 105 项已安装并收集对应许可文本。用 Rust 1.99.0 新生成的最小 Rustdoc 核对独立快照及站点两处 API 目录的 7 份静态版权文件。前端构建依赖清单随证据留存，正式站点仍需确认最终对外分发的资源和声明。[P0-11 已验站点](laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

本地 `target/tmp/rel-v01-p012/candidate-dependency-evidence.zip` 的 SHA-256 为 `a431dfe9d23e734e2ec30b5fe4000dddd56ade4f5f70fb587597f2bc08620143`。打开归档复验 CRC、清单及对应文件摘要。`license-inventory.json`、`SHA256SUMS.local`、`OCI-DIGESTS.local` 和相关日志位于同目录。构建守卫的依赖核查、许可证据与最终摘要阶段均退出 0。六份原制品保持已验摘要，补充证据包单独保存供后续确认随附范围。

<a id="rel-v01-p0-12-approval"></a>

## 目标环境与正式分发批准

| 待验范围 | 恢复条件 |
| --- | --- |
| 原生平台及服务托管 | 提供 Linux x86_64 隔离实机及非交互 Docker 权限。Windows 需 ARM64 实机、独立无 Rust/MSVC 主机及授权的系统级 SCM 和服务账号。Hyper-V Linux、Windows 容器、macOS 实机及签名公证按选入的交付范围执行。 |
| 外部部署、文档及真实服务 | 确认生产域名、TLS 和目标部署权限。选定独立 `0.x` 文档来源及托管前缀，复验实际站点。供应商账号和正式服务仅按获准的首发范围验收。 |
| 许可随附和分发批准 | 核准未定位的声明、正式随附文本及源码获取方式，在实际交付制品上复算最终摘要。由发布责任人确认版本、渠道、目标硬件和用户验收，取得明确分发授权后进入正式发布流程。 |

[P0-09 原生环境与权限](08-04/docker.md#rel-v01-p0-09-linux-full) · [P0-10 实机与外部条件](rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external) · [候选发布矩阵](../todo.md#rel-v01-candidate-matrix)
