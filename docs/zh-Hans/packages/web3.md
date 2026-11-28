# Web3（扩展）

`openrust-web3` 提供 EVM 本地钱包、离线靓号搜索和链上连接。默认构建关闭扩展。需要长期使用的应用在现有 `[features]` 中增加下列配置，已有 `default` 列表时追加 `"web3"`。提交应用的 Cargo 清单后，普通构建和测试会自动启用扩展。

```toml
[features]
default = ["web3"]
```

## 启用和打包

在应用根目录试算、生成或构建发行版。部署时在应用目录运行发行版二进制，目标机器无需 Cargo。

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

省略 `--count` 时，程序会持续搜索并保存命中。指定 `--count=1` 时，保存一个后退出。续跑沿用任务创建时的数量设置。

```powershell
.\main.exe artisan wallet:vanity --count=1
.\main.exe artisan wallet:vanity --resume=TASK_ID --threads=4
.\main.exe artisan wallet:vanity --export=TASK_ID --output=wallets
```

Unix 使用 `./main`。把 `TASK_ID` 替换为命令输出的任务 ID。打包时启用扩展的二进制会注册 `wallet:vanity`。

## 按操作系统打包

在与部署目标相同的操作系统和 CPU 架构上构建，或在相应的构建机上执行。`standalone` 让二进制从自身所在目录读取 `.env` 和运行资源，`web3` 启用钱包命令。

| 操作系统 | Intel／AMD 64 位 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

显式指定目标时，将下列命令中的目标替换为表中对应的值。产物位于 `target/<目标>/release/`。省略 `--target` 时按构建机的默认目标编译，产物位于 `target/release/`。

```sh
cargo +1.95.0 build --locked --release --features standalone,web3 --bin main --target x86_64-pc-windows-msvc
```

建立一个干净的 `web3-package/`，放入 `main.exe`（Windows）或 `main`（Linux、macOS），保留应用所需的 `resources/views/` 和 `public/` 相对路径，并带上 `.env.example` 和许可证。实际 `.env`、钱包数据库和导出的 Keystore 由部署者分别配置和保管。

Windows 在 PowerShell 中打 ZIP。Linux 和 macOS 使用 `tar.gz`。

```powershell
Compress-Archive -Path web3-package -DestinationPath web3-windows-x86_64.zip
```

```sh
tar -czf web3-linux-x86_64.tar.gz web3-package
```

在目标系统解包，在二进制旁创建 `.env`，用下面的命令验证扩展。Linux 和 macOS 使用 `./main`。原生构建工具要求和运行时依赖见[部署指南](../getting-started/deployment.md)。

```powershell
.\main.exe artisan wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

## 靓号 Mini 版

仅需离线靓号时，可构建 `vanity-mini`。它和 Artisan 命令共用匹配、断点和加密逻辑。将 `.env` 放在可执行文件旁。默认数据库位于同目录下的 `storage/app/web3/vanity.sqlite`，存放加密私钥和任务断点。若要续跑已有任务，可通过 `APP_STORAGE_PATH` 指向其存储目录。

```sh
cargo +1.95.0 build --locked --release -p openrust-web3 --bin vanity-mini --no-default-features --features mini
```

解压 Windows 包后，在程序所在目录运行。第一次生成时输入并确认任务密码。下面的试算和生成命令匹配 `0x88` 开头的地址。

```powershell
.\vanity-mini.exe --prefix=88 --estimate
.\vanity-mini.exe --prefix=88 --count=1
.\vanity-mini.exe --resume=TASK_ID
.\vanity-mini.exe --export=TASK_ID --output=wallets
```

持续搜索时省略 `--count`，可用 Ctrl+C 保存断点后退出。把 `TASK_ID` 换成搜索输出的任务 ID，续跑时输入原任务密码。导出后，`wallets/` 里会有按地址命名的加密 JSON 文件，用同一密码解锁。

本次 Windows x64 发布构建中，Mini 版二进制为 5.06 MiB，ZIP 为 2.47 MiB。完整版二进制为 85.50 MiB，ZIP 为 29.85 MiB。

Windows ZIP 可放入 `vanity-mini.exe`、许可证和 `.env` 配置示例。Unix 使用 `./vanity-mini`。

## 用 `.env` 设置规则

在应用根目录的 `.env` 中添加以下变量。省略某项或将其留空表示该项不限。前后缀填写十六进制字符，例如 `88`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

打包后的 Windows 二进制可运行 `./main.exe artisan wallet:vanity --estimate`。修改 `.env` 后，下一次命令会读取新规则，无需重新构建。启用配置缓存时，先运行 `artisan config:clear` 或重新执行 `artisan config:cache`。

`--prefix`、`--suffix` 和 `--exclude` 可逐项覆盖 `.env` 的值。`--resume` 使用创建任务时保存的规则快照。

## 搜索、恢复和导出

快速调试时，在 `.env` 中设置 `WEB3_VANITY_PREFIX=88`，并将后缀和禁用字符留空。

任务及加密结果保存在 `storage/app/web3/vanity.sqlite`。默认每小时保存断点，命中后立即保存。可用 `--checkpoint-interval=5m` 修改间隔，用 `--max-runtime=30m` 限制本次运行。Ctrl+C 保存断点后退出。强制中断后从最近一次成功提交的位置恢复，恢复需要原任务密码。该密码也用于解锁导出的 Web3 V3 Keystore。备份任务时使用一致的 SQLite 快照，并妥善保管密码。

## 配置和连接

```sh
cargo run --features web3 -- artisan vendor:publish --tag=web3-config
```

在 `config/mod.rs` 中添加 `mod web3;`，并在配置映射中加入 `("web3".to_owned(), web3::load(env)?),`。编辑 `config/web3.rs` 后重新构建，使用配置缓存的部署也要更新缓存。

通过应用容器解析 `Web3Manager`。连接由 `web3.default` 和 `web3.connections` 配置，每条连接设定 HTTP(S) URL 和预期的 `chain_id`。连接时校验节点链 ID。

```rust
use openrust_web3::{Web3Manager, alloy::providers::Provider};

let web3 = app.make::<Web3Manager>().await?;
let chain = web3.connection(None).await?;
let height = chain.get_block_number().await?;
```

用 `wallet_connection(Some("local"), signer)` 获取带签名器的连接，然后使用 Alloy Provider 查询余额、发送交易或调用合约。可以用 `PrivateKeySigner::decrypt_keystore` 加载导出的钱包。离线靓号命令无需 RPC 连接。
