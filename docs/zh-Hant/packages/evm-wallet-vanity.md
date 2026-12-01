# 錢包靚號生成

離線搜尋自訂 EVM 地址。每個命中地址對應一把獨立私鑰，使用該私鑰還原錢包。 [Web3](web3.md)

在應用程式中使用時啟用 `evm-wallet-vanity`。

獨立工具使用框架的純主控台啟動模式，共用應用程式設定、命令處理及本地化服務。啟動時載入主控台所需的基礎服務與錢包工具的 Provider。

獨立工具預設跟隨系統語言。需要指定語言時，在 `.env` 中設定 `APP_LOCALE`。沒有對應語言資源時使用簡體中文。

## Windows 按兩下啟動

1. 在檔案總管中以滑鼠右鍵點選 Windows x64 ZIP，選擇「全部解壓縮」，開啟解壓縮後的資料夾。
2. 按兩下 `evm-wallet-vanity.exe`，程式會持續搜尋以 `0x8` 開頭、以 `88` 結尾且中間沒有 `4` 的地址。想停止時按 Ctrl+C，程式會儲存斷點並匯出已有結果。匯出完成後按 Enter 關閉視窗。
3. 開啟視窗所提示的 CSV，檔案位於同目錄的 `wallets` 資料夾。用記事本複製 `private_key` 欄中帶有 `0x` 的完整私鑰，在錢包中選擇「匯入私鑰」，再核對 `address` 欄。請妥善保管 CSV。

### 修改規則

用記事本編輯 EXE 旁的 `.env`，儲存為 UTF-8，再啟動程式。若規則未生效，請檢查檔案是否誤存為 `.env.txt`。下方是分享包的測試設定。

```dotenv
EVM_WALLET_VANITY_PREFIX=8
EVM_WALLET_VANITY_SUFFIX=88
EVM_WALLET_VANITY_EXCLUDE=4
EVM_WALLET_VANITY_COUNT=
EVM_WALLET_VANITY_RESUME=
```

前綴、後綴和排除項目都可留空。排除多個字元時使用半形逗號，例如 `4,7,a`。產生數量由 `EVM_WALLET_VANITY_COUNT` 控制，留空表示持續搜尋。

### 暫停後繼續

- 按 **Ctrl+C** 儲存斷點並匯出已有結果。程式預設也會每小時儲存一次斷點。
- 將 `EVM_WALLET_VANITY_RESUME` 留空，規則和產生數量相同時即可按兩下繼續。更改設定，或上一批已完成並匯出，再按兩下會開始新工作。
- 只有要繼續指定工作時，才將視窗中的工作 ID 填入 `EVM_WALLET_VANITY_RESUME`。程式會使用該工作原有的規則和數量。

按兩下啟動時，工具離線執行，工作使用空密碼。工具只產生地址及私鑰。

## 命令列快速上手

### 解壓縮並開啟終端機

解壓縮獨立版，在 `evm-wallet-vanity.exe` 所在目錄開啟 PowerShell。Linux 和 macOS 使用 `./evm-wallet-vanity`。

### 試算並產生一個錢包

執行下列兩條命令。第一條試算同一測試規則的命中機率，第二條產生一個錢包後自動結束。

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --estimate
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --count=1
```

### 匯出地址和私鑰

記下輸出的 `任务 ID`。`已保存` 後方是錢包地址。將下列命令的 `TASK_ID` 換成實際工作 ID。

```powershell
.\evm-wallet-vanity.exe --export=TASK_ID --output=wallets
```

用記事本開啟目前目錄下的 `wallets/TASK_ID.csv`。`address` 欄是公開地址，`private_key` 欄是帶 `0x` 的 64 位十六進位私鑰字串。在錢包中選擇「匯入私鑰」，貼上完整字串，再核對顯示的地址。此工具不會產生助記詞。CSV 含明文私鑰，請私下保管。

## 比對規則

規則套用於 `0x` 後的 40 個十六進位字元，英文字母大小寫等價。把 `.env` 放在獨立程式旁，或放在框架應用根目錄。以下設定要求首尾各 6 個 `8`，中間不含 `4`。

```dotenv
EVM_WALLET_VANITY_PREFIX=888888
EVM_WALLET_VANITY_SUFFIX=888888
EVM_WALLET_VANITY_EXCLUDE=4
```

| 命令列 | 環境變數 | 用途 |
| --- | --- | --- |
| `--prefix` | `EVM_WALLET_VANITY_PREFIX` | 地址開頭的固定字元，如 `88`。 |
| `--suffix` | `EVM_WALLET_VANITY_SUFFIX` | 地址結尾的固定字元，如 `88`。 |
| `--exclude` | `EVM_WALLET_VANITY_EXCLUDE` | 中間禁用的字元，可用半形逗號分隔多個值，如 `4,7,a`。 |

三項預設皆為空。省略命令列選項時沿用設定值，明確傳入 `--suffix=` 可清除後綴。優先順序由高至低為命令列、處理程序環境變數、`.env`。三項皆空時，每個地址都算命中。

首尾各 6 個 `8` 且中間不含 `4` 時，平均約需 1.715 × 10¹⁵ 個候選。試算只顯示機率，無需開始搜尋。

### 發佈應用程式設定

在框架應用程式中，靚號套件會載入套件內的預設設定。比對規則可直接透過 `.env` 設定。需要維護應用程式自己的 Rust 設定時，再發佈 `config/evm_wallet_vanity.rs`。

```sh
cargo run --features evm-wallet-vanity -- artisan vendor:publish --tag=evm-wallet-vanity-config
```

在 `config/mod.rs` 加入 `mod evm_wallet_vanity;`，並在設定映射加入 `("evm_wallet_vanity".to_owned(), evm_wallet_vanity::load(env)?),`。修改後重新建置應用程式，並更新已啟用的設定快取。

## 持續搜尋及中斷後繼續

省略 `--count` 會持續搜尋。以下命令將本次執行限制在約 30 分鐘。也可按 Ctrl+C 儲存中斷點後結束。

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --max-runtime=30m
.\evm-wallet-vanity.exe --resume=TASK_ID --threads=4 --max-runtime=30m
```

