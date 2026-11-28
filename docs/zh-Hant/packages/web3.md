# Web3（擴充）

`openrust-web3` 提供 EVM 本機錢包、離線靚號搜尋及鏈上連線。預設建置關閉擴充。長期需要 Web3 的應用可在現有的 `[features]` 加入下列設定，或將 `"web3"` 加到現有的 `default` 清單，再提交應用的 Cargo 清單。一般建置與測試會自動啟用擴充。

```toml
[features]
default = ["web3"]
```

## 啟用與打包

在應用根目錄試算、產生或建置發行版本。部署後在應用目錄執行打包好的二進位檔，目標電腦無需 Cargo。

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

省略 `--count` 時，程式會持續搜尋並儲存命中結果。指定 `--count=1` 時，儲存一個後結束。續跑沿用建立工作時的數量設定。

```powershell
.\main.exe artisan wallet:vanity --count=1
.\main.exe artisan wallet:vanity --resume=TASK_ID --threads=4
.\main.exe artisan wallet:vanity --export=TASK_ID --output=wallets
```

Unix 使用 `./main`。將 `TASK_ID` 換成搜尋命令輸出的工作 ID。建置時啟用擴充的二進位檔會註冊 `wallet:vanity`。

## 按作業系統打包

在與部署目標相同的作業系統和 CPU 架構上建置，或在相應的建置機上執行。`standalone` 讓執行檔從自身所在目錄讀取 `.env` 和執行資源，`web3` 啟用錢包命令。

| 作業系統 | Intel／AMD 64 位元 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

明確指定目標時，將下列命令中的目標換成表中的對應值。產物位於 `target/<目標>/release/`。省略 `--target` 時依建置機的預設目標編譯，產物位於 `target/release/`。

```sh
cargo +1.95.0 build --locked --release --features standalone,web3 --bin main --target x86_64-pc-windows-msvc
```

建立乾淨的 `web3-package/`，放入 `main.exe`（Windows）或 `main`（Linux、macOS）。保留應用所需的 `resources/views/` 與 `public/` 相對路徑，並附上 `.env.example` 和授權條款。實際 `.env`、錢包資料庫與匯出的 Keystore 由部署者分別設定和保管。

Windows 在 PowerShell 打包為 ZIP。Linux 和 macOS 使用 `tar.gz`。

```powershell
Compress-Archive -Path web3-package -DestinationPath web3-windows-x86_64.zip
```

```sh
tar -czf web3-linux-x86_64.tar.gz web3-package
```

在目標系統解壓縮，在執行檔旁建立 `.env`，再用下列命令驗證擴充。Linux 和 macOS 使用 `./main`。原生建置工具與執行期相依需求請見[部署指南](../getting-started/deployment.md)。

```powershell
.\main.exe artisan wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

## 靚號 Mini 版

只需離線靚號時，可建置 `vanity-mini`。它與 Artisan 命令共用比對、中斷點和加密邏輯。將 `.env` 放在執行檔旁。預設資料庫位於同目錄下的 `storage/app/web3/vanity.sqlite`，儲存加密私鑰和工作中斷點。若要繼續既有工作，可透過 `APP_STORAGE_PATH` 指向其儲存目錄。

```sh
cargo +1.95.0 build --locked --release -p openrust-web3 --bin vanity-mini --no-default-features --features mini
```

解壓縮 Windows 套件後，在程式所在目錄執行。第一次產生時輸入並確認工作密碼。以下試算與產生命令會比對以 `0x88` 開頭的地址。

```powershell
.\vanity-mini.exe --prefix=88 --estimate
.\vanity-mini.exe --prefix=88 --count=1
.\vanity-mini.exe --resume=TASK_ID
.\vanity-mini.exe --export=TASK_ID --output=wallets
```

持續搜尋時省略 `--count`，可按 Ctrl+C 儲存中斷點後結束。將 `TASK_ID` 換成搜尋輸出的工作 ID，繼續時輸入原工作密碼。匯出後，`wallets/` 會有依地址命名的加密 JSON 檔案，使用相同密碼解鎖。

本次 Windows x64 發行建置中，Mini 版執行檔為 5.06 MiB，ZIP 為 2.47 MiB。完整版執行檔為 85.50 MiB，ZIP 為 29.85 MiB。

Windows ZIP 可包含 `vanity-mini.exe`、授權條款和 `.env` 設定範例。Unix 使用 `./vanity-mini`。

## 用 `.env` 設定規則

在應用根目錄的 `.env` 加入以下變數。省略某項或留空表示該項不限。首尾填寫十六進位字元，例如 `88`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

打包後的 Windows 執行檔可使用 `./main.exe artisan wallet:vanity --estimate`。修改 `.env` 後，下次執行即讀取新規則，無需重新建置。啟用設定快取時，先執行 `artisan config:clear` 或重新執行 `artisan config:cache`。

`--prefix`、`--suffix` 與 `--exclude` 可逐項覆寫 `.env` 的值。`--resume` 使用建立工作時儲存的規則快照。

## 搜尋、恢復與匯出

快速測試時，在 `.env` 設定 `WEB3_VANITY_PREFIX=88`，並將後綴與禁用字元留空。

工作與加密結果儲存在 `storage/app/web3/vanity.sqlite`。預設每小時儲存中斷點，命中即儲存。用 `--checkpoint-interval=5m` 調整間隔，或用 `--max-runtime=30m` 限制本次執行時間。Ctrl+C 會先儲存中斷點。強制中斷後從最近成功提交的位置繼續，並使用原工作密碼解鎖。此密碼也用來解鎖匯出的 Web3 V3 Keystore。備份工作時請使用一致的 SQLite 快照並保管密碼。

## 設定與連線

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
