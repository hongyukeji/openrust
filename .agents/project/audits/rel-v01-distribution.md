# REL-V01 分发前核查

## 968058847 Linux x86_64 轻量镜像与 PostgreSQL 回滚 {#rel-v01-968058847-linux-postgres-rollback}

在 Windows Docker Desktop 的 Linux x86_64 后端，用同一个 Nginx 和 PostgreSQL 18.7 隔离 Compose 环境，从轻量镜像 `fa485da85` 升级到 `968058847`，再切回原镜像。实际 OCI 索引摘要依次为 `676ab69c6a78f858ac844e59bcf93f4c6075cb31bce1b96edfb2b8b6619f517a`、`8bf8a28d19025e6656d224c17a2afce83190bfa58ff6b9c30d347592374c4d54` 和 `676ab69c6a78f858ac844e59bcf93f4c6075cb31bce1b96edfb2b8b6619f517a`。

切版时实际更换应用容器并保留数据库和挂载目录。两个方向各跑两次迁移，三条迁移及批次、预置业务记录和静态文件均保持一致。两次关停期间入库的作业都由恢复后的常驻 Worker 消费，队列与失败账本为空。代理首页、健康页、静态资源及未知 API 的 GET／POST 404 均通过。初始版本还验证持锁作业在 SIGTERM 后继续跑完。守卫 `rel-v01-pg-fresh` 用时 96.88 秒，退出 0。日志为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-linux-light-rollback-final.log`。 [当前轻量制品](08-04/docker.md#rel-v01-968058847-linux-default) · [完整镜像演练](#rel-v01-968058847-rollback)

## 968058847 Windows x64 SQLite 升级与回滚 {#rel-v01-968058847-windows-sqlite-rollback}

用 `fa485da85` 和 `968058847` 的实际 Windows x64 轻量 ZIP，先核对两份归档及解包程序的 SHA-256。在同一个带空格的部署路径与独立工作目录中依次运行旧程序、新程序及切回的旧程序。每步执行两次 SQLite 迁移和待执行检查，三条迁移与批次一致。每步通过配置与路由缓存、首页、健康页、静态文件、未知 API 的 GET／POST JSON 404，以及 Windows Ctrl+C 正常退出。部署配置的摘要保持一致。

在旧程序下建立隔离测试账号及 SQLite 备份。升级、切回和备份恢复后，账号和迁移账本保持一致，`PRAGMA integrity_check` 返回 `ok`。本批更换应用程序并复用部署数据，验证两个相同迁移版本之间的兼容性。守卫 `rel-v01-windows-full-check` 用时 25.94 秒，退出 0。证据为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-windows-sqlite-rollback.log`。 [完整 Linux 镜像回滚](#rel-v01-968058847-rollback)

## 968058847 六组制品的收件验收 {#rel-v01-968058847-all-downloads}

两套 Windows x64 ZIP、两套 Linux x86_64 OCI、独立 Rustdoc 和三语站点都绑定候选 `968058847b995da88062e842cf2fd66313906ec8`。收件人通过本机回环 HTTP 入口逐一下载六组制品及匹配许可，重算 14 项摘要。OCI 镜像另核对索引、各层及镜像内许可，四套应用的 24 次 MPL 归档检查覆盖八份不同的对应源码。错配许可被拒绝，缺失地址返回 404。

同一入口实际下载 75 个 Debian 对应源码版本的 241 个文件，逐份核对 SHA-256 及 `.dsc` 文件约束。对 `apt`、`coreutils`、`curl`、`libcap2`、`pcre2` 运行 `dpkg-source -x` 并确认版本。守卫 `rel-v01-windows-full-check` 用时 90.78 秒，退出 0。证据为 `target/tmp/artisan-db-sqlsrv/rc-968058847/recipient-all-platforms-current.log` 和 `recipient-all-platforms/download-rehearsal/receipt.json`。

[Windows 轻量](extension-release-licenses.md#rel-v01-968058847-windows-default-zip) · [Windows 完整](extension-release-licenses.md#rel-v01-968058847-windows-full-zip) · [Linux 轻量](08-04/docker.md#rel-v01-968058847-linux-default) · [Linux 完整](08-04/docker.md#rel-v01-968058847-linux-full) · [文档制品](#rel-v01-968058847-doc-downloads) · [发布责任人与目标环境](#rel-v01-p0-12-approval)

## 968058847 已就绪的五组制品收件 {#rel-v01-968058847-ready-downloads}

Windows x64 轻量 ZIP、Linux x86_64 两套 OCI、独立 Rustdoc 和三语站点均从回环 HTTP 入口实际取回，并核对各自匹配的许可。12 项摘要相符，16 次 MPL 归档校验覆盖八份不同源码。收件端确认错配许可被拒绝、缺失文件返回 404。

在同一入口取回 75 个 Debian 版本的 241 个对应源码文件，核对大小、SHA-256 和 `.dsc` 约束，并用 `dpkg-source` 解开 `apt`、`coreutils`、`curl`、`libcap2` 和 `pcre2` 核对版本。守卫用时 117.47 秒，退出 0。证据在 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `recipient-ready-platforms.log` 和 `recipient-ready-platforms/download-rehearsal/receipt.json`。当前 Windows 完整 ZIP 按同一收件流程补验。

## 968058847 文档制品与本机收件 {#rel-v01-968058847-doc-downloads}

独立 Rustdoc 与三语站点绑定冻结候选 `968058847b995da88062e842cf2fd66313906ec8`。两份制品及匹配许可从回环下载页实际取回，四个摘要全数相符。错配许可被拒绝，缺失资源返回 404。Rustdoc 与站点许可证归档分别逐条核对 86 项及 201 项。 [构建与浏览器验收](laravel-rust-navigation.md#rel-v01-968058847-docs)

| 制品 | SHA-256 |
| --- | --- |
| `openrust-rustdoc-968058847.zip` | `2072359ed58629ccec591d81a3e6f8c4841e9685b976bcfd5deac11724131992` |
| `rustdoc-licenses.zip` | `aec6826b792fe1fea0dfea5401b2e1fd83e68f20d5481d77d887448296228dd0` |
| `openrust-site-968058847.zip` | `8d9bbb91f425b591e34186cd602bd00b08f1a23ca4b9e814a8bd92f8e1bc2e6e` |
| `site-licenses.zip` | `2dd878e57ddf274859ab6e82f0a9c0aa9e3b31535bf24376456e37c4f7a2c9ba` |

证据位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `doc-packages.log`、`SHA256SUMS.docs-with-licenses` 和 `doc-download-receipt.json`。正式站点来源与托管按 [正式分发条件](#rel-v01-p0-12-approval) 验收。

## 968058847 完整镜像升级与回滚 {#rel-v01-968058847-rollback}

在同一个隔离 MySQL 8.4.13 和 Redis 8.12.0 的 Compose 部署中，从完整镜像 `fa485da85` 升级到 `968058847`，再通过同一部署配置切回 `fa485da85`。实际镜像索引摘要依次为 `bae813b150343cdae06ccc99317332f7ad49598dc9f9bf2d97dcfe9333a427ed`、`534146df63da8fc29367ec390d4accb285d4cda2150a9f487412d664d40a0a32` 和 `bae813b150343cdae06ccc99317332f7ad49598dc9f9bf2d97dcfe9333a427ed`。

升级与切回均复跑 Artisan 迁移、待执行检查、首页及注册页；94 条迁移和既有 MySQL 业务记录保持一致。每次更换应用容器时保留挂载数据，Worker 接续了停机时存入 Redis 的作业。守卫用时 112.11 秒，退出 0。证据为 `target/tmp/artisan-db-sqlsrv/rc-968058847/linux-upgrade-rollback.log`。 [候选 OCI 与许可](08-04/docker.md#rel-v01-968058847-linux-full) · [正式分发条件](#rel-v01-p0-12-approval)

## fa485da85 六组制品的收件验收 {#rel-v01-fa485da85-all-downloads}

将冻结候选 `fa485da8519744adf507c3b5217795a43a602a3a` 的两套 Windows x64 ZIP、两套 Linux x86_64 OCI、独立 Rustdoc 和三语站点置于回环 HTTP 下载入口。收件人逐一下载六份制品及匹配许可，复算 14 项摘要并核对 OCI 索引和层。四套应用通过 24 次 MPL 源码检查，覆盖八份不同归档。错配许可被拒绝，缺失地址返回 404。 [Windows 轻量](extension-release-licenses.md#rel-v01-fa485da85-windows-default-zip) · [Windows 完整](extension-release-licenses.md#rel-v01-fa485da85-windows-full-zip) · [Linux 两套镜像](08-04/docker.md#rel-v01-fa485da85-linux) · [文档制品](#rel-v01-fa485da85-doc-downloads)

两套 OCI 对应的 75 个精确 Debian 源码版本均可从同一入口下载。从收件人的视角核对 241 个文件、`.dsc` 清单及摘要，并实际展开 apt、coreutils、curl、libcap2、pcre2。守卫 `rel-v01-windows-full-check` 在 95.09 秒退出 0。原始输出为候选目录的 `recipient-all-platforms-current.log`，摘要与回执详见 `recipient-all-platforms/download-rehearsal/`。

再次读取 `eventsource-stream`、`kbkdf`、`serde-save` 的公开上游 HEAD，均与已核对的源码树一致。三项归属仍待发布责任人确认。原始复核为 `upstream-license-head-recheck.json`。正式下载、平台及分发条件继续按发布矩阵跟踪。 [正式分发条件](#rel-v01-p0-12-approval)

## fa485da85 文档分发与收件 {#rel-v01-fa485da85-doc-downloads}

从同次构建分别制备 Rustdoc 与站点的许可随附包，逐项核对原文及 ZIP CRC，共 86 和 201 个条目。站点侧复核 105 个实际安装的 npm 包和 764 个站点资产。收件端从回环 HTTP 下载两套制品及各自的许可，重算四份摘要，拒绝错配许可，确认缺失地址返回 404。 [站点构建与浏览器](laravel-rust-navigation.md#rel-v01-fa485da85-docs)

| 制品 | SHA-256 |
| --- | --- |
| `openrust-rustdoc-fa485da85.zip` | `df7a651abd627ad7bbabb7964cc4340e6a3f0a3212b7c0218e1c0ed50182c377` |
| `openrust-site-fa485da85.zip` | `d09ba740d8ee1728c9928645aed667a422d75701c0a291fbce1bbf96446e19e0` |
| `rustdoc-licenses.zip` | `ae06e58bcd54016fdd3ed850ec7ddf001aeba9cfafdc235df8c4185e974b50c0` |
| `site-licenses.zip` | `6c9631ca56242236bcf3ff77fc34aa19b6b4a0cc3e7ade5493c661cbdae03281` |

账本中的制品与许可摘要以候选目录的 `SHA256SUMS.docs-with-licenses` 和 `doc-download-receipt.json` 为准。 [正式分发条件](#rel-v01-p0-12-approval)

## fa485da85 完整镜像升级与回滚 {#rel-v01-fa485da85-rollback}

在隔离 Compose 项目中保留 MySQL 8.4.13、Redis 8.12.0 与应用数据卷，先运行完整镜像 `16b3311bd`，随后替换为 `fa485da85`，再切回原镜像。每次均检查实际镜像摘要和 Nginx 转发的 `/up`、`/register`，对隔离 MySQL 执行 Artisan 迁移并复核 94 条已执行迁移的内容与批次。预置的用户行、文件标记均保留。两次切换的 SIGTERM 正常退出，停止后入队的 Redis 作业由恢复后的 Worker 完成，未留下失败作业。这次演练覆盖两候选使用同一数据库结构的替换与回滚。

首次探针在旧版普通重启过程中未捕获短暂的 502。将探针修为在有限时间内轮询并确认该状态后重跑，实际捕获 502 并恢复到 200，完整演练在 `rel-v01-linux` 守卫下用时 145.02 秒、退出 0。记录位于 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/linux-upgrade-rollback-retry.log`。 [两套候选镜像](08-04/docker.md#rel-v01-fa485da85-linux)

## 16b3311bd 六组制品的收件验收 {#rel-v01-16b3311bd-all-downloads}

将同一冻结候选的两套 Windows x64 ZIP 加入已验的两套 Linux x86_64 OCI、Rustdoc 和三语站点。经回环 HTTP 下载六份制品及各自匹配的许可包，复算 14 个外层摘要、两个 OCI 索引及层摘要。24 次 MPL 对应源码检查覆盖八份不同归档。Windows 轻量与完整许可分别核对 450／850 项普通 Cargo 依赖和 4／8 份 MPL 源码。 [Windows 轻量制品](extension-release-licenses.md#rel-v01-16b3311bd-windows-default-zip) · [Windows 完整制品](extension-release-licenses.md#rel-v01-16b3311bd-windows-full-zip) · [Linux 与文档制品](#rel-v01-16b3311bd-linux-doc-downloads)

首轮六组制品摘要匹配并拒绝错配许可，Debian 对应源码复验期间触及 32 GB 停线。守卫取得排他锁后回收 36,434,534,400 字节的构建及可弃置测试产物，锁文件保持原 inode。使用保留的制品与对应源码缓存重新演练，守卫 `rel-v01-windows-full-check` 在 87.48 秒退出 0。收件人下载 75 个 Debian 精确源码版本的 241 个文件，核对 `.dsc` 引用并展开 apt、coreutils、curl、libcap2、pcre2 五项。错配许可被拒绝，缺失资源返回 HTTP 404。

原始输出为 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/recipient-all-platforms-after-stop.log`，收件清单与回执位于同候选的 `recipient-all-platforms-after-stop/download-rehearsal/`。目标实机、正式渠道、三项上游归属与实际分发批准按原条件跟踪。 [正式分发条件](#rel-v01-p0-12-approval)

## 2026-12-28 候选 16b3311bd 的文档制品与取件 {#rel-v01-16b3311bd-doc-downloads}

冻结候选 `16b3311bd` 的 Windows x64 与 Linux x86_64 轻量、完整预设共八组普通及构建依赖清单，包名、版本与许可声明均与既有分发基线匹配。依照通过验收的完整安装输出重建候选安装源码，核对 69 个生成文件、44 个默认 feature 及根锁文件。该项验证完整预设的构建输入。既有 Windows ZIP、Linux OCI 与 Debian 源码收件证据归于 `5af36abe7`。 [既有全平台取件记录](#rel-v01-5af36abe7-full-platform-download)

当前候选的 Rustdoc 和三语站点各自生成许可随附包，核对原文、CRC、105 个实际安装的 npm 包及站点随附资产。收件人在回环 HTTP 逐一下载两份制品与两份许可包，重算四份摘要，拒绝错配许可并确认缺失文件返回 404。

| 制品 | SHA-256 |
| --- | --- |
| `openrust-rustdoc-16b3311bd.zip` | `30d60324a1239a5ca57233ba9e8dc86a6d4cc7f707f51fae6f162a5d020817ec` |
| `openrust-site-16b3311bd.zip` | `e13ff9da8c6bf09b09ff7bf61f2a67d6395670f8822b11013cbc4651161197d3` |
| `rustdoc-licenses.zip` | `14cfde6390c40a9e033f701241dd5f41512fdf69f92ca6038935eaabe437b832` |
| `site-licenses.zip` | `a42440990adbbb9ca158fe4e7b4ee718831de2f2101c17efadff6a1dcf1df10e` |

原始记录为 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/` 的 `release-graph.log`、`full-projection.log`、`rustdoc-site-resume.log`、`SHA256SUMS.docs-with-licenses` 和 `doc-download-receipt.json`。正式渠道、三项上游归属与分发批准见[正式随附条件](#rel-v01-p0-12-approval)。

同轮重新核对了留存的 `5af36abe7` 两份 Windows x64 应用 ZIP、两份 Windows 许可随附和两个 Linux/AMD64 OCI 索引。SHA-256 与该候选清单及 OCI 元数据匹配。日志为 `retained-application-artifacts.log`。

## 2026-12-28 候选 16b3311bd 的 Linux OCI 与文档收件 {#rel-v01-16b3311bd-linux-doc-downloads}

两套重新导出的 Linux x86_64 镜像各自生成许可包。轻量预设核对 440 项普通 Cargo 依赖、4 份 MPL 对应源码，完整预设核对 831 项普通 Cargo 依赖、8 份 MPL 对应源码。两套均核对 Debian 运行层 106 个软件包的实际版权文件与此前确认的对应源码版本。 [镜像证明和部署](08-04/docker.md#rel-v01-16b3311bd-linux)

| 收件制品 | 制品 SHA-256 | 匹配许可包 SHA-256 |
| --- | --- | --- |
| Linux 轻量 OCI tar | `9b29b200313dd71d33cc83255eb1abb01f5be8f7223cb780e90fa43139018f46` | `5d15892e77759de9f635f08256fd62a4c637553c729f1cf02596dfe9f8afd729` |
| Linux 完整 OCI tar | `59800ffcbe367463391a8289aa31d643efde1903f0bb2623b434206d0e196be6` | `a7d97ceefd50eb140df11f069e5a539ec8a47b13aaa068cde74333e611bf6db3` |
| Rustdoc ZIP | `30d60324a1239a5ca57233ba9e8dc86a6d4cc7f707f51fae6f162a5d020817ec` | `14cfde6390c40a9e033f701241dd5f41512fdf69f92ca6038935eaabe437b832` |
| 三语站点 ZIP | `e13ff9da8c6bf09b09ff7bf61f2a67d6395670f8822b11013cbc4651161197d3` | `a42440990adbbb9ca158fe4e7b4ee718831de2f2101c17efadff6a1dcf1df10e` |

收件端经本机 HTTP 下载以上四组制品与随附包，核对 10 个外层摘要、两个 OCI 索引和所引用的层摘要。12 次 MPL 源码检查覆盖 8 份不同归档。逐项下载 75 个 Debian 精确源码版本的 241 个文件，核对 `.dsc` 的成员摘要并用 `dpkg-source` 解包 5 个样本。错配许可和不存在资源均按预期拒绝。

证据位于候选目录的 `linux-and-doc-receipts.log` 与 `recipient-linux-and-docs/download-rehearsal/` 下的 `receipt.json`、`downloads.json` 和 `SHA256SUMS`。同候选的 Windows 两套制品随后纳入六组收件演练。 [六组收件证据](#rel-v01-16b3311bd-all-downloads) · [正式随附条件](#rel-v01-p0-12-approval)

<a id="rel-v01-5af36abe7-full-platform-download"></a>

## 2026-12-27 冻结候选的六组制品收件验收

冻结候选 `5af36abe7` 的完整 Windows x64 ZIP 许可包 SHA-256 为 `7267f6ef7ade2af278c065dd03e153f3ab040b93cbb3e61cc10976b1eee2508d`。核对 850 项锁定普通依赖、1,593 个许可 ZIP 条目的 CRC 与原文，以及八份不同的 MPL 对应源码。随附包绑定完整制品 `53f5a74816259963269d929549c76505a9248e0b52390e3ca0882d6a5a2c1059`。 [完整 Windows ZIP 与运行证据](extension-release-licenses.md#rel-v01-5af36abe7-windows-full-zip)

本机收件人经回环 HTTP 验证两套 Windows ZIP、两套 Linux OCI、Rustdoc 和三语站点及各自匹配许可。复算 14 个外层摘要、24 个 MPL 源码引用及八份不同源码。重新下载 75 个 Debian 源版本的 241 个组成文件，在 WSL2 展开五项；匹配错误的许可包被拒绝，缺失文件返回 404。

守卫 `rel-v01-windows-full-check` 的 Windows 许可阶段耗时 4.64 秒，收件阶段耗时 93.81 秒，均退出 0。证据位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `windows-full-delivery.log` 和 `recipient-full-platforms/download-rehearsal/`。三项上游归属、正式渠道和分发批准继续按[正式条件](#rel-v01-p0-12-approval)跟踪。

<a id="rel-v01-5af36abe7-linux-full-license"></a>

## 2026-12-27 冻结候选完整 Linux 镜像的许可

`linux-full-licenses.zip` 绑定冻结候选 `5af36abe7` 的完整 Linux x86_64 OCI 索引 `sha256:2c2a7bf39b6479e0c46643fe6c615825ea9fb919c5f00f4de9ddaff41e06d53a`。随附包 SHA-256 为 `6cb665cc6088dd5773f50ff872fcbb0e5f05393915c676c6489b09a86ccc3c21`。核对 831 项锁定普通依赖、1,681 个 ZIP 条目的 CRC 和原文、实际镜像的项目、Webhook、Passkeys 和工具链声明，以及八份不同的 MPL 对应源码。镜像中的 106 份 Debian 版权和 14 个通用许可与已取件的 75 个源版本一致。原始结果为 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/linux-full-licenses.log`。 [完整 Linux 运行证据](08-04/docker.md#rel-v01-5af36abe7-linux-full)

<a id="rel-v01-5af36abe7-linux-full-download"></a>

### 完整 Linux 制品的本机收件验收

独立客户端通过本机 HTTP 下载完整 Linux OCI、匹配许可与此前四份制品及各自许可。完整 OCI 临时传输归档的 SHA-256 为 `9ce081acbb4aed55772bb1bbc8bd11849b9c20da29c21234c34104cd89871234`。共核对 5 组制品、12 个外层摘要及 16 个 MPL 源归档引用，匹配八份不同源码。对调许可包会被拒绝，缺失文件返回 404。收件人重新获取 75 个 Debian 源版本的 241 个文件，并在 WSL2 分别展开 `apt`、`coreutils`、`curl`、`libcap2` 和 `pcre2`。

守卫 `rel-v01-download-5af36` 运行 `recheck-release-downloads.py --full-linux` 耗时 127.52 秒，退出 0。日志和下载收据位于 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `full-linux-download.log` 和 `recipient-full-recheck/download-rehearsal/`。 [正式分发条件](#rel-v01-p0-12-approval)

<a id="rel-v01-5af36abe7-download"></a>

## 2026-12-27 冻结候选 5af36abe7 的许可与对应源码取件

以 `5af36abe76733f0b9448770d2e0fbc41e2f03be9` 构建 Windows x64 轻量 ZIP、Linux x86_64 轻量 OCI、Rustdoc 和三语站点。八组锁定 Cargo 图与先前候选的包名、版本和声明一致。Windows 和 Linux 轻量预设分别含 450 和 440 项普通依赖。许可包逐项核对 CRC、文件原文和四份 MPL 对应源码，包含 Windows ZIP 里的三份声明，以及实际 Linux 镜像里的 106 份 Debian 版权和 14 个通用许可。 [Windows 制品](extension-release-licenses.md#rel-v01-5af36abe7-windows-default-zip) · [Linux 制品](08-04/docker.md#rel-v01-5af36abe7-linux-default) · [文档制品](#rel-v01-5af36abe7-doc-licenses)

| 文件 | SHA-256 |
| --- | --- |
| `windows-default-licenses.zip` | `7c030320f4d44062ff7ceef997e327f56413873b90ef29d095d5e89cbc956018` |
| `linux-default-licenses.zip` | `6e3e623e279a8ee08b30630ce4ed2404d094b931251b49100111d8362336e3b6` |
| 本机收件演练的 `linux-default-oci.tar` | `cb60b635a596cd9f0725282855c6ec40e653b4ae153ac72642314697d8ea9c16` |

独立 `curl.exe` 客户端通过回环 HTTP 下载四份制品与匹配许可包，复算 10 个外层摘要并遍历 OCI 索引及其描述符。Windows 和 Linux 许可包内共核对八份 MPL 源码引用，对应四份不同归档，逐一读取源包中的 Cargo 名称和版本。对调许可包被拒绝，缺失文件返回 404。收件人重新下载并校验 75 个 Debian 源版本的 241 个组成文件及 `.dsc`，在 WSL2 实际展开 `apt`、`coreutils`、`curl`、`libcap2` 和 `pcre2`，核对完整源版本。

日志为 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/release-licenses.log`，下载摘要、索引和收件记录位于同目录的 `recipient-recheck/download-rehearsal/`。两套完整预设见[同候选六组收件验收](#rel-v01-5af36abe7-full-platform-download)。三项上游归属、正式下载和分发批准继续按[正式条件](#rel-v01-p0-12-approval)跟踪。

<a id="rel-v01-5af36abe7-doc-licenses"></a>

## 2026-12-27 冻结候选 5af36abe7 的文档许可

匹配 `5af36abe7` 生成独立 Rustdoc 和三语站点各自的许可包。前者核对 86 个 ZIP 条目，后者核对 201 个条目的 CRC 和字节。核对 Rust 工具链原始声明、71 份导出源码声明、npm 锁定的 105 项实际安装包及 764 项前端资源。保留六份从固定上游取得的原始声明，按锁定版本比对。 [文档制品](laravel-rust-navigation.md#rel-v01-5af36abe7-docs)

本机收件人经 HTTP 下载两个制品和各自的许可包，逐一核对摘要与匹配关系。对调许可包会拒绝，缺失路径返回 404。Rustdoc 与站点许可包 SHA-256 分别为 `5af03f05591c08a292a5456cb5f218a5b00c4ec43ab4e1ba521874b599ab09cc` 和 `b0c33efc1fa75ee7aca3ffb443e597cb23ac559af616513ece7e58bdca80c60e`。原始日志、凭证和摘要在 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/` 的 `doc-packages.log`、`doc-download.log`、`doc-download-receipt.json` 和 `SHA256SUMS.docs-with-licenses`。

## 2026-12-27 Linux 轻量镜像许可 {#rel-v01-c0f3ffe41-linux-licenses}

为 `c0f3ffe41` 的 Linux x86_64 轻量镜像生成本机许可随附包，绑定 OCI 索引 `sha256:8e8e2cab877e3468e07aebc1ef3f10402bde56936eaf3908788b2f0fd2ba84ef`。逐条核对 987 个 ZIP 条目的 CRC 和字节。采用已复验的 440 项普通 Cargo 依赖及四份 MPL 对应源码，逐项从实际镜像核对当前项目声明、106 份 Debian 版权文件和 14 个通用许可文件名。Debian 二进制包版本与对应源码索引均与之前的 75 个源码包和 241 份已校验文件匹配。 [镜像和 Compose 验收](08-04/docker.md#rel-v01-c0f3ffe41-linux-default) · [历史对应源码下载](#rel-v01-p0-12-download)

许可随附包 SHA-256 为 `ff2ba3702b4aa4945a64dc7e70068317afcb6006fc21e8e138cebae6fa5aedea`，日志及绑定清单位于 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/` 下的 `linux-licenses.log` 和 `linux-license-companion/manifest.json`。实际镜像下载渠道及正式分发仍按原条件验收。

## 2026-12-27 Windows 轻量候选许可与下载 {#rel-v01-c0f3ffe41-windows-licenses}

Rust 1.99.0 按根锁文件重算 Windows x86_64 和 Linux x86_64 的轻量与完整依赖集合。普通依赖及加入构建依赖后，Windows 两套分别为 450／471、850／871，Linux 两套为 440／461、831／852。与原始账本逐项比较，包名、版本及许可集合一致。锁文件仅新增 Telescope 对已锁定 `percent-encoding` 的引用。记录位于 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/dependency-licenses.log`。

为 `c0f3ffe41` 的 Windows x64 轻量 ZIP 更新匹配的许可包，核对 881 个条目的 CRC 和字节。包内三份发行声明按实际制品核对，保留当前提交更新过的根第三方声明，并核对源码树声明与固定提交一致。450 项普通依赖范围与对应的四份 MPL 源码均有记录。许可包 SHA-256 为 `59447dc70479391092f5c7617b02f76989e72ee38442061c9a2b41176ff72359`。 [Windows 运行证据](extension-release-licenses.md#rel-v01-c0f3ffe41-windows-default-zip)

本机收件演练下载 Windows 精简 ZIP、独立 Rustdoc ZIP、三语站点 ZIP 及三份对应许可包，六份摘要全部相符。识别并复核 Windows 包内四份 MPL 源码的路径和 SHA-256。对调许可随附包时拒绝，缺失路径返回 404。原始记录在 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/{windows-licenses,local-release-downloads}.log`，收件凭证为 `local-release-download-receipt.json`。正式分发渠道、目标实机和归属确认按原条件跟踪。 [批准条件](#rel-v01-p0-12-approval)

## 2026-12-27 文档候选许可与下载 {#rel-v01-c0f3ffe41-doc-licenses}

为 `c0f3ffe41` 的独立 Rustdoc 和三语站点组装相符的本机许可随附包。Rustdoc 原始工具链声明七份，站点两个 API 入口各七份，另核对 71 份已导出源码的声明。站点的 npm 锁文件及 105 项实际安装包均与既有证据一致，逐项复核包内可取得的声明及六份原先从锁定上游归档取得的声明。764 项实际前端资源重新计算摘要。 [文档候选](laravel-rust-navigation.md#rel-v01-c0f3ffe41-docs)

本机收件人通过回环 HTTP 下载两个制品及各自的许可包，四个下载项逐一校验 SHA-256 并检查许可包绑定的制品。对调随附包时验收明确拒绝，缺失路径返回 404。Rustdoc 与站点随附包 SHA-256 分别为 `c04decdecce2ca173b47f43d6f2ab670b107fc757d79cb72998008fc4818a169`、`ddcfa845d3e3e32d0f8e6080a172c3078bffeea5895876292a9d62d18ddcf7ef`。收件记录与完整摘要在 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/{doc-download-receipt.json,SHA256SUMS.docs-with-licenses}`。

历史 Windows ZIP、两套 Linux 本机镜像、六份原许可包及已有 Debian 75 个源码包的 241 份文件已按原清单复核摘要，证据仍对应各自构建提交。实际交付渠道、三项上游归属及分发批准继续单列。 [历史收件人证据](#rel-v01-p0-12-download) · [批准条件](#rel-v01-p0-12-approval)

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

- 四组共 881 个包标识，许可字段有声明。834 份 registry `.crate` 实际摘要与锁文件一致。包内采集到的许可、声明文本逐项与已校验的原始归档比较。缺少独立文本的五项继续追查锁定源码和维护者声明，后续结果见[本机随附验收](#rel-v01-p0-12-attachments)。
- 随附的 OpenRust、Rust 标准库及可选 Webhook 许可已在实际 ZIP 和镜像逐字节核对。补充证据包含普通依赖图中 8 项 MPL 对应源码，其中 7 份来源为经锁校验的 crate，1 份为与制品一致的仓内 `crypto-glue` Git 归档。正式分发时需把适用的第三方声明和源码获取说明纳入交付。两套 Windows `main.exe` 都实际导入 VCRUNTIME140 与 UCRT，ZIP 中无 DLL。两套 Debian 镜像各有 106 个相同版本的已装系统软件包，逐项核对随附版权文件并读取真实动态链接结果。[Debian 版权文件说明](https://www.debian.org/doc/debian-policy/ch-docs.html#copyright-information)
- 站点锁文件有 130 项 npm 包记录，与原构建环境对照确认 105 项已安装并收集对应许可文本。用 Rust 1.99.0 新生成的最小 Rustdoc 核对独立快照及站点两处 API 目录的 7 份静态版权文件。前端构建依赖清单随证据留存，正式站点仍需确认最终对外分发的资源和声明。[P0-11 已验站点](laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

本地 `target/tmp/rel-v01-p012/candidate-dependency-evidence.zip` 的 SHA-256 为 `a431dfe9d23e734e2ec30b5fe4000dddd56ade4f5f70fb587597f2bc08620143`。打开归档复验 CRC、清单及对应文件摘要。`license-inventory.json`、`SHA256SUMS.local`、`OCI-DIGESTS.local` 和相关日志位于同目录。构建守卫的依赖核查、许可证据与最终摘要阶段均退出 0。该证据包是本机随附组包的固定输入。

<a id="rel-v01-p0-12-attachments"></a>

## 本机许可随附与收件侧验收

2026-12-25 同步远程主线 `19d4e2ccb9ba3cdf1c3aeb6ae9f12ed406894e74`。重新核对五份锁定 crate 摘要、原始源码提交及核查时的上游源码树，逐项记录如下。

| 依赖 | 已收录的原文及结论 |
| --- | --- |
| `simd_helpers 0.1.0` | 维护者在 `5ef414be0dc782df1de66beed71f8db25742cb8e` 补充 MIT 原文和第三方声明，明确覆盖锁定提交 `ca1a2f84aa386d758e98f8a609d990263932fb85` 及生成的代码。两份原件随完整预设归档，仓库根声明收录许可全文及适用范围。[许可原件](https://github.com/lu-zero/simd_helpers/blob/5ef414be0dc782df1de66beed71f8db25742cb8e/LICENSE) · [第三方声明](https://github.com/lu-zero/simd_helpers/blob/5ef414be0dc782df1de66beed71f8db25742cb8e/THIRD_PARTY_NOTICES.md) |
| `selectors 0.35.0` | 锁定提交 `71737ad5c8b29c143a6c992af6222833f5d38b43` 的 `lib.rs` 与已发 crate 对应文件字节一致，原始 MPL 文件头、完整源码及 Mozilla 许可原文均可从四份应用随附包获得。[锁定源码声明](https://github.com/servo/stylo/blob/71737ad5c8b29c143a6c992af6222833f5d38b43/selectors/lib.rs) · [Mozilla 许可原文](https://www.mozilla.org/MPL/2.0/index.txt) |
| `eventsource-stream 0.2.3` | 已发 crate 与锁定提交的 README 字节一致，声明 `MIT OR Apache-2.0`。两处源码均未找到独立的归属及声明原件。纳入完整预设随附包，待确认适用的版权和声明。[锁定 README](https://github.com/jpopesculian/eventsource-stream/blob/3d46f1c758f9ee4681e9da0427556d24c53f9c01/README.md) |
| `kbkdf 0.1.0-rc.1` | 已发 crate 与锁定提交的包 README 字节一致，仓库 README 也声明 `MIT OR Apache-2.0`。已收录两份 README。包及锁定仓库均未找到独立的归属及声明原件，完整预设待确认。[锁定包 README](https://github.com/RustCrypto/KDFs/blob/a163784aa7d04b9496e3fb7afb56ef8fdeb35512/kbkdf/README.md) |
| `serde-save 0.1.1` | 已发 crate 的 `Cargo.toml.orig` 与锁定提交的原始清单字节一致，声明 `MIT OR Apache-2.0`。两处均未找到独立的归属及声明原件，四套应用预设待确认。[锁定 Cargo.toml](https://github.com/aatifsyed/serde-save/blob/c61ba4832ffbebf5a25fa200ed9e57c91a9b7555/Cargo.toml) |

每份随附包以清单绑定原 ZIP SHA-256 或 OCI 索引摘要。应用包从实际候选复制项目声明、标准库版权和适用的 Webhook 声明，完整预设另保留已安装的 Passkeys 浏览器资源声明。按照固定源码补入工作区依赖和本地前端依赖的嵌套声明，包含 `imgalifier-avif 0.1.0` 内嵌 `rav1d` 的 BSD-2-Clause 原文和来源记录。其原文也收录到仓库根声明。三个待确认包的原始双许可表述和 Apache 官方文本已归档，适用许可分支及随附归属仍由发布责任人确认。[项目随附声明](../../../THIRD_PARTY_NOTICES.md) · [Apache 2.0 第 4 节](https://apache.org/licenses/LICENSE-2.0.html#redistribution)

四份应用随附包均有 `MPL-SOURCE.txt`，按依赖列出包内路径、校验和与解包目录。两份轻量包各随附 4 份源码，两份完整包各随附 8 份源码。合计 8 份不同源码，包括 7 份锁定 crate 和 1 份 `crypto-glue` Git 归档。两套完整包的该归档逐个文件与各自构建提交比对。正式交付时，下载页或 OCI 摘要对应的使用说明应在制品旁提供匹配的随附包和源码取得说明。收件人可直接取得归档内源码，无须源码构建环境或另付费用。渠道选定后用接收方权限核实实际取件入口和下载摘要。[MPL 2.0 第 3.2 节](https://www.mozilla.org/en-US/MPL/2.0/#responsibilities) · [Mozilla 分发说明](https://www.mozilla.org/en-US/MPL/2.0/FAQ/)

两套 Linux 容器离线重验 106 项 Debian 运行包和版权文本，各保留 14 个通用许可文件名和固定版本的 Debian 源码查询索引。Linux 对外分发时需按实际渠道核定受相应许可约束的软件包的对应源码提供方式。Windows ZIP 依赖目标系统的 VCRUNTIME140 与 UCRT。独立 Rustdoc 保留 7 个工具链声明，站点的两个嵌入位置各保留对应原件。站点另附 105 个已安装 npm 依赖的许可和 764 个实际生成资源的摘要，正式托管的资产归属和声明入口按最终站点复核。[Debian 版权规范](https://www.debian.org/doc/debian-policy/ch-docs.html#copyright-information) · [Debian 对应源码说明](https://www.debian.org/CD/vendors/legal) · [Debian 历史归档](https://www.debian.org/doc/manuals/debian-faq/ftparchives)

| 本机随附包 | SHA-256 |
| --- | --- |
| `windows-default-licenses.zip` | `2cb5325557dcd5593c3e7083da394c19cabe1e671d8f08744c7b48c233f6a131` |
| `windows-full-licenses.zip` | `4ea91f1b5dbc763a3e83d1ca4eb12c8a73738fd6eb13fd14f7a786aac23d37a6` |
| `linux-default-licenses.zip` | `44a65d93d6ca9f512d4078a132b16be220c995757535cac6497403d5f3556dc3` |
| `linux-full-licenses.zip` | `ed67067cddd592ed7e13ac5bc1adce66f54e07eb7ec67afc442c99513bac5c48` |
| `rustdoc-licenses.zip` | `74f933bc45e60302c30e9313b08c997d19644ee977753a150f4264c7a707c51f` |
| `site-licenses.zip` | `bc2bd5be80c36e324441e83087de2427756c89986055c29f70b878180b38ee82` |

文件存于 `target/tmp/rel-v01-p012-attachment/staged/`。外层 `SHA256SUMS` 共 12 项，含六份随附包、四份原 ZIP、`distribution-manifest.json` 和 `OCI-DIGESTS`。两套 OCI 镜像重新导出并复算 23 份唯一描述符。四份原 ZIP 和两套原镜像摘要均与[固定候选](#rel-v01-p0-12-artifacts)一致。独立验收按收件人说明操作，用系统 `tar.exe` 完成 24 次解包，核对 8 份不同源码的摘要和包版本。守卫工作流 `rel-v01-p012-attachment` 的 `upstream.log`、`artifacts.log`、`assembly.log` 和 `final.log` 在 `staged/` 的上一级。

<a id="rel-v01-p0-12-download"></a>

## Debian 对应源码与收件人下载演练

2026-12-25 同步至 `30d0b9ac22dbf1d09f2cf4351152df1ffe102afd`。复用已验的四份 ZIP、两套 Linux 镜像和六份许可随附包。两套 Linux 镜像的随附清单各记录相同的 106 个运行时二进制包，按源码包名和源版本去重后有 75 项。查询使用完整 Debian 源版本，包含 epoch 和安全更新后缀。

- 用 Debian Snapshot 的精确版本接口定位每个 `.dsc` 和组成文件。从 Debian 官方镜像实下载全部 241 个文件，共 301,225,770 字节。核对 `.dsc` 的 `Source`、`Version` 和 Snapshot 对象摘要，再按其 `Checksums-Sha256` 复算每个组成文件的大小和 SHA-256。另取 `apt`、`curl`、`libcap2`、`pcre2` 的 Snapshot 对象作交叉校验，四份 `.dsc` 与官方镜像字节一致。文件清单保留来源和可单独下载的对象地址。核验范围是固定版本、文件完整性及官方档案来源，未逐个验证打包者的 OpenPGP 签名。[精确版本和校验清单](rel-v01-debian-sources.tsv) · [Debian Snapshot](https://snapshot.debian.org/) · [Debian 源码控制文件](https://www.debian.org/doc/debian-policy/ch-controlfields.html#debian-source-control-files-dsc)
- 下载入口仅监听 `127.0.0.1`。独立 `curl.exe` 客户端从入口找到制品、相配的许可包、SHA-256 清单和 Debian 对应源码页。从空目录实际下载四份原 ZIP、两份本地 OCI 导出及六份许可包，校验外层 14 项摘要、许可归档内的全部摘要和实际制品标识。下载的两份 OCI 导出另核对固定镜像索引及其描述符链。挂错预设的许可包被拒绝，不存在的文件返回 HTTP 404。
- 四套应用通过下载页找到许可包中的 `MPL-SOURCE.txt`，从收件端实际取得并核对 24 份归档引用、8 份不同的对应源码及其包版本。Debian 源码页列出全部 75 项，收件人逐个下载 241 个文件并重新核对 `.dsc` 与组成文件。WSL Ubuntu 24.04 的 `dpkg-source -x` 实际展开 `apt`、`coreutils`、`curl`、`libcap2`、`pcre2` 五项，并核对 `debian/changelog` 中的完整源版本。

演练采用同一交付渠道提供匹配源码的方案。分发责任人应在镜像的固定摘要入口旁直接提供随附许可和源码入口。保留每个适用的 Debian 源版本的原始 `.dsc` 与全部组成文件，由分发方在交付下载位置提供相应副本，并按受适用许可约束的分发方式维护取件条件。Debian 镜像和 Snapshot 用于获取原件和追溯版本。收件人将同一源版本的 `.dsc` 和组成文件下载到同一目录，校验后可运行 `dpkg-source -x libcap2_2.66-4+deb12u3.dsc` 等对应命令。MPL 通过同页的许可 ZIP 提供对应源文件和取件说明。目标渠道选定后，使用与收件人相同的访问权限重跑取件并核对最终摘要。[Debian 分发说明](https://www.debian.org/CD/vendors/legal) · [GPLv2 第 3 节](https://www.debian.org/legal/licenses/gpl2) · [MPL 2.0 第 3.2 节](https://www.mozilla.org/en-US/MPL/2.0/#responsibilities)

本机证据位于 `target/tmp/rel-v01-p012-attachment/download-rehearsal/`，含 `debian-source.json`、`downloads.json`、`SHA256SUMS`、`receipt.json`、下载页、源码缓存和日志。下载端副本及临时 OCI 导出由构建守卫回收，HTTP 夹具已退出。复跑使用现有候选和守卫工作流 `rel-v01-p012-attachment`，依次运行本机目录的 `fetch_debian.py` 和 `verify-download.py`。

<a id="rel-v01-p0-12-approval"></a>

## 目标环境与正式分发批准

2026-12-30 核对当前可用环境。主机为 Windows x64，当前进程无提升的管理员权限，Docker 当前后端为 Desktop 的 Linux x86_64。该机已保留两套 ZIP 的登录会话托管、Docker 后端及回环文档和下载证据。下表各项保留独立恢复条件。 [本机文档版本演练](laravel-rust-navigation.md#rel-v01-968058847-independent-versions)

| 待验范围 | 恢复条件 |
| --- | --- |
| 原生平台及服务托管 | 提供 Linux x86_64 隔离实机及非交互 Docker 权限。Windows 需 ARM64 实机、独立无 Rust/MSVC 主机及授权的系统级 SCM 和服务账号。Hyper-V Linux、Windows 容器、macOS 实机及签名公证按选入的交付范围执行。 |
| 外部部署、文档及真实服务 | 确认生产域名、TLS 和目标部署权限。选定独立 `0.x` 文档来源及托管前缀，复验实际站点。供应商账号和正式服务仅按获准的首发范围验收。 |
| 三项上游归属确认 | 发布责任人确认 `eventsource-stream`、`kbkdf`、`serde-save` 的适用许可分支及原始版权、适用声明，或批准替换并复验。轻量预设只涉及 `serde-save`。 |
| 实际交付渠道的许可和对应源码 | 本机下载、MPL 取件和 Debian 对应源码镜像方案已验。发布责任人确认正式渠道的制品配对、源码托管及取件条件，核对站点最终公开资源及声明入口，在正式地址按收件人权限复验并复算下载摘要。[本机下载演练](#rel-v01-p0-12-download) |
| 正式分发批准 | 发布责任人确认版本、渠道、目标硬件及用户验收，取得明确分发授权后进入正式发布流程。 |

[P0-09 原生环境与权限](08-04/docker.md#rel-v01-p0-09-linux-full) · [P0-10 实机与外部条件](rel-v01-windows-hosting.md#rel-v01-p0-10-windows-external) · [候选发布矩阵](../todo.md#rel-v01-candidate-matrix)
