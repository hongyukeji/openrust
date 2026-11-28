# Web3（扩展）

`openrust-web3` 提供 EVM 本地钱包、离线靓号搜索和链上连接。默认构建关闭扩展。需要长期使用的应用在现有 `[features]` 中增加下列配置，已有 `default` 列表时追加 `"web3"`。提交应用的 Cargo 清单后，普通构建和测试会自动启用扩展。

```toml
[features]
default = ["web3"]
```

## 启用和打包

在应用根目录试算、生成或构建发行版。部署时在应用目录运行发行版二进制，目标机器无需 Cargo。

```sh
cargo run --features web3 -- artisan wallet:vanity --rule=debug --estimate
cargo run --features web3 -- artisan wallet:vanity --rule=debug --count=1
cargo build --release --features web3
```

```powershell
.\main.exe artisan wallet:vanity --rule=debug --count=1
.\main.exe artisan wallet:vanity --resume=TASK_ID --threads=4
.\main.exe artisan wallet:vanity --export=TASK_ID --output=wallets
```

Unix 使用 `./main`。把 `TASK_ID` 替换为命令输出的任务 ID。打包时启用扩展的二进制会注册 `wallet:vanity`。

## 用 `.env` 设置规则

在应用根目录的 `.env` 中添加以下变量。省略某项或将其留空表示该项不限。前后缀填写十六进制字符，例如 `88`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE_MIDDLE=4
```

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

打包后的 Windows 二进制可运行 `./main.exe artisan wallet:vanity --estimate`。修改 `.env` 后，下一次命令会读取新规则，无需重新构建。启用配置缓存时，先运行 `artisan config:clear` 或重新执行 `artisan config:cache`。

`--rule=debug` 或 `--rule=lucky` 显式选择命名规则。`--prefix`、`--suffix` 和 `--exclude-middle` 可逐项覆盖所选规则。`--resume` 使用创建任务时保存的规则快照。

## 搜索、恢复和导出

`debug` 只匹配 `0x88` 开头，平均约 256 次尝试。内置 `lucky` 规则要求首尾各 6 个 `8`，中间不含 `4`，平均约需 1.715 × 10¹⁵ 次尝试。可用 `--prefix`、`--suffix` 和 `--exclude-middle` 覆盖命名规则，`--estimate` 只计算概率。

任务及加密结果保存在 `storage/app/web3/vanity.sqlite`。默认每小时保存断点，命中后立即保存。可用 `--checkpoint-interval=5m` 修改间隔，用 `--max-runtime=30m` 限制本次运行。Ctrl+C 保存断点后退出。强制中断后从最近一次成功提交的位置恢复，恢复需要原任务密码。该密码也用于解锁导出的 Web3 V3 Keystore。备份任务时使用一致的 SQLite 快照，并妥善保管密码。

## 配置和连接

```sh
cargo run --features web3 -- artisan vendor:publish --tag=web3-config
```

在 `config/mod.rs` 中添加 `mod web3;`，并在配置映射中加入 `("web3".to_owned(), web3::load(env)?),`。编辑 `config/web3.rs` 后重新构建，使用配置缓存的部署也要更新缓存。命名规则位于 `web3.vanity.rules`。

通过应用容器解析 `Web3Manager`。连接由 `web3.default` 和 `web3.connections` 配置，每条连接设定 HTTP(S) URL 和预期的 `chain_id`。连接时校验节点链 ID。

```rust
use openrust_web3::{Web3Manager, alloy::providers::Provider};

let web3 = app.make::<Web3Manager>().await?;
let chain = web3.connection(None).await?;
let height = chain.get_block_number().await?;
```

用 `wallet_connection(Some("local"), signer)` 获取带签名器的连接，然后使用 Alloy Provider 查询余额、发送交易或调用合约。可以用 `PrivateKeySigner::decrypt_keystore` 加载导出的钱包。离线靓号命令无需 RPC 连接。
