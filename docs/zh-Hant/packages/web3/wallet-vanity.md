# 錢包靚號生成

離線搜尋自訂 EVM 地址。每個命中地址對應一把獨立私鑰，使用該私鑰還原錢包。工作 ID 用於繼續搜尋和匯出。 [Web3](../web3.md)

## Windows 按兩下啟動

將獨立工具與 `.env` 放在同一個解壓縮後的資料夾，用記事本編輯 `.env`，再按兩下 `web3-wallet-vanity.exe`。分享包預設前綴 `88`，產生一個錢包後自動匯出至同目錄的 `wallets/TASK_ID.csv`，按 Enter 關閉視窗。

在 `.env` 中用 `WEB3_VANITY_COUNT` 設定產生數量，留空會持續搜尋。按 Ctrl+C 儲存斷點並匯出已命中的結果。若要繼續，將視窗顯示的工作 ID 填入 `WEB3_VANITY_RESUME` 後再次按兩下。繼續執行會沿用原工作的規則與數量上限，清空該值會開始新工作。

## 快速上手

### 解壓縮並開啟終端機

解壓縮獨立版，在 `web3-wallet-vanity.exe` 所在目錄開啟 PowerShell。Linux 和 macOS 使用 `./web3-wallet-vanity`。

### 試算並產生一個錢包

執行下列兩條命令。第一條試算以 `0x88` 開頭的命中機率，第二條產生一個錢包後自動結束。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --suffix= --exclude= --estimate
.\web3-wallet-vanity.exe --prefix=88 --suffix= --exclude= --count=1
```

### 匯出地址和私鑰

記下輸出的 `任务 ID`。`已保存` 後方是錢包地址。將下列命令的 `TASK_ID` 換成實際工作 ID。

```powershell
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets
```

用記事本開啟目前目錄下的 `wallets/TASK_ID.csv`。`address` 欄是公開地址，`private_key` 欄是帶 `0x` 的 64 位十六進位私鑰字串。在錢包中選擇「匯入私鑰」，貼上完整字串，再核對顯示的地址。此工具不會產生助記詞。CSV 含明文私鑰，請私下保管。

## 比對規則

規則套用於 `0x` 後的 40 個十六進位字元，英文字母大小寫等價。把 `.env` 放在獨立程式旁，或放在框架應用根目錄。以下設定要求首尾各 6 個 `8`，中間不含 `4`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

| 命令列 | 環境變數 | 用途 |
| --- | --- | --- |
| `--prefix` | `WEB3_VANITY_PREFIX` | 地址開頭的固定字元，如 `88`。 |
| `--suffix` | `WEB3_VANITY_SUFFIX` | 地址結尾的固定字元，如 `88`。 |
| `--exclude` | `WEB3_VANITY_EXCLUDE` | 中間禁用的字元，可用半形逗號分隔多個值，如 `4,7,a`。 |

三項預設皆為空。省略命令列選項時沿用設定值，明確傳入 `--suffix=` 可清除後綴。優先順序由高至低為命令列、處理程序環境變數、`.env`。三項皆空時，每個地址都算命中。

首尾各 6 個 `8` 且中間不含 `4` 時，平均約需 1.715 × 10¹⁵ 個候選。試算只顯示機率，無需開始搜尋。

## 持續搜尋及中斷後繼續

省略 `--count` 會持續搜尋。以下命令將本次執行限制在約 30 分鐘。也可按 Ctrl+C 儲存中斷點後結束。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --max-runtime=30m
.\web3-wallet-vanity.exe --resume=TASK_ID --threads=4 --max-runtime=30m
```

預設每小時儲存中斷點，命中即儲存。強制結束後從最近成功提交的位置繼續。繼續時沿用原規則與命中數量上限，執行緒數、時間上限和儲存間隔可以調整。

## 密碼與檔案位置

預設使用空密碼，產生、繼續與匯出均無需輸入。建立有密碼的工作時加上 `--password`，依提示輸入兩次。繼續或匯出這類工作時加上 `--password` 並輸入原密碼。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --count=1 --password
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets --password
```

獨立版預設將加密私鑰與中斷點儲存於執行檔旁的 `storage/app/web3/vanity.sqlite`。框架版使用應用的 `storage/app/web3/vanity.sqlite`。`APP_STORAGE_PATH` 可指定儲存根目錄，搬移工作時請保留資料庫、工作 ID 和原密碼。匯出位置由 `--output` 指定。 空密碼工作的資料庫也可用空密碼匯出，請與 CSV 一起妥善保管。

## 常見問題

- **試算結果與預期不同。** 檢查處理程序環境變數是否覆蓋 `.env`。應用啟用設定快取時，執行 `artisan config:clear` 或重新產生快取。
- **匯出時提示工作正在執行。** 等搜尋結束，或按 Ctrl+C 儲存後再匯出。重複匯出會用目前結果更新該工作的 CSV。
- **繼續時提示找不到工作。** 核對工作 ID 和 `APP_STORAGE_PATH`。複製程式到新目錄後，指定原儲存目錄或搬移資料庫。
- **忘記工作密碼。** 若已匯出 CSV，可直接用其中的私鑰匯入錢包。

## 命令選項速查

| 選項 | 作用 |
| --- | --- |
| `--estimate` | 僅校驗規則並試算命中機率。 |
| `--count=N` | 儲存 N 個命中後停止。N 須為正整數，預設不限。 |
| `--resume=TASK_ID` | 繼續指定工作。 |
| `--export=TASK_ID` | 匯出指定工作的 CSV。 |
| `--output=wallets` | 匯出目錄，與 `--export` 一起使用。 |
| `--password` | 隱藏輸入工作密碼。 |
| `--threads=N` | 搜尋執行緒數，預設使用可用並行度。 |
| `--max-runtime=30m` | 限制本次執行時間，例如 `30m`。 |
| `--checkpoint-interval=1h` | 自動儲存間隔，預設 `1h`。時間單位為 `s`、`m` 或 `h`。 |

## 從原始碼執行和打包

在與部署目標相同的系統及 CPU 架構上建置最直接。以下命令分別建置獨立工具和啟用 Web3 的完整應用。

```sh
cargo +1.95.0 build --locked --release -p openrust-web3 --bin web3-wallet-vanity --no-default-features --features mini
cargo +1.95.0 build --locked --release -p openrust --bin main --features standalone,web3
cargo run --features web3 -- artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

| 作業系統 | x86_64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

預設產物在 `target/release/`。指定 `--target` 時則在 `target/<目標>/release/`。獨立套件包含程式、授權條款和 `.env.example`。完整應用套件也需保留用到的 `resources/views/` 和 `public/` 路徑。部署後在執行檔旁設定 `.env`。

```powershell
.\main.exe artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --count=1
.\main.exe artisan web3:wallet:vanity --export=TASK_ID --output=wallets
```

請在專案根目錄執行下列命令。封裝完整應用時，將封裝命令中的檔名換成 `main.exe` 或 `main`，並加入應用所需的資源。

```powershell
Compress-Archive -Path target/release/web3-wallet-vanity.exe, LICENSE, .env.example -DestinationPath web3-wallet-vanity-windows.zip
```

```sh
tar -czf web3-wallet-vanity.tar.gz -C target/release web3-wallet-vanity -C ../.. LICENSE .env.example
```

相依需求與部署約定請見 [部署指南](../../getting-started/deployment.md) 與 [Web3 擴充啟用說明](../web3.md)。
