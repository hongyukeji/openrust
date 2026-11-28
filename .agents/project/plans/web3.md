# Web3 SDK 扩展与 EVM 靓号钱包开发计划

首版已实现并完成 Windows 验收，见[验收记录](../audits/web3/README.md)。计划范围包括可选的 `openrust-web3` 扩展及独立可选的 `openrust-evm-wallet-vanity` 工具 `evm:wallet:vanity`。扩展默认关闭，由需要 Web3 的应用显式启用。

## 方案调研与复用

2026-11-28 核对了 GitHub 上的 Rust 工具、Laravel 生态包及项目固定基线。在本次核对的候选中，尚未发现同时覆盖中段排除字符、按任务恢复和加密结果原子保存的现成组件。

| 对象与版本 | 采用方式与依据 |
| --- | --- |
| Laravel 固定文档与 Goravel v1.18.0 | 沿用包发现、服务提供者、可发布配置、容器注入和 Artisan 命令签名。Goravel 的 `Signature`、`Artisan.Register` 和 `Register`／`Boot` 提供编译型语言的装配参考。 [Laravel packages.md](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/packages.md) · [Laravel artisan.md](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/artisan.md) · [Goravel 命令契约](https://github.com/goravel/framework/blob/a554ced468cada50a269780692a0491e5f9e3a11/contracts/console/command.go) |
| Alloy `f67ec62` 与 Foundry Cast `5f86124` | 直接依赖 Alloy 的本地签名及 Keystore 能力，链上阶段再启用 RPC。Foundry 源码的并行搜索和首尾字节匹配可用于设计对照。其命令把私钥写入终端和普通 JSON，搜索循环缺少本需求的任务断点。因此首版用包内的小型搜索循环和现有 SQLite 连接与事务能力。 [Alloy 源码](https://github.com/alloy-rs/alloy/tree/f67ec62bb97eb302422a5df76048831590c4b853) · [Foundry 搜索和保存源码](https://github.com/foundry-rs/foundry/blob/5f86124b03b15c4f6c16e06a22b5a6b73a249edb/crates/cast/src/cmd/wallet/vanity.rs) |
| 1inch profanity2 `623adf9` 与 1miner `cd6b6df` | 作为 GPU 候选。公开起始公钥和偏移的设计让私钥保留在本地。已查阅的匹配格式支持固定位和通配位，中间禁用字符、稳定的批次进度和持久化仍需验收。1miner 的 CPU 对照自检可用于后续验证 GPU 结果。 [profanity2](https://github.com/1inch/profanity2/tree/623adf9e6b9789820df5a4feadbffb9e1fb41a94) · [1miner 搜索文档](https://github.com/1inch/1miner/blob/cd6b6df5c038e5abf85f075a78c2ae21a44952a2/docs/modes/profanity.md) |
| Laravel EVM `2f510e4` 与 web3.php `716082d` | Laravel EVM 的钱包与网络职责分离可作为链上阶段参考。命名连接沿用框架数据库配置的 `default` 与 `connections` 组织方式。其充值监控和业务迁移属于产品层。web3.php 可作 JSON-RPC、ABI 和合约 API 的生态对照，运行时由 Alloy 提供。 [Laravel EVM](https://github.com/it-healer/laravel-evm/tree/2f510e4428a455987d846964ce08dd59420cc333) · [web3.php](https://github.com/web3p/web3.php/tree/716082dd45709e3950c9dddfd4e39d2fe1fb300b) |

当前仓库可复用 `openrust-pay` 的包发现、配置合并和发布方式，以及框架的 Artisan 定义、隐藏输入和数据库事务。旧版 `origin/v0.x` 的 `6d1a81924` 中，按 EVM、Web3、靓号和 secp256k1 相关路径检索，当前未找到可复用模块。 [现有支付扩展装配](../../../vendor/openrust-pay/src/lib.rs) · [扩展装配规范](../conventions.md#默认应用与扩展装配)

### 首版结构与使用方式

- 应用骨架沿用现有扩展的 Cargo 装配方式，通过默认关闭的 `web3` feature 启用可选依赖 `openrust-web3`。Web3 SDK 依赖由扩展包管理。应用显式启用后通过现有包发现加载 Provider，配置模板按需发布。应用需要靓号命令时单独启用 `evm-wallet-vanity`。工具依赖 Web3 包的签名能力。
- 包级 Provider 负责服务绑定、配置合并与发布、命令注册。配置沿用 `config/web3.rs`，发布标签沿用同类扩展的命名习惯，使用 `web3-config`。链上连接使用 `web3.connections`。靓号工具通过自己的 Provider 注册命令，并以 `evm-wallet-vanity-config` 发布配置。
- `evm:wallet:vanity` 沿用 Artisan 的“命名空间:动作”命名。命令负责解析选项、读取密码、调用搜索和输出状态。首版用一个命令完成试算、运行和恢复，内部服务各自处理规则匹配、搜索和 SQLite 持久化。钱包操作直接复用 Alloy 类型及 API，链上阶段按实际调用场景提供容器注入。
- 任务级单写者是恢复正确性的约束。框架的 `--isolated` 是调用方可选的命令隔离开关，任务存储需要自动保护同一任务的写入。每小时保存由搜索进程内部计时，命中及优雅退出触发立即保存。 [Laravel Artisan 命令隔离](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/artisan.md#isolatable-commands) · [当前命令定义](../../../vendor/openrust-framework/src/console/command.rs)

## 交付顺序

| 阶段 | 范围 | 验收 |
| --- | --- | --- |
| 1. 扩展与钱包基础 | 建立 `vendor/openrust-web3/`，沿用现有包发现与服务容器装配。复用 Alloy 的地址、签名与 Keystore 能力。通过可选依赖启用扩展。 | 对照默认构建与启用构建。默认构建的编译依赖图排除扩展及其专用 SDK 依赖，包发现、配置和命令列表均应体现扩展关闭。启用后验证包发现和按需发布配置。用已知向量核对地址推导和签名，验证 Keystore 导入导出。 |
| 2. 靓号命令 | 实现环境变量规则、开跑前试算、离线 CPU 并行搜索、命中保存、运行状态输出、按任务恢复及原始私钥 CSV 导出。 | 从 Artisan 入口验证命令注册、配置覆盖、定时与手动停止、异常恢复、加密保存、导出和离线运行。 |
| 3. EVM 链上 SDK | 按业务需求接入 Alloy RPC Provider，通过服务容器提供命名连接和多链配置，覆盖余额、交易及合约调用。 | 在本地 EVM 节点验证连接配置和链 ID、读取、签名发送与回执、合约调用。应用可在控制器、队列或命令中复用连接。 |

第 2 阶段复用第 1 阶段的本地钱包能力。新增的钱包生成和恢复路径全程离线运行。首版 CPU 版先测完整候选地址吞吐，GPU 和多机搜索按正式规则的实测预算另行评估。

## 规则和运行方式

- 配置通过 `EVM_WALLET_VANITY_PREFIX`、`EVM_WALLET_VANITY_SUFFIX` 和 `EVM_WALLET_VANITY_EXCLUDE` 设置。新建任务可通过命令行临时使用 `--prefix`、`--suffix`、`--exclude` 覆盖，三个约束同时满足才算命中。示例规则分别填 `888888`、`888888`、`4`。
- 开发调试及 Windows 分享包使用前缀 `8`、后缀 `88`、中间排除 `4`。分享包默认不限生成数量，自动续跑由上次任务的规则及数量与当前配置是否一致决定。要指定任务时可填写 `EVM_WALLET_VANITY_RESUME`。
- 对 `0x` 后的 40 位十六进制地址匹配，忽略字母大小写。首尾按至少指定长度匹配，空前缀或后缀表示对应一侧不限。禁用字符只作用于两段之间，示例规则的中间为 28 位。
- 启动时校验十六进制字符、前后缀合计长度和规则的可满足性。中间非空且 16 种字符全被排除时提示错误。试算模式显示最终规则、单次命中概率和平均尝试次数。按均匀模型，示例规则单次概率为 `16^-12 × (15/16)^28`，平均约需 `1.715 × 10^15` 次尝试。运行时间以实际吞吐估算。
- 可设置目标命中数和本次运行时长，省略数量上限时持续搜索并保存命中。显示任务 ID、累计搜索量、当前吞吐、已保存数量和最近一次成功保存断点的时间。达到时限时保存进度，之后可续跑。

## Artisan 命令契约

| 调用 | 行为 |
| --- | --- |
| `evm:wallet:vanity --estimate` | 校验并显示最终规则、命中概率和平均尝试数。无需密码，调用结束后无任务或钱包文件。 |
| `evm:wallet:vanity --count=1` | 创建离线任务，输出任务 ID，保存一个命中后结束。需要密码时加 `--password`。 |
| `evm:wallet:vanity --resume=<任务ID>` | 加载已有规则、目标数量和进度。已达到目标时报告已完成并成功返回。 |
| `evm:wallet:vanity --export=<任务ID> --output=<目录>` | 导出钱包地址和原始私钥为按任务 ID 命名的 CSV。带密码的任务使用 `--password` 解锁。 |

- 三个条件默认均为空，全部为空时匹配任意地址。排除项支持英文半角逗号分隔，例如 `4,7,a`。可用 `--prefix`、`--suffix`、`--exclude` 逐项覆盖环境变量，显式空值表示清除该项。
- `--count` 接受正整数，省略时不限。`--threads` 接受正整数，默认使用进程可用并行度。`--max-runtime` 默认无限时。`--checkpoint-interval` 默认 `1h`，时长选项接受带 `s`、`m` 或 `h` 单位的正整数。恢复时可指定线程数、时限和保存间隔，规则和目标数量以任务快照为准。
- 帮助说明各模式及其选项，冲突选项在请求密码或创建任务前报错。退出码 `0` 表示试算、导出、达到目标或成功限时暂停，`130` 表示收到 Ctrl+C 且断点已保存，其余失败以非零退出码和明确错误报告。进度和结果只展示任务 ID、公开地址、计数、吞吐、保存时间和路径。

## 断点、密钥和恢复

- 任务 SQLite 数据库放在应用的 `storage/app/evm-wallet-vanity/` 私有目录，在首次实际创建任务时初始化。恢复和导出按任务 ID 读取已有数据，任务不存在时返回错误。配置发布示例应按编译型配置约定说明 `config/mod.rs` 的模块和映射登记，以及重新构建和配置缓存更新。
- 每个任务保存规则快照、候选生成算法版本及各批次的进度。每批从操作系统的密码学随机源生成独立种子，加密保存后开始搜索，使该批候选可按编号重建。按批次记录连续完成的位置，支持乱序完成。同一任务由单个进程持有写入权，复用仓库已有的操作系统独占文件锁方式，持锁覆盖搜索及最后一次提交。崩溃后新进程应能重新取得锁。恢复时遇到不支持的算法版本或无法解锁的种子，报告错误并保留原进度。
- **默认每运行 1 小时自动保存断点**，允许用 `--checkpoint-interval` 调整。按 `Ctrl+C` 时写入最新进度及待保存结果后退出。强制退出或断电后，通过 `--resume <任务ID>` 从最近一次成功提交的位置恢复，重算各批次尚未提交的区间。续跑可调整线程数和断点间隔，修改规则时创建新任务。
- 命中时重新核对私钥派生的地址与匹配规则，立即使用 SQLite 单事务保存公开地址、对应的 Web3 Secret Storage V3 加密 Keystore 和进度。进度只推进到已检查且命中均已持久化的连续位置。以地址去重，由单写者在事务中检查剩余目标数量，避免并发命中超出目标。提交成功后才报告并计数。事务失败时暂停搜索，提示错误及最近成功保存的位置。
- 私钥和可重建候选私钥的种子均加密存储。交互式解锁使用隐藏输入，日志仅记录公开地址及运行状态。支持导出钱包地址和原始私钥 CSV。任务迁移使用一致的 SQLite 快照，解锁凭据单独保管。

## 验收条件

- 用 `0x88` 前缀实际跑通试算、生成和导出，用构造的规则与候选验证匹配分界、大小写和无中间位。核对 `list`、`help`、选项冲突、配置覆盖、规则快照和退出码。验证生成命令在无 RPC 配置和离线环境下可运行。
- 缩短测试断点间隔，验证定时保存、`Ctrl+C` 和时限退出。模拟批次乱序、命中提交前后强制终止、磁盘写入失败及重复进程。用固定种子验证候选顺序跨进程一致，覆盖错误密码、未知算法版本和崩溃后重新取得任务锁。恢复后核对已提交候选不重跑、未完成区间得到补跑、命中无漏存或重复，且可更改线程数。
- 用独立工具从导出的原始私钥推导并核对地址。验证任务备份可恢复，终端、日志和数据库中的搜索状态不暴露明文秘密。
- 在目标硬件上记录 CPU 吞吐、线程数和断点耗时。功能验收使用短规则，正式示例的搜索周期根据实测另行估算。功能验收后同步英文、简体中文和繁體中文 Web3 教程。
- 教程说明扩展默认关闭，覆盖应用根目录执行的 Cargo 启用示例（`cargo run --features evm-wallet-vanity -- artisan …`），以及发布构建（`cargo build --release --features evm-wallet-vanity`）和部署后直接执行二进制的示例（Windows 使用 `.\main.exe artisan …`，Unix 使用 `./main artisan …`）。说明目标机器如何在无需 Cargo 的情况下运行已启用扩展的制品。
- 教程给出派生应用长期启用 Web3 的示例。在应用分支的 `Cargo.toml` 现有 `[features]` 中添加 `default = ["web3"]`，若已有默认列表则追加 `"web3"`，并提交应用清单。验收该分支用普通 `cargo run`、`cargo test` 和 `cargo build --release` 启用扩展，同时核对上游默认构建仍关闭 Web3。
- 两种运行方式均验证 `0x88` 前缀规则的试算和生成，并给出发布配置、自定义规则、按任务 ID 恢复及导出原始私钥 CSV 的示例。链上能力交付后补充连接配置。教程命令以实际构建和执行结果为准。

## 参考依据

- EVM 地址派生和加密钱包格式沿用 Ethereum 已有约定。 [Ethereum 账户](https://ethereum.org/developers/docs/accounts/) · [Web3 Secret Storage V3](https://ethereum.org/developers/docs/data-structures-and-encoding/web3-secret-storage/)
- 采用 Alloy 的本地签名和 RPC 组件，命令交互参考 Foundry Cast。实施时在验收记录中登记实际采用的依赖版本。 [Alloy 本地签名](https://docs.rs/alloy-signer-local/latest/alloy_signer_local/) · [Alloy RPC Provider](https://docs.rs/alloy-provider/latest/alloy_provider/) · [Foundry 钱包命令](https://foundry-rs.github.io/foundry/cast/cmd/wallet/enum.WalletSubcommands.html)
- 命中结果与进度共用 SQLite 原子事务，崩溃恢复验收覆盖事务提交前后。 [SQLite 原子提交](https://www.sqlite.org/atomiccommit.html)
