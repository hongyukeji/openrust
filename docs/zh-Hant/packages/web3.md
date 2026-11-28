# Web3（擴充）

`openrust-web3` 提供 EVM 本機錢包、離線靚號搜尋及鏈上連線。預設建置關閉擴充。長期需要 Web3 的應用可在現有的 `[features]` 加入下列設定，或將 `"web3"` 加到現有的 `default` 清單，再提交應用的 Cargo 清單。一般建置與測試會自動啟用擴充。

```toml
[features]
default = ["web3"]
```

## 啟用與打包

在應用根目錄試算、產生或建置發行版本。部署後在應用目錄執行打包好的二進位檔，目標電腦無需 Cargo。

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

Unix 使用 `./main`。將 `TASK_ID` 換成搜尋命令輸出的工作 ID。建置時啟用擴充的二進位檔會註冊 `wallet:vanity`。

## 用 `.env` 設定規則

在應用根目錄的 `.env` 加入以下變數。省略某項或留空表示該項不限。首尾填寫十六進位字元，例如 `88`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE_MIDDLE=4
```

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

打包後的 Windows 執行檔可使用 `./main.exe artisan wallet:vanity --estimate`。修改 `.env` 後，下次執行即讀取新規則，無需重新建置。啟用設定快取時，先執行 `artisan config:clear` 或重新執行 `artisan config:cache`。

`--rule=debug` 或 `--rule=lucky` 明確選用命名規則。`--prefix`、`--suffix` 與 `--exclude-middle` 可逐項覆寫已選規則。`--resume` 使用建立工作時儲存的規則快照。

## 搜尋、恢復與匯出

`debug` 只比對 `0x88` 開頭，平均嘗試 256 次。內建 `lucky` 要求首尾各 6 個 `8`，中間不含 `4`，平均約需 1.715 × 10¹⁵ 次嘗試。使用 `--prefix`、`--suffix` 與 `--exclude-middle` 覆寫命名規則，`--estimate` 只試算機率。

工作與加密結果儲存在 `storage/app/web3/vanity.sqlite`。預設每小時儲存中斷點，命中即儲存。用 `--checkpoint-interval=5m` 調整間隔，或用 `--max-runtime=30m` 限制本次執行時間。Ctrl+C 會先儲存中斷點。強制中斷後從最近成功提交的位置繼續，並使用原工作密碼解鎖。此密碼也用來解鎖匯出的 Web3 V3 Keystore。備份工作時請使用一致的 SQLite 快照並保管密碼。

## 設定與連線

```sh
cargo run --features web3 -- artisan vendor:publish --tag=web3-config
```

在 `config/mod.rs` 加入 `mod web3;`，並在設定映射加入 `("web3".to_owned(), web3::load(env)?),`。修改 `config/web3.rs` 後重新建置，使用設定快取的部署也須更新快取。命名規則位於 `web3.vanity.rules`。

從應用容器取得 `Web3Manager`。使用 `web3.default` 與 `web3.connections` 設定連線，每條連線有 HTTP(S) URL 與預期的 `chain_id`。連線時會校驗節點的鏈 ID。

```rust
use openrust_web3::{Web3Manager, alloy::providers::Provider};

let web3 = app.make::<Web3Manager>().await?;
let chain = web3.connection(None).await?;
let height = chain.get_block_number().await?;
```

使用 `wallet_connection(Some("local"), signer)` 取得附帶簽署器的連線，再用 Alloy Provider 查詢餘額、傳送交易或呼叫合約。使用 `PrivateKeySigner::decrypt_keystore` 載入匯出的錢包。離線靚號命令無需 RPC。
