# Web3（扩展）

`openrust-web3` 提供 EVM 本地钱包和链上连接。默认构建关闭扩展。需要长期使用的应用在现有 `[features]` 中增加下列配置，已有 `default` 列表时追加 `"web3"`。提交应用的 Cargo 清单后，普通构建和测试会自动启用扩展。

```toml
[features]
default = ["web3"]
```

Web3 的错误提示跟随应用语言。

## 启用 Web3

```sh
cargo run --features web3 -- artisan list
```

## 工具

钱包靓号由独立的 `openrust-evm-wallet-vanity` 包提供，需要时启用 `evm-wallet-vanity`。

- [钱包靓号生成](evm-wallet-vanity.md)

## 配置和连接

启用 Web3 后，服务提供者会加载包内默认配置。需要自定义连接时，再发布 `config/web3.rs`。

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
