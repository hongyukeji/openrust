# Web3（擴充）

`openrust-web3` 提供 EVM 本機錢包及鏈上連線。預設建置關閉擴充。長期需要 Web3 的應用可在現有的 `[features]` 加入下列設定，或將 `"web3"` 加到現有的 `default` 清單，再提交應用的 Cargo 清單。一般建置與測試會自動啟用擴充。

```toml
[features]
default = ["web3"]
```

Web3 的錯誤提示跟隨應用程式語言。

## 啟用 Web3

```sh
cargo run --features web3 -- artisan list
```

## 工具

錢包靚號由獨立的 `openrust-evm-wallet-vanity` 套件提供，需要時啟用 `evm-wallet-vanity`。

- [錢包靚號生成](evm-wallet-vanity.md)

## 設定與連線

啟用 Web3 後，服務提供者會載入套件內的預設設定。需要自訂連線時，再發佈 `config/web3.rs`。

```sh
cargo run --features web3 -- artisan vendor:publish --tag=web3-config
```

在 `config/mod.rs` 加入 `mod web3;`，並在設定映射加入 `("web3".to_owned(), web3::load(env)?),`。修改 `config/web3.rs` 後重新建置，使用設定快取的部署也須更新快取。

從應用容器取得 `Web3Manager`。使用 `web3.default` 與 `web3.connections` 設定連線，每條連線有 HTTP(S) URL 與預期的 `chain_id`。連線時會校驗節點的鏈 ID。

```rust
use openrust_web3::{Web3Manager, alloy::providers::Provider};

let web3 = app.make::<Web3Manager>().await?;
let chain = web3.connection(None).await?;
let height = chain.get_block_number().await?;
```

使用 `wallet_connection(Some("local"), signer)` 取得附帶簽署器的連線，再用 Alloy Provider 查詢餘額、傳送交易或呼叫合約。使用 `PrivateKeySigner::decrypt_keystore` 載入匯出的錢包。離線靚號命令無需 RPC。
