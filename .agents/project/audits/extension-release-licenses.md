# 扩展组合依赖与 SQLite 发行声明

## 968058847 Windows x64 完整预设 ZIP {#rel-v01-968058847-windows-full-zip}

原生 Windows x64 MSVC 与 Rust 1.99.0 按相同冻结源码及 69 项安装投影，在 32 GB 停线清理后顺序重建。守卫 `rel-v01-8e97c` 运行锁定的 `standalone` Release，2,198.33 秒退出 0。制品核对 44 项显式默认 feature、含 `standalone` 的 47 项实际 feature、46 个归档条目及 20 份应用迁移源码摘要。

| 制品 | SHA-256 |
| --- | --- |
| `main.exe` | `1f80b2576ccb33d57388212818650b7eeb72a56db3f26ea3d805ca4af611b69a` |
| `openrust-windows-x64-full-968058847.zip` | `47215561eb54143bfbe47c99303e224f3bc73e6e489b00053e20c2432773d6cd` |
| `windows-full-licenses.zip` | `a5b87912403cc0be12a0bcf712cf5e23db8e9cde8bebc19974e6c537a6dc540c` |

随附许可包核对 1,593 个归档条目、850 项锁定普通依赖和八份 MPL 对应源码。两套 PE 均为 AMD64 控制台程序，直接导入 VCRUNTIME140 和 UCRT。完整制品嵌入的 Pulse 看板脚本与候选源码一致。原始记录在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `windows-full-delivery-current.log`、`windows-full-artifact-contract.log` 和 `SHA256SUMS.windows-full`。 [完整 ZIP 托管](rel-v01-windows-hosting.md#rel-v01-968058847-windows-full-hosting)

## 968058847 Windows x64 轻量预设 ZIP {#rel-v01-968058847-windows-default-zip}

原生 Windows x64 MSVC、Rust 1.99.0 使用冻结源码 `968058847b995da88062e842cf2fd66313906ec8`，经守卫执行 `cargo build --locked --offline --release --jobs 6 --features standalone --bin main`，877.95 秒退出 0。制品归档检查 16 项 CRC、实际内容、锁文件和应用迁移。PE 头为 AMD64 控制台程序，直接导入 VCRUNTIME140 和 UCRT。程序验证轻量预设未嵌入 Pulse 看板脚本。

| 制品 | SHA-256 |
| --- | --- |
| `main.exe` | `2107f9bb76ad526c243b25cd31b447066c803b9f9d1c6d407c70fdefce046bdc` |
| `openrust-windows-x64-default-968058847.zip` | `ecd3f27b5a911ca20195f0a951c306dfbbc317e2ca47d5635c862a7cf524c5f8` |
| `windows-default-licenses.zip` | `ce6e5cd599bc8e236eee463bea98c8100f82f3ac6bdb83ee6e5b92d650c25fb3` |

随附许可包的 881 个归档条目、450 个普通依赖和四份 MPL 对应源码校验通过。实际程序通过三库、ConPTY、登录会话与 Worker 恢复。原始记录在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `windows-release-current.log`、`windows-default-delivery-current.log`、`windows-default-hosting-resume.log`、`windows-default-artifact-contract.log` 和 `SHA256SUMS.windows`。 [托管与独立制品](rel-v01-windows-hosting.md#rel-v01-968058847-windows-default-hosting)

## fa485da85 Windows x64 完整预设 ZIP {#rel-v01-fa485da85-windows-full-zip}

原生 Windows x64 MSVC 与 Rust 1.99.0 使用同一冻结源码及 69 项安装投影。构建守卫 `rel-v01-8e97c` 执行锁定的 `standalone` Release，1,983.95 秒退出 0。核对 44 项显式默认 feature、含 `standalone` 的 47 项实际 feature、46 个归档条目的 CRC 与内容，以及 20 份应用迁移源码摘要。

| 制品 | SHA-256 |
| --- | --- |
| `main.exe` | `c4799306ddd0d91f81b9c8281a1985f9882789365029f85ecc206969f2c54925` |
| `openrust-windows-x64-full-fa485da85.zip` | `351177cbe44581ccd738cfda5e1364431ed86aa1a012640f94de59771fd193a7` |
| `windows-full-licenses.zip` | `b4d4c407f27e0d8123b82a53446fa415e993cff41841756d77317a493f133ad4` |

许可包核对 1,593 个条目、850 项锁定普通依赖和八份 MPL 对应源码。两套程序的 PE 头均为 AMD64 控制台应用，直接导入 `VCRUNTIME140.dll` 与 UCRT API 集，均无 `sqlite3.dll` 直接导入。完整预设从解包目录实际启动，复验 94 条 MySQL 迁移、Redis Worker、HTTP 和 Artisan。 [完整 ZIP 托管](rel-v01-windows-hosting.md#rel-v01-fa485da85-windows-full-hosting)

原始记录为 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/` 的 `windows-full-delivery-current.log`、`SHA256SUMS.windows-full` 和 `windows-both-pe.log`。

## fa485da85 Windows x64 轻量预设 ZIP {#rel-v01-fa485da85-windows-default-zip}

使用冻结源码 `fa485da8519744adf507c3b5217795a43a602a3a`、原生 Windows x64 MSVC 和 Rust 1.99.0，由守卫 `rel-v01-8e97c` 运行 `cargo build --locked --offline --release --jobs 6 --features standalone --bin main`。构建在 894.22 秒退出 0。归档核对 16 个条目的 CRC、实际文件内容、`standalone` feature、锁文件和应用迁移。

| 制品 | SHA-256 |
| --- | --- |
| `main.exe` | `48079fb38730bdcd83f8990c521620bef05db67bdc165bc15ab6658d7c2ef5c7` |
| `openrust-windows-x64-default-fa485da85.zip` | `4e72f789248d3377c305bef01b0dd400a0c4b96b41136547d3c3fc6bd9391261` |
| `windows-default-licenses.zip` | `fa9e83d359498443247b8dcec18aa822ffa32c1a97600d043ad040ef19159069` |

PE 头为 AMD64 控制台应用，直接导入包含 `VCRUNTIME140.dll` 和 UCRT API 集，无直接的 `sqlite3.dll` 导入。许可核对 881 个 ZIP 条目、450 项锁定普通依赖和四份 MPL 对应源码。三个隔离数据库均使用解包的程序通过迁移、实际 HTTP、Artisan 与 Worker。 [托管与 ConPTY](rel-v01-windows-hosting.md#rel-v01-fa485da85-windows-default-hosting)

原始记录为 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/` 的 `windows-release-current.log`、`windows-default-delivery-current.log`、`SHA256SUMS.windows` 和 `windows-default-pe.log`。

## 16b3311bd Windows x64 完整预设 ZIP {#rel-v01-16b3311bd-windows-full-zip}

从同一冻结源码复用验收通过的 69 项安装投影。原生 Windows x64 MSVC 用 Rust 1.99.0，经守卫 `rel-v01-8e97c` 运行 `cargo build --locked --offline --release --jobs 6 --features standalone --bin main`，2,183.09 秒退出 0。核对 44 项显式默认 feature 和含 `standalone` 的 47 项实际 feature。归档的 46 个条目均通过 CRC 与内容验证，并保存 20 份应用迁移源码的摘要。

- `main.exe` SHA-256 为 `8e52f31858e05c7bbb107536865672ffbc1a1ea99a56b88460cb2bb7b1e10ad1`。
- `openrust-windows-x64-full-16b3311bd.zip` SHA-256 为 `b0717df9f750d2de326f7343248c8c8de6730fa2d00f1cf9a859911a1b28270d`。
- `windows-full-licenses.zip` SHA-256 为 `b222ad986be460ab54a9ad6f43fa8646f03d7f6fe48bcad2d7578dec3aa253d2`。逐项核对 1,593 个条目、850 项锁定普通依赖和八份 MPL 对应源码。

从实际归档解包，以隔离 MySQL 8.4.13、Redis 8.12.0 验证包发现、Passport 密钥、HTTP、Artisan 和 Worker。94 条迁移重复执行与关停恢复后账本一致。 [同候选托管](rel-v01-windows-hosting.md#rel-v01-16b3311bd-windows-hosting)

同候选两套程序的 PE 头均为 x86-64 控制台应用。实际直接导入含 `VCRUNTIME140.dll` 及 UCRT API 集，均无 `sqlite3.dll`。复核输出为同目录的 `windows-candidate-pe-headers.json` 和 `windows-candidate-pe-imports.log`。

证据在 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/` 的 `windows-full-delivery-current.log`、`SHA256SUMS.windows-full` 和 `windows-full-probes/`。

## 16b3311bd Windows x64 轻量预设 ZIP {#rel-v01-16b3311bd-windows-default-zip}

冻结候选 `16b3311bd211037020c4fd1ffbbf6c87b1531d33` 的隔离源码在原生 Windows x64 MSVC 上使用 Rust 1.99.0。守卫 `rel-v01-8e97c` 执行 `cargo build --locked --offline --release --jobs 6 --features standalone --bin main`，781.66 秒退出 0。归档核对 16 个条目的 CRC 与内容、唯一 `standalone` feature、锁文件和四份应用迁移源码摘要。

- `main.exe` SHA-256 为 `8c0fcc89d69b6ec0c1d0d008f7cc16927808a346303e2c6acf4fe6f0e6a92f34`。
- `openrust-windows-x64-default-16b3311bd.zip` SHA-256 为 `f9ca677481b59ca763eadc4de96b7a7f6e136974073573172e5abf54298a1e97`。
- `windows-default-licenses.zip` SHA-256 为 `ea29a99456044654c62045cbe446d83005d9a1d8c61c55b974a0dc978a32c278`。逐项核对 881 个条目、450 项锁定普通依赖及四份匹配的 MPL 源码。

守卫 `rel-v01-windows-full-check` 从独立程序和 ZIP 分别运行部署冒烟。SQLite、隔离 MySQL 8.4.13 与 PostgreSQL 18.7 实测迁移重跑、配置和路由缓存、实际 HTTP 及独立数据库 Worker。SQLite 另验目录搬迁、缓存恢复和维护模式。ConPTY 通过密码隐藏、失败后取消和原配置保留。临时计划任务在受限交互令牌下自动替换异常退出进程，Ctrl+C 后正常退出，随后手动恢复 HTTP 和 Worker，迁移账本仍为同样的三条记录。

制品、校验和及日志位于 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/`，对应 `SHA256SUMS.windows`、`windows-release-current.log`、`windows-default-delivery-current.log` 和 `windows-default-probes/`。独立无工具链主机、系统级 SCM、ARM64 和正式渠道按目标环境记录。 [Windows 外部条件](rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external)

<a id="rel-v01-5af36abe7-windows-full-zip"></a>

## 5af36abe7 Windows x64 完整预设 ZIP

原生 Windows x64 MSVC、Rust 1.99.0 使用冻结候选 `5af36abe7` 和通过验收的 69 项安装结果投影，以 `cargo build --locked --offline --release --jobs 6 --features standalone --bin main` 构建。守卫构建耗时 2,216.44 秒，退出 0。清单有 44 个显式默认 feature，实际启用集合共 47 个，含 `standalone` 和由 `admin` 间接启用的 `admin-api`、`admin-excel`。组包逐项确认 46 个条目的 CRC 和内容，以及 20 份应用迁移源码的摘要。 [完整预设来源](08-04/docker.md#rel-v01-5af36abe7-linux-full)

- `main.exe` SHA-256 为 `dfe0e6569f5be75d0bdb7bd18b6f2bce3f71310aab1a0f2fe69c3d38db7f3fbf`。
- `openrust-windows-x64-full-5af36abe7.zip` SHA-256 为 `53f5a74816259963269d929549c76505a9248e0b52390e3ca0882d6a5a2c1059`。

归档包含项目、Rust 工具链、Webhook 和 Passkeys 等许可与声明。守卫在独立目录解包后，通过 MySQL 8.4.13、Redis 8.12.0、94 条迁移和空重跑、Artisan 缓存、真实 HTTP 与 Worker。终止与重新启动按同一 ZIP 的 Windows 计划任务复验。 [完整托管证据](rel-v01-windows-hosting.md#rel-v01-5af36abe7-full-hosting) · [许可及收件验证](rel-v01-distribution.md#rel-v01-5af36abe7-full-platform-download)

构建、组包及实际消费者日志位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `windows-full-retry.log` 和 `windows-full-delivery.log`。首次构建遇到 32 GB 停线。把闲置的 Tinker 夹具移出带锁测试输出目录并保留原 Cargo 锁，守卫持锁回收 44,817,829,888 字节，然后用同一工具链与缓存路径复跑。重建完成后按清单计算间接 feature 并复用已保存的程序组包。

<a id="rel-v01-5af36abe7-windows-default-zip"></a>

## 5af36abe7 Windows x64 轻量预设 ZIP

从冻结提交 `5af36abe76733f0b9448770d2e0fbc41e2f03be9` 的隔离源码，经 `rel-v01-8e97c` 在原生 Windows x64 MSVC 与 Rust 1.99.0 下运行 `cargo build --locked --offline --release --features standalone --bin main`，723.23 秒退出 0。只启用 `standalone`。独立程序与打包后的 ZIP 分别通过 `scripts/release_app_smoke.py`。打包逐项核对 16 个条目的内容、CRC、许可、Cargo 清单、锁文件与四份应用迁移源文件。

- `main.exe` SHA-256 为 `b6aa4d9e3ed2500c3bded749dcc6cf8798332dc405d1e2abf64ba4a0479f1c53`。
- `openrust-windows-x64-default-5af36abe7.zip` SHA-256 为 `e8325684916b39e3df1ec6b9bf30367994025d2bf27b93e2e6c417c80e8051d8`。

SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 均从同一 ZIP 在空工作目录和仅含 System32 的应用 PATH 下验收。三库通过迁移和空重跑、独立 Worker 退出及重启、配置和路由缓存、HTTP 200／JSON 404 与 Ctrl+C 关停。MySQL 和 PostgreSQL 分别查询实际迁移账本，重跑前后保留相同的三条记录与批次。SQLite 另验含空格的部署目录、维护模式恢复、无效配置和命令拒绝、损坏缓存恢复以及文件缓存配数据库队列。真实 ConPTY 验证安装向导隐藏输入、连接失败后可取消及原配置保留。

制品和原始结果位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/`，对应 `windows-release.log`、`windows-databases.log` 和 `default-terminal/`。MySQL 与 PostgreSQL 使用专属临时 Docker 夹具。独立无工具链主机、SCM 和 ARM64 仍按目标平台验收。 [同候选完整预设](#rel-v01-5af36abe7-windows-full-zip) · [Windows 登录会话托管与 Docker Desktop 后端](rel-v01-windows-hosting.md#rel-v01-5af36abe7-default-hosting)

## c0f3ffe41 Windows x64 轻量预设 ZIP {#rel-v01-c0f3ffe41-windows-default-zip}

从 `c0f3ffe41a51f23111d307c2f3e6b73cc9910adc` 的隔离源码，经守卫 `rel-v01-8e97c` 运行 `cargo build --locked --offline --release --features standalone --bin main`。原生 Windows x64 MSVC、Rust 1.99.0，构建 714.00 秒退出 0，单独运行独立部署冒烟亦通过。只启用 `standalone`。ZIP 共 16 个条目，SHA-256 为 `fb3c8d3127bf4a2d956743d3dd080c02e3ae230a143e35bede2f3e76726aa907`，程序 SHA-256 为 `99f45d29afd3afec96597fa48e53ed6088f60d5aa9159b89783fffeac6617e11`。打包检查逐条核对 CRC、内容摘要、三份许可、Cargo 清单、锁文件与四份应用迁移源码摘要。

从同一 ZIP 解包，在空工作目录和仅含 System32 的程序 PATH 环境分别运行 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。三库均通过三条迁移及无待执行项的重跑、独立 Worker 重启、配置和路由缓存、实际 HTTP 200／404 和 Ctrl+C 正常关停。SQLite 另验带空格目录搬迁、无效配置和命令拒绝、维护模式恢复、损坏的配置缓存恢复，以及文件缓存配数据库队列。真实 ConPTY 的安装向导验证密码未回显、数据库连接失败后取消及原配置保留。两个服务端数据库均为独立的临时 Docker 夹具。

日志及制品位于 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/`，对应 `windows-release.log`、`windows-distribution-retry.log`、`windows-db-terminal.log`。Windows 完整预设、服务托管和 Docker Desktop 已有证据仍按原快照记录。独立无工具链主机、SCM 与 ARM64 按目标平台跟踪。 [匹配许可与收件验收](rel-v01-distribution.md#rel-v01-c0f3ffe41-windows-licenses)

<a id="rel-v01-8e97c-windows-full-zip"></a>

## REL-V01 候选的 Windows x64 完整预设 ZIP

`8e97ccf10` 的安装后应用在原生 Windows x64 MSVC 使用 Rust 1.99.0，经守卫 `rel-v01-8e97c` 执行 `cargo build --locked --release --bin main --features standalone`。安装器生成的 44 个默认 feature 和根锁文件沿用实测结果。初次打包准备漏收 `bootstrap/providers.rs`，生成应用出现未注册 Provider 的编译警告，打包检查随即拒绝。随后用该组合的 Artisan 在隔离源码运行 `install:resources --extensions=full --no-interaction`，补齐唯一缺失的 Provider 注册文件。重编退出 0，复用依赖缓存。日志 `release-full-projection.log`、`release-repair-projection.log` 和 `release-full.log`。[完整安装证据](00-03/init-full.md#rel-v01-8e97c-windows-install)

- `openrust-0.0.0-windows-x64-full.zip` 共 46 个条目，SHA-256 为 `9d617a5f40923f94a666b58aebd6fb25c7db431b494f5edc20fe88d515109db6`。程序 SHA-256 为 `9c9888a1192f2c720ab74d822bf240978dd653a5ef1785d6ec3ee23b9b5a3625`。随附构建清单记录 45 个应用 feature（含 `standalone`）、应用迁移目录的 20 份源码摘要（含 `mod.rs`）、工具链和输入锁文件。逐项核对归档原文，归档包含运行资源和环境样例。
- 经 `tests/acceptance` 的 `webhook-licenses` Rust 验收程序核对依赖固定版本及校验和。用 `--zip`、Rust 工具链版权报告和两个 `--package` 参数复查 ZIP，根许可、Rust 版权报告及 Webhook 双包声明共 11 份均与原件逐字节一致。
- 从 ZIP 解包后，在空工作目录和仅含 System32 的应用进程 PATH 下，连接隔离 MySQL 8.4.13 与 Redis 8.12.0。包发现、Passport 密钥、实际 MySQL／Redis 配置、Admin 和注册路由均通过。迁移账本 91 项，第二次迁移无待执行项且账本不变。确认任务在消费前未完成，再经独立 Redis Worker 消费并读到结果。
- 制品从中文目录搬迁至含中文和空格的新路径，配置及路由缓存前后均通过真实 HTTP。首页、健康检查和静态资源返回 200，未知 API 的 GET 与 POST 返回 JSON 404。两次 Ctrl+C 关停均退出 0，搬迁后的路由与迁移账本保持一致。

归档、摘要、构建清单和日志位于 `target/tmp/rel-v01-8e97c/`。无工具链的独立主机、Windows SCM、ARM64 和正式分发继续按目标矩阵验收。

<a id="rel-v01-8e97c-windows-default-zip"></a>

## REL-V01 候选的 Windows x64 轻量预设 ZIP

同一候选 `8e97ccf10` 的根应用未启用可选扩展。使用原生 Windows x64 MSVC、Rust 1.99.0 和相同锁文件，经守卫 `rel-v01-8e97c` 执行 `cargo build --locked --release --bin main --features standalone`，602.84 秒退出 0。`openrust-0.0.0-windows-x64-default.zip` 共 16 个条目，SHA-256 为 `eb25a548e1e632ac76c151582254be766941b5054d9b2f2ec47e516878deecdb`，程序 SHA-256 为 `397dfb3f84bd4caaaa73141bde0a8e98881889131f55b60e341b6b47159c15db`。构建清单仅记录 `standalone`，附 3 个应用迁移及其 `mod.rs` 的摘要。Rust 许可验收工具复核根许可、第三方声明和 Rust 标准库版权报告，3 份均与原件逐字节一致。

- `scripts/release_app_smoke.py --zip` 在空工作目录、仅含 System32 的应用进程 PATH 环境运行解包后的程序。SQLite 保留 3 条迁移记录，通过数据库缓存、文件缓存及独立数据库 Worker 重启。无效语言和未定义队列连接分别由 HTTP 进程和 Artisan 拒绝启动。目录搬迁、配置损坏恢复、维护模式开关、HTTP 和两次 Ctrl+C 关停通过。
- 同一 ZIP 在隔离 MySQL 8.4.13 和 PostgreSQL 18.7 上分别验收。两库各执行 3 项适用迁移，重跑后账本一致且无待执行项。实际数据库 Worker 接收暂停及重启信号后正常关闭，随后新 Worker 在空队列上正常退出。配置和路由缓存通过，首页、健康检查及静态资源返回 200，未知 API 的 GET 与 POST 返回 JSON 404，两个进程均正常关停。
- 从同一 ZIP 提取并校验程序，使用真实 Windows ConPTY 运行 `install:init --extensions=api`。密码输入未回显，连接失败后可取消，并保留原配置及路由状态。纯 API 正向消费继续引用已通过的 R7 场景。[R7 验收入口](admin-r7-pages.md#复跑和原始证据)

归档、摘要及独立制品日志位于 `target/tmp/rel-v01-8e97c/`，ConPTY 日志位于其 `default-terminal/`。

经守卫 `rel-v01-e8f3-archive-contents` 核对 `e8f3ca6ba` 的 Debian Bookworm amd64 独立归档。25 个条目均为普通文件或目录。三份许可、环境样例及三份运行资源与原件逐字节一致。程序具有可执行权限，构建清单中的提交、Rust 1.99.0、`standalone`、锁文件与程序摘要均匹配，归档摘要与 `SHA256SUMS` 一致。经守卫 `rel-v01-e8f3-archive-abi` 核对 ELF 使用 `/lib64/ld-linux-x86-64.so.2`，直接依赖 `libpcre2-8.so.0`、`libgcc_s.so.1`、`libm.so.6`、`libc.so.6` 及加载器，引用的最高 glibc 符号版本为 `GLIBC_2.34`。实际运行证据见[最低工具链账本](rel-v01-msrv.md)，核对日志位于 `target/tmp/rel-v01-docker-e8f3ca6ba/`。

复验 `db25d219e` 默认 amd64 Docker 镜像 `sha256:da9c8b51c50c90d9379df4f28a9c3aa12a1d5545928afcf164f11611ebeac386`。经守卫 `rel-v01-docker-files-db25d219e` 从实际镜像读取三份随附文件的 SHA-256。`LICENSE` 和 `THIRD_PARTY_NOTICES.md` 与冻结源码逐字节匹配，`COPYRIGHT-library.html` 与 `rust:1.99.0-bookworm` 实际 sysroot 原件匹配，摘要为 `5647be074c8edf7339fd863055923a8fc80bc5610a8d4661ec3b767b9d392c27`。完整预设及最终制品按各自实际启用组合验收。

Windows x64 的两份历史部署归档已通过可重复的 `tests/webhooks_licenses.py --zip` 复验。经守卫 `rel-v01-zip-licenses` 使用 Rust 1.99.0 的标准库版权报告原件，默认归档的 3 份和完整预设归档的 11 份许可文件均逐字节匹配。将完整归档按默认组合检查时，脚本按预期报告多出的 Webhook 许可。归档摘要见下列对应记录。最终交付归档按实际启用的包复验。

## 框架与路由宏的源码归档清单

Windows x64 在 `8146ddb0e` 使用 Rust 1.99.0 经构建守卫执行 `.agents/project/tools/check_branding.py --cargo-package-list`。锁定离线 Cargo 清单分别含框架 2,784 项、路由宏 56 项。包内来源索引、引用路径、固定提交及 MIT 授权原文复核通过，品牌检查的 16 项回归也通过。最终平台二进制与容器的许可随附继续按制品复验。

## Windows x64 完整预设锁定依赖

完整预设的 Windows x64 独立制品打包后逐文件核对 50 个归档条目，包含根许可、Rust 标准库版权报告及 Webhook 双包随附声明，共 11 个许可和声明文件。ZIP SHA256 为 `6895f009c4db3d32bfcec234ec5a1d96d55f2cfcdd33b4a06e9653c36bee6bce`。守卫 `rel-win-full-unpack` 使用解包内容在隔离 MySQL 8.4.13 和 Redis 8 上复跑迁移、双副本共享会话、头像清理 Worker 和双因素验收，退出 0。归档与日志位于 `target/tmp/rel-win-full-fea/`。

2026-12-17，基于 `fea962455` 源码与已验收安装器的生成内容，冻结完整预设清单。Cargo.toml SHA256 为 `96FC5E2167CEC92D3C346D97F50BB8B96972038E37296BB3AD4CCCC551F315F3`，Cargo.lock SHA256 为 `D47DC4340ACC95A9C40A3BF6FFE745338E7397045D32A93401A3F6B294FE4C8D`。使用 Rust 1.99.0 经守卫 `rel-win-full-graph` 执行 `cargo tree --locked --offline --target x86_64-pc-windows-msvc --edges normal,build --features standalone`，记录 836 个唯一依赖图节点，均声明许可。反向图确认 `sqlx 0.9.0` 由 EVM 钱包靓号扩展引入，锁定图中存在 `sqlx-core` 和 `sqlx-sqlite`。日志 `target/tmp/rel-win-full-fea/dependencies.log`。完整制品的许可随附继续验收。

## Windows x64 默认独立部署归档

P0-10 使用 `803ba3d61` 的默认独立 ZIP，在 Windows x64 的中文及空格路径下重新解包和搬迁。守卫 `rel-win-x64-unicode-803` 以 `--tmp-dir` 指定 `发布验收 中文目录`，运行 `tests/release_app_smoke.py --zip`，退出 0。通过 SQLite 迁移重跑、Artisan 退出码、路由与配置缓存、独立数据库 Worker 重启、文件缓存、HTTP 静态文件及两次优雅关停。日志位于 `target/tmp/rel-win-x64-803ba3d61/unicode-path.log`。Windows 服务管理器、ARM64 和最终候选仍待验收。

P0-10／P0-12 使用 `803ba3d61` 的 Rust 1.99.0 `standalone` Release 生成本地 Windows x64 测试 ZIP。SHA-256 为 `3670083d1b2db1215a801f3270ea1baccd9a827d167c8fc1f8a59687c3997d1f`。守卫 `rel-win-x64-package-803ba3d61` 校验 17 个归档条目、构建元数据、程序与随附文件的摘要。`rel-win-x64-zip-smoke-803ba3d61` 从同一 ZIP 解包后通过 SQLite 迁移重跑、Artisan、Worker 重启、缓存、HTTP、带空格路径搬迁和两次关停。许可脚本首次在 Windows GBK 环境读取第三方声明时解码失败。将脚本的文本输入显式设为 UTF-8 后，经 `rel-win-x64-zip-licenses-803ba3d61` 在 Python `-X utf8=0` 下通过，三份许可文件均与对应原件逐字节一致。归档和日志位于 `target/tmp/rel-win-x64-803ba3d61/`。最终候选、独立无工具链主机和 Windows 服务管理器验收仍开放。

`05a6858e4` ZIP 内的 `main.exe` 与用于分析的程序 SHA-256 一致，均为 `0e0b7ed45d13c63dd2bbd5b690404d5ce5c18d12038e8ab81396ea940cca1285`。经守卫 `rel-v01-win-x64-pe-imports` 使用 WSL2 的 `objdump -f -p` 检查，确认为 x86-64 Windows 控制台程序，直接导入 `VCRUNTIME140.dll` 和多个 UCRT API 集，直接导入表中无 `sqlite3.dll`。记录见 `target/tmp/rel-win-x64-05a6858e4/pe-imports.log`。

`05a6858e4` 的 Rust 1.99.0 默认独立 Release 已生成本地 ZIP，SHA-256 为 `1c7eb286183ce490e65b17b3abd33f8cd947eee6948cddc9b747c7266061ddc8`。核对 17 个归档条目、空运行目录和程序摘要，确认归档不含运行时环境文件、数据库或日志。经守卫 `rel-win-x64-zip-licenses-05a6` 验证三个许可文件与原件逐字节一致。守卫 `rel-win-x64-zip-smoke-05a6` 解包后验证 SQLite 迁移重跑、Artisan、Worker 重启、缓存、HTTP、带空格的路径搬迁及两次 Ctrl+C 关停，退出 0。归档、`SHA256SUMS` 和日志位于 `target/tmp/rel-win-x64-05a6858e4/`。独立无工具链主机和 SCM 继续按最终候选验收。

复用 `c4e8a82c3` Windows x64 ZIP 和 `f06bdb65d` WSL2 x86_64 tar.gz，分别经守卫 `rel-win-x64-zip-relocate` 和 `rel-v01-linux-archive-relocate` 通过搬迁回归。首次关停后把解包目录移动到含空格的新路径，从原独立工作目录生成两类缓存并重新启动。搬迁前后静态文件均返回 200 且正文逐字节一致。两次进程均正常关停，搬迁后的路由清单及三条 SQLite 迁移记录保持一致。日志分别为 `target/tmp/rel-win-x64-c4e8a82c3/zip-relocate.log` 和 `target/tmp/rel-v01-linux-archive-f06bdb65d/relocate.log`。

`c4e8a82c3` 的 Rust 1.99.0 默认独立 Release 制品已生成本地 `openrust-0.0.0-windows-x64.zip`，SHA-256 为 `c49f0f887740a0ea55f827f882664046725ba66215c89ee163068f52335bc832`。守卫 `rel-win-x64-zip-licenses-c4e8` 复核根许可、第三方声明和 Rust 标准库版权报告均与原件逐字节一致。守卫 `rel-win-x64-zip-smoke-c4e8` 从 ZIP 解包后，在独立工作目录和仅含 System32 的进程 PATH 下通过 SQLite 迁移与重跑、Artisan、数据库 Worker 重启、配置与路由缓存、HTTP 及两次 Ctrl+C 关停。归档和日志 `zip-smoke.log` 位于 `target/tmp/rel-win-x64-c4e8a82c3/`。独立无工具链主机、Windows 服务管理器和最终候选复验仍开放。

主线 `bf4e7da42` 加本批测试改动，经守卫 `rel-v01-zip-cache` 运行 `tests/release_app_smoke.py --zip <归档>`。同一历史归档先无缓存运行并通过 Ctrl+C 关停，再从独立工作目录生成配置和路由缓存。缓存写入解包目录，重启后首页和健康路由均返回 200，未知 API 的 GET 与 POST 均返回 JSON 404。清除两类缓存后，路由清单与启动前一致，SQLite 仍可读取三条迁移记录。

在 `0c6ea8445` 加本批测试改动上，经守卫 `rel-v01-zip-shutdown` 从同一个解包目录连续启动同一默认归档的应用两次。两次均通过首页、健康路由及未知 API GET、POST 断言。每次向独立 Windows 控制台发送 Ctrl+C，进程均以状态 0 退出。第二次关停后，SQLite 迁移账本仍可读取且保留三条记录。服务管理器及最终候选仍随发布矩阵验收。

在 `675b1c17e` 加本批测试改动上，通过守卫 `rel-v01-zip-smoke` 执行 `tests/release_app_smoke.py --zip <归档>`，复验下列同一默认归档。使用归档中的程序、资源和 `.env.example`，在空工作目录、仅含 System32 的进程 PATH 及显式 `localhost` 对外地址下，通过密钥生成、SQLite 迁移及重跑、Artisan 退出码、数据库 Worker 重启、缓存清理及四项 HTTP 断言。已有 `--standalone` 入口也通过。此轮范围为历史默认归档，最终候选和完整预设按各自矩阵复验。

同一归档以守卫 `rel-win-default-cache` 补验生产环境缓存。从独立工作目录执行 `config:cache` 与 `route:cache`，确认产物写在解包目录的 `storage/framework/config.json` 和 `storage/framework/cache/routes.json`。使用缓存启动时健康检查和欢迎页均为 200。执行 `route:clear` 和 `config:clear` 后，`route:list --json` 与生成缓存前一致。日志 `target/tmp/rel-win-full-fea/default-package/verify-cache-retry.log`。

2026-12-17，在 Windows x64 以 Rust 1.99.0 构建的 `c4d72d5f0` 默认独立制品上预验发行归档。打包采用同一提交中的运行资源、`.env.example`、`LICENSE` 与 `THIRD_PARTY_NOTICES.md`，以及构建工具链的 `COPYRIGHT-library.html`。归档解包后逐字节核对三个许可文件和可执行文件，确认归档内无运行时 `.env`。归档 SHA256 为 `e229197f2b642c90e5411f900442d70fa35a6354648f4ad636795d92352468ef`。在空工作目录通过解包后的二进制运行密钥生成和三份 SQLite 迁移，健康检查与欢迎页均返回 200。完整预设和正式候选的许可随附继续验收。

## 五个目标的锁定依赖图

在源码 `f236bb1ef78f5b743eb11d6edba1620aac1a46f6` 上，用 Rust 1.94.0、cargo-deny 0.20.2 和同一份 `Cargo.lock` 核对扩展组合。关闭默认特性，启用 `webhook-client,webhook-server,translate,pay,localization-database,content-moderation,reverb,cashier,new-relic`。存储、短信与 Lang Loader 的基础能力随框架进入依赖图。

对每个目标运行 `cargo tree --locked --target <target> --edges normal,build` 和 `cargo deny --exclude-dev --locked --target <target> list --format json --layout crate`。按包名和版本去重，五组结果逐项一致，许可字段均非空。补齐本地缓存中缺少的两个锁定 Linux 依赖后，对五个目标离线重跑，输出与首次成功结果逐字节一致。

| 目标 | Cargo 包版本数 | cargo-deny 包版本数 |
| --- | ---: | ---: |
| `aarch64-apple-darwin` | 597 | 597 |
| `x86_64-unknown-linux-gnu` | 597 | 597 |
| `aarch64-unknown-linux-gnu` | 596 | 596 |
| `x86_64-pc-windows-msvc` | 608 | 608 |
| `aarch64-pc-windows-msvc` | 607 | 607 |

本表包含构建依赖及根包，记录 Cargo 解析结果和已声明的许可。下文记录 Linux ARM64、Linux AMD64、Windows ARM64、Windows x64 和 macOS ARM64 组合候选制品的实际检查。原生主机覆盖、发布渠道中的许可随附及其他原生依赖仍需逐项核对。Webhook 双包已有的制品证据单独维护。[Webhook 制品与许可](webhooks/artifact-licenses.md)

## 原生 SQLite 制品

另取源码 `577daf16fe76e562bdb09f4a01512bf9668856ef` 的 macOS ARM64 Reverb 验收二进制，SHA-256 为 `f65283f74ce2788fbeae1d56c5a0612cddff1b6b6f355b61c028c3f4874b1eaa`。`nm -gU` 检查到该制品定义了 `sqlite3_libversion` 和 `sqlite3_open_v2`，`otool -L` 的动态库列表无系统 SQLite。制品内的 SQLite source ID 与锁定的 `libsqlite3-sys` 0.39.1 归档中 SQLite 3.54.1 的声明相同。

对归档计算 SHA-256 和 `Cargo.lock` 比对，再将 Rust 封装的 MIT 原文及内嵌 SQLite 的来源补入根发行声明。现有 Docker 构建配方将根发行声明复制到 `/app/`。[根发行声明](../../../THIRD_PARTY_NOTICES.md) · [Docker 构建配方](../../../docker/Dockerfile)

用该制品启动隔离 SQLite 应用，`migrate --force`、`config:cache`、`route:cache` 成功，真实 HTTP `GET /up` 返回 200，独立 `queue:work database --once` 成功退出且数据库队列为空。三语部署文档构建成功，Playwright 验证 `/` 和 `/docs/` 两种部署前缀下的六个页面。

依赖图、原生符号及测试日志保存在本机 `target/tmp/goal-extension-release-licenses/`。

## 静态 ring 原文

从本机既有的 `openrust:localization-bundled-final` 镜像取出 ARM64 ELF。镜像 ID 为 `sha256:f55bca90ba3778fb4b4af162e609fedd70a29643549da1b85f48dc1236479b04`。`readelf --wide --syms` 显示 `ring_core_0_17_14__x25519_sc_reduce` 等符号在 ELF 内定义。该制品用于定位既有声明缺口，组合构建另外核验。

按 `Cargo.lock` 校验 `ring` 0.17.14 的归档 SHA-256 `a4689e6c2294d81e88dc6261c768b63bc4fcdb852be6d1352498b114f61383b7`，将归档中的六份许可原文补入根发行声明。六段分别与归档逐字节一致，覆盖许可索引、BoringSSL、ring 的 ISC、once_cell 双许可和 Fiat Cryptography。三语部署文档已通过 VitePress 构建，Playwright 复验了 `/` 和 `/docs/` 两种部署前缀下的六个页面。[锁定的 ring 归档](https://static.crates.io/crates/ring/ring-0.17.14.crate) · [根发行声明](../../../THIRD_PARTY_NOTICES.md)

## Linux ARM64 组合候选制品

用 `0d56e59c14345abc9dfa65e03efbd2c6577c8ffd` 的干净归档，叠加上述 ring 发行声明，在本机 ARM64 Docker Desktop 从仓库 Dockerfile 构建 Release 镜像。使用 Rust 1.94.0、上述九项特性、Dockerfile 的 `standalone` 和 `APP_BUILD_JOBS=1`。首次构建触及 32 GB 停线，守卫取消命令并在协调锁下清理项目编译产物，释放 68,368,412,672 字节。重跑成功，未改变编译选项或依赖锁文件。

- 本地 OCI 索引摘要为 `sha256:1142145a50815b88a8ec2cf8d4abc31b07142061e43b49a71a43d3935e09f5dc`，ARM64 镜像清单摘要为 `sha256:ebda1764c5ad563a8f95399759e87ccc37f2a99fcc0fe4b8a568f7ffe5fb828f`。实际 `/app/main` 的 SHA-256 为 `092e37bb978ee9bc619b384588a2e77d728df40c2fbc039621895f8c93ff2474`。
- 从 UID/GID 10001 的只读容器读回 10 个许可文件，与源码逐字节一致。根发行声明包含 SQLite 来源和 ring 的六份原文。动态 PCRE2、glibc、libgcc 的 Debian 版权文件可读，版本与摘要已记录。ARM64 ELF 中定义了 SQLite、AWS-LC 和 ring 的原生符号，SQLite source ID 与前述归档一致。
- 独立 SQLite 挂载内，`package:discover` 的实际清单只含上述九个包。Artisan 执行 58 项迁移，核对 Webhook 收发、Pay、Cashier 和内容审核数据表。生成配置及路由缓存后重跑迁移，无待执行项。缓存前后实际 HTTP `/up`、`/`、`/api` 均为 200，两个容器响应 SIGTERM 并以状态 0 退出。
- 缓存后，Reverb WebSocket 建立连接、订阅频道并收到 HTTP 签名发布的事件。另启独立 Artisan `queue:work database --once` 成功退出，确认队列为空。带业务任务的验收仍引用各模块的独立测试与集群记录。

构建、ELF、许可和运行日志在本机 `target/tmp/goal-extension-combined-image/`。ELF 符号表中的 `blake3_neon.c` 是文件条目，对应的静态可执行代码仍需用链接映射核对。该候选制品验收覆盖本机 ARM64 Docker 环境。

### Linux ARM64 原生归档链接溯源

早期候选镜像和 Cargo 缓存已清理。用 `7dd141aac49bafa452f35293d68b45375b36d4ff` 干净归档及 `c355e5704` 的根发行声明，沿用 Rust 1.94.0、`aarch64-unknown-linux-gnu`、Release 和九个扩展，新增最终链接器映射。审计镜像单独保存映射和归档成员清单。首次触及磁盘停线，经持锁清理后复用 Docker 独占缓存。两作业重试被 Docker 以内存不足终止，单作业成功。

- OCI 索引摘要为 `sha256:a03f445c302fd99985175d912111e1059589c95ea51ca8a3720e1cc105eeeb37`，ARM64 镜像清单摘要为 `sha256:2aec035fadc46ec21955d269574a58dd8f9f5de326fa305676906e10a000548b`。映射所对应的 ELF SHA-256 为 `693ea9b410b202adf34ed09beceb841eef6c83da7a69ab94232967af44663142`，映射 SHA-256 为 `c62cb0902f92e40fb0321e2d636b79c7be6b5a0ae95d8b8458b85409e7d1e2d2`。
- 对照 ELF 的 `.text` 节地址与长度，按实际静态归档成员归属计得 AWS-LC 888,112 字节、SQLite 1,460,024 字节及 ring 生产归档 138,416 字节。BLAKE3 NEON 和 ring 测试归档无正长度 `.text` 贡献。动态 PCRE2 为 Debian `10.42-1+deb12u2`，另核对 glibc、libgcc 和三份 Debian 版权文件摘要。范围为本次候选制品。
- 本机 ARM64 Docker 中，由 UID/GID 10001 从只读镜像读回的 10 份许可与冻结源码及新根声明逐字节一致。九个包发现、58 项 SQLite 迁移、配置及路由缓存前后 HTTP、Reverb 签名投递、独立 Worker 及 SIGTERM 退出均通过。隔离 OTLP 收集器收到 206 个 Span、12 条指标记录，核对 HTTP 路由、耗时指标和独立 Artisan Span。

证据保存在本机 `target/tmp/goal-extension-linux-elf-provenance/arm64/`。该映射覆盖本次 ELF 的 Cargo 静态归档代码，早期 ELF 仍保留其原始符号记录。

## Linux AMD64 组合候选制品

用 `ab1d2b4c8553b45768d3cbc36efca0c9958c58c3` 的干净归档、仓库 Dockerfile、Rust 1.94.0 和相同的九项特性在 ARM64 Docker Desktop 交叉构建 `linux/amd64` Release 镜像。构建使用 `APP_BUILD_JOBS=1`。候选制品对应的 `x86_64-unknown-linux-gnu` 锁定生产与构建依赖图包含 597 个包版本，Cargo 与 cargo-deny 的清单逐项一致。

- OCI 索引摘要为 `sha256:37ffb47c67e82522266d0b044f2a4c0b291f3e44cb9f091c2118f0caae254e60`，AMD64 镜像清单摘要为 `sha256:aa68f8954715057e7c98a8bf90feba8a65367bccbeeb97bdf3ce5913966ab77c`。实际 `/app/main` 的 SHA-256 为 `806d1810c89ba0c63f95b386d53a96fb1f10a53886f2812a0462e3e6c53dd074`。
- `readelf` 确认 x86-64 ELF 定义 PCRE2 编译与 JIT、SQLite、AWS-LC 和 ring 原生符号。SQLite source ID 与根发行声明一致。运行镜像中 `ldd` 显示 glibc、libm、libgcc 和动态加载器。以 UID/GID 10001 从只读容器读取的 10 个许可文件与源码逐字节一致，Debian glibc 和 libgcc 版权文件可读。
- 在 x86_64 仿真运行环境，九个 Provider 发现、58 项 SQLite 迁移及幂等重跑通过。配置和路由缓存前后，HTTP `/up`、`/`、`/api` 返回 200。缓存后 Reverb 建立连接、订阅并接收签名发布的事件。独立 SQLite Worker 空队列检查成功，HTTP 容器响应 SIGTERM 并以状态 0 退出。
- 相同镜像启用 New Relic Provider 后重跑上述流程。使用同一容器网络命名空间的回环 Collector，实际 protobuf 解码得到 206 个 Span 和 12 条指标记录。核对服务名、`GET /api` 的响应状态及路由标签、`http.server.request.duration` 和独立的 `artisan inspire` Span。真实租户的摄取与查询沿用模块发布检查。
- 三语部署说明补充可选功能列表和预发布包发现。Compose 解析确认逗号分隔的值原样传入构建参数，VitePress 构建成功，Playwright 核对两种部署前缀下的六个页面。

本机日志保存在 `target/tmp/goal-extension-combined-amd64/`。历史 Ubuntu 实机证明已有部署链路，当前组合仍需可确认的隔离主机 SSH 入口、登录用户和非交互 Docker 权限复验。完整静态依赖溯源、目标发布渠道和外部测试租户仍按各自条件核验。[历史原生 Ubuntu 验收](08-04/docker.md#原生-ubuntu-x86_64-发布复验)

### Linux AMD64 原生归档链接溯源

沿用 Linux ARM64 溯源使用的冻结源码、根发行声明及链接映射方法。在本机 ARM64 Docker Desktop 上以 GNU x86_64 交叉工具链生成 `linux/amd64` 镜像，Rust 1.94.0 锁定 Release 与九项扩展通过。首次触及宿主磁盘停线，持锁清理后复用独占 Docker 缓存，以单作业续跑成功。

- OCI 索引摘要为 `sha256:96991536d587aef6827dfe6d68fa1fa27e7e8e77a584fa5a4900d4c1aa317ba3`，AMD64 镜像清单摘要为 `sha256:8d07ee01b73b1fc8e55a1227fca666972afad62664a59701b946c47bcc9378c1`。ELF SHA-256 为 `6bb64f8a29d9d3427a4894c8a3a7c5a2efc46b20bdb993359b5a8a4fa2bab082`，链接映射 SHA-256 为 `5c5f2350ccc56996054e68c813bdca07175e8c9a985e96db974a576a12271a05`。
- 对照实际 ELF 的 `.text` 节地址与长度，按归档成员计得 AWS-LC 1,854,651 字节、SQLite 1,607,438 字节、PCRE2 441,398 字节及 ring 生产归档 261,393 字节。BLAKE3 两个 x64 汇编归档和 ring 测试归档无正长度 `.text` 贡献。ELF 使用静态 PCRE2，镜像内另有 Debian PCRE2 包，`ldd` 显示此 ELF 的动态依赖为 glibc、libm、libgcc 与加载器。
- 在 AMD64 仿真容器内，从 UID/GID 10001 的只读镜像读回 10 份许可，与源码及新根声明逐字节一致。九包发现、58 项迁移、幂等重跑、配置和路由缓存前后 HTTP、Reverb 签名投递、独立 Worker 和 SIGTERM 退出均通过。隔离 OTLP 收集器解码 206 个 Span、12 条指标记录，核对 HTTP 路由、请求耗时指标及独立 Artisan Span。

本机证据位于 `target/tmp/goal-extension-linux-elf-provenance/amd64/`。范围为此 ELF 的 Cargo 归档 `.text`。原生 x86_64 主机、其他节、工具链和发布渠道仍按各自验收口径跟踪。

### 两种 Linux ELF 的已分配区段复查

复用同一对 ELF 和链接映射，逐一匹配 ARM64 的 27 个与 AMD64 的 28 个 `SHF_ALLOC` 区段的地址和长度。把非零归档贡献投到实际 ELF 区段，区分文件内容及零填充。两种 ELF 的 BLAKE3 原生归档和 ring 测试归档在这些区段均无正长度贡献。其他原生归档的归属集合与 `.text` 核对一致。两种映射的 `.rodata` 都有重叠范围，非代码区段日志保留原始贡献记录，避免重复计入占用。证据见各架构的 `allocated.log`。

## Windows ARM64 组合预检

在现有 Windows 11 ARM64 虚机上核对 `ab1d2b4c8` 归档和 Rust 1.94.0。首次离线解析缺少 `mago-syntax`，按锁文件补齐公开依赖后，用 `cargo tree --locked --offline --target aarch64-pc-windows-msvc --edges normal --depth 1` 复验，九个扩展依赖均出现，联网与离线树输出逐字节一致。专用验收盘有 34,179,629,056 字节可用，虚机未检测到 Docker CLI。组合 PE、运行与许可随附仍需实际构建验收。

用 `7dd141aac` 的干净归档执行独立发布许可预检。Windows PowerShell 原生创建 ZIP 并解包，核对根许可证、根发行声明以及两个 Webhook 包的声明和许可证，共 10 个文件与源码逐字节一致。三语部署说明补齐复制清单，VitePress 构建成功，Playwright 核对两种部署前缀下的六个页面。完整 ZIP 与组合 PE 的运行验收继续单列。

同一归档首次把 Cargo 输出写入虚机共享盘，Rust 构建探针清理目录时收到 Windows 错误 87。切换到专用 NTFS 构建盘后，续跑触及 32 GB 停线。停止本次构建树后持锁清理八个项目编译目录，释放 10,256,171,008 字节，可用空间恢复到 42,202,472,448 字节。源码与锁文件沿用同一归档，构建进程和磁盘停线同时在虚机内受监控。预检和构建日志保存在 `target/tmp/goal-extension-combined-windows/`。

## Windows ARM64 组合候选制品

用 `7dd141aac49bafa452f35293d68b45375b36d4ff` 的干净归档，在 Windows 11 ARM64 虚机的专用 NTFS 盘，以 Rust 1.94.0、`aarch64-pc-windows-msvc`、`--release --locked --offline --jobs 1 --bin main` 和 `standalone` 加上述九个扩展特性完成构建。宿主触及磁盘停线后，以同一归档和构建选项续跑，复用虚机 NTFS 上已完成的编译产物。

- 从 Windows PowerShell 生成的 ZIP 解包并启动。归档 SHA-256 为 `fd5a4ec6f5a2ae838a211e78f1284f113d6a5a038d648f972cf13e30925914b7`。解包二进制 SHA-256 为 `362dfe5481d9ddac6d932c25f44f8f024d90ca6340cd053059cfd2dfba874e06`，与构建产物一致。10 个许可文件与源码逐字节一致。
- PE32+ 的机器类型为 `0xAA64`，栈保留 16 MiB，内嵌 SQLite source ID 与锁定的 SQLite 3.54.1 一致。MSVC `dumpbin /dependents` 列出 Windows 系统库、`VCRUNTIME140.dll` 和 UCRT API 集，未列出 `sqlite3.dll`。本轮验收使用安装了 MSVC 工具链的虚机，未测无工具链机器上的运行库安装流程。
- Artisan 发现九个 Provider，执行 58 项 SQLite 迁移，生成配置和路由缓存，重跑迁移无待执行项。缓存前后实际 HTTP `/up`、`/` 和 `/api` 均返回 200。两次都在各自的专用 Windows 控制台发送 Ctrl+C，服务进程以状态 0 退出。首次脚本读取控制进程的退出状态时报错，预先持有进程句柄后，用同一二进制在新目录复跑通过。
- 缓存后使用 Windows WebSocket 客户端连接 Reverb、订阅频道并收到 HTTP 签名发布的事件。独立 `artisan queue:work database --once` 成功退出。只读检查 SQLite 确认迁移记录数为 58，相关应用表已持久化，`jobs` 表为空。
- 在同一二进制上启用 New Relic Provider，重建 ZIP 后得到与上次相同的归档摘要，复跑 HTTP、Artisan、Reverb 及退出。回环导出经 Rust TCP 转发到 Parallels 私有网络的隔离收集器。实际 protobuf 解码得到 206 个 Span 和 12 条指标记录，核对服务名、`GET /api` 响应与路由属性、`http.server.request.duration` 及独立 `artisan inspire` Span。收集器拒绝携带 `api-key` 的请求。本批使用隔离收集器和合成业务数据，真实账号按模块门禁验收。

构建、PE 导入及运行日志保存在本机 `target/tmp/goal-extension-combined-windows/`，OTLP 复跑在其 `otlp/` 子目录。验收覆盖 Windows ARM64 虚机里的独立 ZIP。Windows Docker Desktop、无 MSVC 工具链的 Windows 安装、原生 Windows x64 和实际发布渠道仍需各自的环境。

根据实际 PE 导入和 Microsoft 的兼容规则，三语部署指南补充 `VCRUNTIME140.dll` 的运行库架构及版本要求。VitePress 构建通过，Playwright 在 `/` 和 `/docs/` 下核对六个页面的已渲染说明及官方链接。该检查覆盖发布文档。 [Microsoft Visual C++ v14 运行库](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist)

## Windows x64 组合预检

在同一 Windows 11 ARM64 虚机核对 `7dd141aac` 归档。Rust 1.94.0 已安装 `x86_64-pc-windows-msvc` 标准库，MSVC HostARM64 的 x64 链接器及 Windows SDK 的 x64 库均可用。针对 x64 执行 `cargo tree --locked --offline`，九个扩展依赖均出现。以 `rustc --target x86_64-pc-windows-msvc` 编译最小探针，核对 PE 机器类型为 `0x8664`，在虚机的 x64 兼容层执行成功。此项验证工具链及兼容层加载，完整应用、发布归档、实际运行行为和原生 x64 主机仍需独立验收。

## Windows x64 组合候选制品

沿用 `7dd141aac49bafa452f35293d68b45375b36d4ff` 的干净归档，用 Rust 1.94.0、`x86_64-pc-windows-msvc`、MSVC HostARM64、`--release --locked --offline --jobs 1 --bin main` 和相同的九项扩展及 `standalone` 构建。两次宿主磁盘停线都只停止本批构建树。宿主持锁清理后，复用专用 NTFS 盘已完成的编译产物，等待其他虚机构建退出后用相同选项续跑。

- Windows 生成的 ZIP 的 SHA-256 为 `376ed9f455e2bd2fb9f9ced95d14160663c686276661ff711c1351eadfb094fa`，解包二进制为 `7f13525d4c4a557ef5e26a291ea50082bddd34165f9f777e79a91eb3e0f1426e`。10 个许可文件与源码逐字节一致。
- PE32+ 的机器类型为 `0x8664`，栈保留 16 MiB，内嵌 SQLite source ID 与锁定的 SQLite 3.54.1 一致。MSVC `dumpbin /dependents` 显示 Windows 系统库、`VCRUNTIME140.dll` 和 UCRT API 集，未列出 `sqlite3.dll`。虚机已安装 x64 Visual C++ 运行库。
- 从解包目录运行，Artisan 发现九个 Provider、执行 58 项 SQLite 迁移并生成配置与路由缓存，重复迁移无待执行项。缓存前后的实际 HTTP `/up`、`/` 和 `/api` 均返回 200。缓存后连接、订阅及接收 Reverb 签名投递通过，独立 `artisan queue:work database --once` 成功退出且队列表为空。两个 HTTP 进程响应各自私有控制台的 Ctrl+C 并以状态 0 退出。
- 同一制品启用 New Relic Provider 后再跑整套，归档与二进制摘要一致。隔离私有网络收集器解码 206 个 Span 和 12 条指标记录，核对服务身份、`GET /api` 状态与路由、请求耗时指标及 `artisan inspire` Span。

实际运行环境为 Windows ARM64 虚机的 x64 兼容层，证据位于本机 `target/tmp/goal-extension-combined-windows-x64/`。原生 Windows x64、Windows Docker Desktop、无 MSVC 工具链的安装、真实 New Relic 租户及目标发布渠道按各自环境复验。

### Windows ARM64 与 x64 原生归档链接溯源

复查上文已验收的两个 EXE，SHA-256 逐一相同。用 MSVC 随附 LLVM 19.1.5 读取 PE 的 CodeView GUID 和 Age，与原构建 PDB 逐项匹配。按归档成员名映射 PDB 模块，以 PE `.text` 的节编号和大小核对每段贡献的边界。无重链接。 [LLVM PDB section contributions](https://llvm.org/docs/CommandGuide/llvm-pdbutil.html)

| 锁定归档 | ARM64 `.text` 字节 | x64 `.text` 字节 |
| --- | ---: | ---: |
| `aws-lc-sys` 0.47.0 | 812900 | 768116 |
| `libsqlite3-sys` 0.39.1 | 1299452 | 1375174 |
| `pcre2-sys` 0.2.10 | 341576 | 372873 |
| `ring` 0.17.14 生产归档 | 99040 | 175466 |
| `ring` 0.17.14 测试归档 | 0 | 0 |
| `blake3` 1.8.7 的 NEON、AVX-512 与 SSE2／SSE4.1／AVX2 归档 | 0 | 48313 |

ARM64 的 BLAKE3 NEON 对象在 PDB 中可见，`.text` 贡献为空。x64 两个汇编归档分别贡献 15,243 和 33,070 字节。按 `Cargo.lock` 校验 BLAKE3 归档 SHA-256，核对四份 MSVC 汇编源及可选的 CC0-1.0，原样将该许可文本收入根发行声明。表格仅统计这两份 PE 从 Cargo 构建脚本归档取得的 `.text`，其余节、工具链和发布渠道沿用各自的审核范围。压缩 PDB 转储与验收脚本在本机 `target/tmp/goal-extension-combined-windows/pdb-provenance/`。 [锁定 BLAKE3 1.8.7 归档](https://static.crates.io/crates/blake3/blake3-1.8.7.crate) · [根发行声明](../../../THIRD_PARTY_NOTICES.md)

用相同 x64 EXE 加新发行声明重新生成 ZIP，归档 SHA-256 为 `b688f04959bac8b30d0a6212dee4188c31832b540e4d0da1c8959db3fbe69b9f`。10 份许可文件正确随附，直接从 ZIP 读取的 CC0 段与锁定归档逐字节一致。解包实测 58 项迁移、缓存前后 HTTP、Reverb、独立 Artisan Worker 与 Ctrl+C 退出均通过，仍运行在 ARM64 虚机的 x64 兼容层。

继续核对两份 PE 的全部 PDB 正长度贡献。按 PE 节编号和虚拟长度校验边界，并检查同节范围不重叠。ARM64 的 BLAKE3 NEON 对象保留 144 字节 `.rdata`，x64 的两组 BLAKE3 汇编另有合计 992 字节 `.rdata`。ring 测试归档在两种制品的所有已核对节均无正长度贡献。根发行声明明确覆盖两种 Windows 架构，CC0 原文保持逐字节一致。

用原 ARM64 EXE 和更新后的声明生成 ZIP，归档 SHA-256 为 `49a876f4adfefeea52a026b32bffe1e36c5533c734ab5b494c488159bc5bd3cc`。10 份许可和锁定 CC0 原文通过比对，解包复验 58 项迁移、缓存前后 HTTP、Reverb、Artisan Worker 与 Ctrl+C 退出。数据区段复查保存在 Windows PDB 证据目录的 `allocated.log`，运行证据在本机 `target/tmp/goal-extension-combined-windows/blake3-notice/`。

## macOS ARM64 组合候选制品

沿用 `7dd141aac49bafa452f35293d68b45375b36d4ff` 的干净归档。使用本机 ARM64、macOS 27.2.1、Rust 1.94.0、`aarch64-apple-darwin`、`--release --locked --offline --jobs 4 --bin main` 及同一 `standalone` 和九项扩展特性。两次磁盘停线经过项目持锁清理。并发从 1 调至 4 后完成首个构建。

- 默认构建在本机链接 Homebrew 的 `libpcre2-8.0.dylib`，其二进制 SHA-256 为 `fa1e64b6ec2d7b15e5ec48b92a3b17cff6df6282cdbfdebcccc4793240784d21`。用锁定 `pcre2-sys` 的 `PCRE2_SYS_STATIC=1` 重建。解包后 `otool -L` 只列出 macOS 系统库和 Framework，`nm -U` 核对静态 PCRE2 编译及 JIT、SQLite、AWS-LC 和 ring 已定义的符号。SQLite source ID 与锁定的 3.54.1 一致。
- 归档 SHA-256 为 `20178e3d64854360ab36a2f5aeee230369217146a4f55e6e42839bab77a118a6`，解包二进制为 `87e28497af025b6e2d6edf876f34e99191d3fdae33b205337f29d5963551a17d`。10 个许可文件与源码逐字节一致。Mach-O 为 ARM64 可执行文件，本机链接器临时签名通过 `codesign --verify --strict`。Mach-O 最低版本字段为 11.0，实际运行验证覆盖本机 27.2.1。
- 从解包目录启动，Artisan 发现九个 Provider 并执行 58 项 SQLite 迁移。配置及路由缓存前后，实际 HTTP `/up`、`/`、`/api` 均返回 200。两个进程分别响应 SIGINT、SIGTERM 并以状态 0 退出。缓存后签名 Reverb 投递通过，独立 Artisan Worker 成功退出且数据库队列为空。
- 本机隔离 OTLP 收集器解码 206 个 Span 和 12 条指标记录，核对服务名、HTTP 路由及状态、请求耗时指标和独立 `artisan inspire` Span。三语部署指南补齐 Mac 构建选项和动态依赖检查，VitePress 构建以及两种部署前缀下的六个浏览器页面通过。

构建、Mach-O、许可、运行和文档日志保存在本机 `target/tmp/goal-extension-combined-macos/`。Apple Developer ID 签名、公证、其他系统版本和目标分发渠道仍须对应授权和环境。

### macOS ARM64 原生归档链接溯源

沿用同一归档、锁文件、Rust 1.94.0 和静态 PCRE2 设置。用 `cargo rustc` 只为最终二进制加入 Apple 链接器的 `-map` 参数，并以实际输出的原生归档成员逐项核对映射。Cargo 构建脚本列出五个相关 crate 的六个静态归档。每个匹配到的对象仅归属一个归档，符号统计采用链接器的保留区及裁剪区。单位为映射条目。

| 锁定来源 | 对象数 | 保留符号 | 裁剪符号 |
| --- | ---: | ---: | ---: |
| `aws-lc-sys` 0.47.0 | 185 | 4428 | 2865 |
| `libsqlite3-sys` 0.39.1 | 1 | 4268 | 235 |
| `pcre2-sys` 0.2.10 | 23 | 1303 | 55 |
| `ring` 0.17.14 生产归档 | 21 | 151 | 13 |
| `ring` 0.17.14 测试归档 | 0 | 0 | 0 |
| `blake3` 1.8.7 NEON 归档 | 1 | 0 | 2 |

四项保留原生代码的归档来源均可对应根发行声明的许可条目。本次在映射的裁剪区定位到 `blake3_hash_many_neon`，因此该原生对象虽被构建和枚举，映射内没有它的保留符号。范围为该 Mach-O 的六个 Cargo 构建脚本静态归档。Rust 工具链原生代码、其他平台链接映射及最终渠道审核单独核对。

映射对应的 Mach-O SHA-256 为 `473b2b43d91f268773e28dd3f768797ee3a12e1872b49844ca7f683899b41f5f`，重新打包的归档 SHA-256 为 `7c84abe9743af785147aed6c1bb460a832763aa7646e8e68e7003749179c7307`。解包后复验十个许可文件、签名、系统库依赖、58 项迁移、缓存前后 HTTP、Reverb、独立 Worker 和 OTLP。压缩映射及验证日志保存在本机 `target/tmp/goal-extension-combined-macos/link-provenance/`。
## 五个候选制品的工具链溯源

使用上文候选制品的原始链接映射和 PDB 复查 Rust 1.94.0 工具链，提交为 `4a4ef493e3a1488c6e321570238084b38948f6db`。GNU 链接映射只从已分配节中的正长度输入范围取证。PE 按实际 PE 节界、PDB GUID 和 Age 验证，再从模块的 `Obj` 记录追到归档。Mach-O 将对象编号与链接器保留区的符号对应。

| 制品 | `libstd` | `libcompiler_builtins` | 计量口径 |
| --- | ---: | ---: | --- |
| Linux ARM64 | 261980 | 5928 | 映射中 `.text` 字节 |
| Linux AMD64 | 298862 | 8120 | 映射中 `.text` 字节 |
| Windows ARM64 | 174156 | 1516 | PDB `.text` 贡献字节 |
| Windows x64 | 192475 | 1354 | PDB `.text` 贡献字节 |
| macOS ARM64 | 2097 | 23 | 链接器保留符号条目 |

- 两种 Linux 制品都保留 `Scrt1.o`、`crti.o`、`crtn.o`、`crtbeginS.o`、`crtendS.o` 和 `libc_nonshared.a` 的区段。GNU 链接器将部分合成动态节标注在 `Scrt1.o` 名下，`.rodata` 也有映射重叠，故只引用预期的输入贡献和上表的 `.text` 计数。两份映射均列出 `libgcc.a` 输入，在本次检查的已分配节内未观察到其归档成员的正长度范围。运行时另外动态加载 `libgcc_s.so.1`。GCC 启动文件、glibc 开发包文件与镜像内动态库仍应按各自包版本及版权文件核对。见 [GCC 运行库例外 3.1](https://www.gnu.org/licenses/gcc-exception-3.1.html)。
- 两种 Windows 制品从 `msvcrt.lib`、`ucrt.lib` 与 `vcruntime.lib` 均保留了正长度的 `.text`、`.rdata` 贡献。PE 的 VCRUNTIME140 与 UCRT 动态导入仍需对应运行环境。ZIP 不含 VC Redistributable 安装器。实际发布若要捆绑该安装器，须按选定工具链条款复核，并在新装 Windows 验证对应架构的运行库安装及卸载。见 [Microsoft Visual C++ 分发指引](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files)。
- macOS 映射同时记录了上表两归档的 1052 和 2 条裁剪符号。原候选制品动态导入的系统库另见该候选的 `otool -L` 记录。

此前逐字节对照的 10 个随附许可文件覆盖根与两个 Webhook 包的既有声明，未随附 Rust 标准库的发行版权报告。本机固定工具链随附的 `share/doc/rust/COPYRIGHT-library.html` 为 425661 字节，SHA-256 为 `af70aaabed1b73e872f14f9130db37e09f3f4d73a5f7c598b9173697a5d2729f`。后续打包需按实际构建工具链带入该报告，并对最终归档单独做字节验收。见 [固定 Rust 源码的版权说明](https://github.com/rust-lang/rust/blob/4a4ef493e3a1488c6e321570238084b38948f6db/COPYRIGHT)。

本轮使用已验收候选的映射和调试记录，未重建或改动可执行文件。三组本地证据目录各自保留 `check-toolchain.py` 及输出 `toolchain.log`，两种 Linux 的日志分别位于架构子目录。

### 标准库版权报告随附验证

Docker 构建从实际 Rust sysroot 复制版权报告，由既有运行层带到 `/app/COPYRIGHT-library.html`。三语独立部署示例也从对应的构建工具链复制报告。在固定的 Linux ARM64 构建镜像、本机 macOS ARM64 和 Windows 11 虚机读取的原件均为上文记录的 SHA-256。macOS 和 Windows 复制到打包目录后通过字节或哈希对照。

Linux ARM64 九扩展 Release 首次重建达到 32 GB 磁盘停线，构建守卫停止进程并释放项目编译空间。同步隔离验收将相同 Docker 复制步骤应用于本机已有的默认应用镜像。两份镜像的 `/app/main` SHA-256 相同，版权报告和两个根发行文件与原件逐字节一致。两边各从空 SQLite 执行四项迁移，配置和路由缓存前后 `/up`、`/` 均为 200，该基准镜像的 `/api` 均为 404。SIGTERM 以状态 0 退出，独立 `artisan queue:work database --once` 完成，队列保持为空。此轮隔离验收覆盖打包步骤及默认应用行为。九扩展完整镜像另行复验。三语部署文档的 VitePress 构建和三个部署页面的报告路径通过。

从旧候选使用的 ARM64 构建基础镜像复查软件包归属，`libc6-dev:arm64` 版本 `2.36-9+deb12u13` 提供 glibc 启动文件与 `libc_nonshared.a`，`libgcc-12-dev:arm64` 版本 `12.2.0-14+deb12u1` 提供 GCC 启动文件。复用 AMD64 候选的交叉工具链构建层，分别追到 `libc6-dev-amd64-cross` 版本 `2.36-8cross1` 和 `libgcc-12-dev-amd64-cross` 版本 `12.2.0-14cross1`。两种架构的开发包版权文件均与各自候选运行镜像里记录的同来源运行库版权文件 SHA-256 相同。glibc 和 GCC 版权文件的哈希分别为 `40c7e1f2118531f038ca22999bd976901254e1bc5cd1b0f0211bdd064c599987` 和 `da8191658b3452ce9caf31638ba61dab31a38c619fa39df119812e050f592fd3`。

Windows 两个已验收的九扩展 EXE 按原 SHA-256 重新打包到独立 ZIP。每份 ZIP 随附 11 个许可文件，解压后的 Rust 报告逐字节对应工具链原件。两个制品都复验九个 Provider、58 项 SQLite 迁移、缓存前后 HTTP、签名 Reverb、独立 Artisan Worker 和 Ctrl+C 退出，数据库确认队列为空。ARM64 ZIP SHA-256 为 `c3962b4ee8f99bfe56440d2747315d1424019b2e5744ee24454e8c48585cf172`，x64 ZIP SHA-256 为 `a20511cc6bdabd3ccbfe94ff83358c4b0ab97a1baa31373a01713bb4f9959129`。x64 仍在 Windows 11 ARM64 虚机的兼容层运行。两个 ZIP、解压目录及临时数据库验收后已清理。

Linux ARM64 九扩展重试的源码快照经逐文件核对，对应 `e0ede71580465f9f08f8a67e9b59b194b81c1e89` 加本批 Docker 和三语部署文档改动。重试在扩展编译时再次达到 32 GB 停线。磁盘恢复后 Docker Desktop 的本地 `/_ping` 仍超时，探查已有镜像和缓存的进程均已停止。完整镜像和其运行复验尚待完成，前述默认镜像打包对照有效。

证据位于本机 `target/tmp/goal-extension-rust-notices/`。

### 两种 Linux 九扩展候选的打包复验

Docker Desktop 恢复后，使用上文冻结源码 `7dd141aac49bafa452f35293d68b45375b36d4ff`、对应根发行声明及原审计 Dockerfile，从 BuildKit 缓存恢复 ARM64 与 AMD64 架构清单。架构摘要均与首次验收一致。另从同一缓存恢复运行层，将仓库 Dockerfile 的报告复制步骤和现行根发行声明应用于两份运行镜像。最终镜像未包含审计专用的 `/provenance`。本次复用原可执行文件的 SHA-256，未完成较新源码的整条 Docker 冷构建。

| 架构 | 随附报告后镜像的架构清单 SHA-256 | 可执行文件 SHA-256 |
| --- | --- | --- |
| Linux ARM64 | `3229c164b825fee88179e8b704fc55a11cbac85f8c1a87728c5e97bac94212ce` | `693ea9b410b202adf34ed09beceb841eef6c83da7a69ab94232967af44663142` |
| Linux AMD64 | `6cfe73acecb581c6e5535280702b524a8512aae28c6ce480ced2130d64cae47b` | `6bb64f8a29d9d3427a4894c8a3a7c5a2efc46b20bdb993359b5a8a4fa2bab082` |

两个镜像均以 UID/GID 10001 在只读容器中读取 11 份许可并对照原件。九个 Provider、58 项 SQLite 迁移及幂等重跑通过，配置和路由缓存前后 `/up`、`/`、`/api` 均为 200。缓存后签名 Reverb 投递、独立 Artisan Worker、空队列与 SIGTERM 状态 0 均通过。两个隔离 OTLP Collectors 各解码 206 个 Span 和 12 条指标记录，核对 HTTP 路由、耗时指标和独立 Artisan Span。AMD64 在 ARM64 宿主的仿真环境运行。证据位于本机 `target/tmp/goal-extension-rust-notices-linux-recovery/`。

### macOS ARM64 九扩展冷构建与归档复验

从 `02dad56ed8579cd708d7acef5565014f3649d3aa` 的干净归档，以原生 macOS 27.2.1、Rust 1.94.0、`aarch64-apple-darwin`、`PCRE2_SYS_STATIC=1` 及相同的 `standalone` 和九扩展特性离线构建，锁文件保持一致。Release 构建用时 9 分 45 秒。独立归档 SHA-256 为 `2023a93a93aef5066f66e062a0382d8053bdb2f71fc23c1fdedb2a2ceab5b670`，可执行文件 SHA-256 为 `3ed35db9aa04b54fddc258c974476baf78008deb67a9b414d4cd2a7ff6bf4a21`。

解包后逐字节对照 11 个许可文件，包括 SHA-256 为 `af70aaabed1b73e872f14f9130db37e09f3f4d73a5f7c598b9173697a5d2729f` 的 Rust 标准库报告。Mach-O 为 ARM64，核对静态 PCRE2、SQLite、AWS-LC、ring 的代表符号及 SQLite source ID。系统动态库依赖检查和链接器 ad-hoc 签名验证通过。Developer ID 签名、公证及发布渠道仍待对应授权。

从解包目录发现九个 Provider，执行 58 项 SQLite 迁移并确认幂等。缓存前后 HTTP `/up`、`/`、`/api` 均为 200，分别以 SIGINT 和 SIGTERM 状态 0 退出。签名 Reverb 投递与独立 Artisan Worker 通过，持久队列为空。隔离 OTLP Collector 解码 206 个 Span 与 12 条指标记录，并核对 HTTP 路由、耗时指标与独立 Artisan Span。证据位于本机 `target/tmp/goal-extension-macos-rust-notices/`。
### 较新 Linux ARM64 生产 Dockerfile 复验停点

从干净提交 `6a7874a3cb04a5319a9fdfa98d28a82d328a3f26` 使用仓库生产 Dockerfile 构建九扩展 Release。格式检查通过。首次构建触及 32 GB 停线，守卫退出 75。空间恢复后在同一冻结快照续跑，构建进入框架和应用编译阶段。此后 Docker Desktop 引擎持续失去响应，代理日志记录了到 `docker.raw.sock` 的 I/O 超时，守卫终止本批构建并退出 143。本轮未取得可验证的完整镜像，安装版权报告后的新镜像运行验收仍开放。证据位于本机 `target/tmp/goal-extension-linux-current-release/`。

### 较新 Linux ARM64 镜像完整复验

Windows x64 的 Docker 29.9.3 使用仓库原 Dockerfile、冻结提交 6a7874a3cb04a5319a9fdfa98d28a82d328a3f26、Rust 1.94.0 和 standalone 加九扩展，交叉编译并在 ARM64 容器仿真环境验收。ARM64 清单 SHA-256 为 5046296f322a63157a95a395050b8aae986a94557c225dbfbfcde8af165004e2，镜像索引为 f3dbe3635c8436a8249848873a6062a75c64cb86d306dcdc6b74d9ce9b698b34，主执行文件为 4a18f5454d291dccff291ac9254e9cd5f37d4890329020bb93f85ac0130378f7。

镜像配置用户为 10001:10001，容器 uname 返回 aarch64。11 份许可与冻结源码及构建工具链原件的 SHA-256 分别一致。package:discover 列出九扩展。隔离 SQLite 执行 58 项迁移并确认重跑幂等，独立数据库 Worker 执行一次后待处理及失败队列均为零。配置和路由缓存前后 /up、/、/api 返回 200，SIGTERM 后状态 0。缓存后的应用使用签名 Reverb 发布，WebSocket 收到预期事件。隔离回环 OTLP Collector 解码 200 个 Span 和 7 条指标记录，包含 HTTP、独立 Artisan 和耗时。正式目标宿主、托管服务和发布授权仍按各自验收项推进。

初次构建基础镜像认证超时，分别拉取原标签后重试通过。签名验收首次缺失兼容的 WebSocket 客户端，使用项目内依赖后通过。后续 HTTP 失败发生在未迁移的隔离验收应用，补齐 SQLite 迁移及缓存后重测通过。原始日志在 target/tmp/goal-extension-linux-current-release/。

含内嵌 Worker 自动恢复修复的九扩展镜像索引 `sha256:8833e1ee67e59cd5c488fe059e651bafabfc779e37e0ec780f4b74859ff0350f` 在 Windows x64 Docker Desktop 上补验打包。镜像配置为 `linux/arm64`，运行用户为 `10001:10001`。从实际镜像提取 11 份文件，逐份比较 SHA-256。项目许可证、第三方声明及 Webhook 收发包的许可与冻结源码一致，标准库版权报告与构建所用 Rust 1.95.0 镜像的原件一致。哈希及脚本见 `target/tmp/compose-managed-worker-restart/licenses.log` 和同目录的 `verify-licenses.ps1`。最终发布制品继续按 REL-V01 验收。[同一镜像的运行证据](extension-goal-gates.md#内嵌-worker-默认断连恢复修复)

同一含 Worker 自动恢复修复的 ARM64 候选在 Windows x64 Docker Desktop 仿真环境下补验内嵌 Reverb。显式启用 Reverb，客户端通过回环端口完成 WebSocket 连接和订阅，签名发布请求获得成功响应，订阅者收到预期事件及数据。发送 SIGTERM 后容器退出 0。首轮遗漏 `REVERB_ENABLED=true`，补入后复验通过。日志见 `target/tmp/compose-managed-worker-restart/reverb.log` 和同目录的 `reverb-container.log`。

同一 ARM64 候选启用 New Relic Provider，在独立 SQLite 环境执行 `migrate --force`、`inspire` 和真实 HTTP 请求。`/up` 与 `/api` 返回 200，应用响应 SIGTERM 并退出 0。独占容器网络内的本地 OTLP Collector 解码出 `artisan inspire`、`GET /api` 两类 Span，以及 `artisan.command.duration` 和 `http.server.request.duration` 指标。证据见 `target/tmp/compose-managed-worker-restart/otlp-collector.log`。真实 New Relic 租户摄取及查询仍待供应商环境验收。

在 Windows x64 的 Docker Desktop 中复用上述冻结镜像，以 Linux ARM64 仿真、禁用容器网络及独立 SQLite 完成迁移。每次调用启动新容器，通过 `webhook-client:inspect` 验证失败摘要、异常脱敏及尝试页，通过 `webhook-server:inspect --transport=1` 验证持久耗时。两端均验证其他范围不可读取，SQLite 导出一致。原计划验证 `pulse:check`，该九扩展镜像未启用 Pulse 与 Telescope，Artisan 命令清单已核对。Pulse 的 Linux 优化构建验收仍需包含两包的制品。日志见 `target/tmp/goal-extension-linux-current-release/pulse-vapor-dc48c929/`。