預設每小時儲存中斷點，命中即儲存。強制結束後從最近成功提交的位置繼續。繼續時沿用原規則與命中數量上限，執行緒數、時間上限和儲存間隔可以調整。

## 密碼與檔案位置

預設使用空密碼，產生、繼續與匯出均無需輸入。建立有密碼的工作時加上 `--password`，依提示輸入兩次。繼續或匯出這類工作時加上 `--password` 並輸入原密碼。

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --count=1 --password
.\evm-wallet-vanity.exe --export=TASK_ID --output=wallets --password
```

獨立版預設將加密私鑰與中斷點儲存於執行檔旁的 `storage/app/evm-wallet-vanity/vanity.sqlite`。框架版使用應用的 `storage/app/evm-wallet-vanity/vanity.sqlite`。`APP_STORAGE_PATH` 可指定儲存根目錄，搬移工作時請保留資料庫、工作 ID 和原密碼。匯出位置由 `--output` 指定。 空密碼工作的資料庫也可用空密碼匯出，請與 CSV 一起妥善保管。

## 常見問題

- **CSV 中的值顯示不完整。** 使用記事本查看，或在 Excel 選取兩欄後按兩下欄標題右側邊界，讓 Excel 依內容調整欄寬。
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
cargo +1.95.0 build --locked --profile evm-wallet-vanity-release -p openrust-evm-wallet-vanity --bin evm-wallet-vanity --no-default-features --features standalone
cargo +1.95.0 build --locked --release -p openrust --bin main --features standalone,evm-wallet-vanity
cargo run --features evm-wallet-vanity -- artisan evm:wallet:vanity --prefix=8 --suffix=88 --exclude=4 --estimate
```

| 作業系統 | x86_64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

獨立工具使用以縮小體積為目的的 `evm-wallet-vanity-release` 建置設定，產物位於 `target/evm-wallet-vanity-release/`。指定 `--target` 時位於 `target/<目標>/evm-wallet-vanity-release/`。完整應用程式的產物位於 `target/release/`。獨立套件包含程式、授權條款和 `.env.example`。完整應用套件也需保留用到的 `resources/views/` 和 `public/` 路徑。部署後在執行檔旁設定 `.env`。

```powershell
.\main.exe artisan evm:wallet:vanity --prefix=8 --suffix=88 --exclude=4 --count=1
.\main.exe artisan evm:wallet:vanity --export=TASK_ID --output=wallets
```

### 封裝 Windows x64 分享版

在 Windows x64 上，從專案根目錄執行下列命令。發行建置會靜態連結 C 執行階段程式庫。

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo +1.95.0 build --locked --profile evm-wallet-vanity-release --target x86_64-pc-windows-msvc -p openrust-evm-wallet-vanity --bin evm-wallet-vanity --no-default-features --features standalone
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS

$package = 'target/tmp/evm-wallet-vanity-windows-x64'
New-Item -ItemType Directory -Path $package
Copy-Item target/x86_64-pc-windows-msvc/evm-wallet-vanity-release/evm-wallet-vanity.exe, LICENSE -Destination $package
```

將上方的範例設定儲存為封裝目錄中的 `.env`，再將「Windows 按兩下啟動」的三個步驟儲存到同目錄的 `README.txt`。封裝目錄只放 EXE、範例設定、說明及授權條款。測試產生的 `wallets/` 和 `storage/` 含有錢包資料，請留在本機。

```powershell
$files = 'evm-wallet-vanity.exe', '.env', 'README.txt', 'LICENSE' |
    ForEach-Object { Join-Path $package $_ }
$dist = 'dist/evm-wallet-vanity/windows-x64'
New-Item -ItemType Directory -Path $dist -Force | Out-Null
Compress-Archive -LiteralPath $files -DestinationPath (Join-Path $dist 'evm-wallet-vanity-windows-x64.zip')
```

分享前將 ZIP 解壓縮到另一個目錄，按兩下 EXE 確認預設規則可產生錢包並自動匯出 CSV。再編輯 `.env` 更改一條規則，按兩下確認新規則生效。已實測的 Windows x64 分享包約 18.3 MiB。套件內程式未經數位簽署，使用 Microsoft Visual C++ 執行階段程式庫。

### 封裝 Linux 和 macOS 版本

在專案根目錄執行下列命令。封裝完整應用時換成 `main`，並加入應用所需的資源。

將 `platform` 設為目前建置的平台，例如 `linux-x64`、`linux-arm64`、`macos-x64` 或 `macos-arm64`。

```sh
platform=linux-x64
dist="dist/evm-wallet-vanity/$platform"
mkdir -p "$dist"
tar -czf "$dist/evm-wallet-vanity-$platform.tar.gz" \
    -C target/evm-wallet-vanity-release evm-wallet-vanity -C ../.. LICENSE .env.example
```

相依需求與部署約定請見 [部署指南](../getting-started/deployment.md) 與 [Web3 擴充啟用說明](web3.md)。
