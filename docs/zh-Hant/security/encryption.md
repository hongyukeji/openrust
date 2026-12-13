# 加密

## 簡介

應用程式加密支援 AES-128 和 AES-256 的 CBC 與 GCM 模式，預設使用 AES-256-CBC。CBC 用 HMAC-SHA256 驗證承載資料，GCM 使用驗證標籤。

## 設定

在環境檔案中設定 `APP_KEY`。Artisan 依應用程式設定的密碼演算法產生金鑰，並取代所選環境檔案中既有且未加引號的 `APP_KEY=` 賦值。正式環境取代非空金鑰時需要確認或傳入 `--force`。`--show` 會輸出新金鑰供安全轉存，同時保留原檔。

```sh
./artisan key:generate
```

### 平滑輪替加密金鑰

將舊金鑰保留在以逗號分隔的 `APP_PREVIOUS_KEYS` 中。加密始終使用目前的金鑰，解密先嘗試目前的金鑰，再依設定順序嘗試舊金鑰。使用新設定重新啟動應用程式程序，並將舊金鑰保留到相關資料無須再解密為止。

```ini
APP_KEY=base64:<current-key>
APP_PREVIOUS_KEYS=base64:<previous-key>
```

## 使用加密器

在請求或命令作用域中使用 `Crypt` 門面。`decrypt_string` 傳回位元組，承載資料無效或驗證失敗時傳回錯誤。可用 `encrypt(value, true)` 和 `decrypt(payload, true)` 與 PHP 的序列化位元組字串互通。

```rust
use openrust::{
    encryption::{DecryptException, EncryptException},
    support::facades::Crypt,
};

pub fn encrypt_token(token: &str) -> Result<String, EncryptException> {
    Crypt::encrypt_string(token)
}

pub fn decrypt_token(payload: &str) -> Result<Vec<u8>, DecryptException> {
    Crypt::decrypt_string(payload)
}
```

### 取得應用程式的加密器 {#application-encrypter}

建立應用程式後即可呼叫 `app.encrypter()?`，從初始設定讀取金鑰。隨後以相同環境設定啟動時會重用這份設定。啟動後，存取方法解析 HTTP 請求與 Artisan 命令共用的加密器，並採用 Provider 設定的組態。Artisan 明確指定 `--env` 時會載入相應環境的設定。

此方法透過 `openrust::encryption::KeyError` 回報缺少金鑰、Base64 編碼無效、金鑰長度錯誤、舊金鑰無效、密碼演算法不受支援、設定讀取或服務解析失敗。`InvalidPreviousKey` 提供錯誤金鑰在 `APP_PREVIOUS_KEYS` 中的位置，從 1 開始。`base64:` 金鑰使用標準 Base64，並在需要時保留填補字元。

### 取得目前請求的加密器 {#request-encrypter}

在處理器或例外呈現器中，用 `request.encrypter()?` 借用目前請求所屬應用程式註冊的加密器。首次使用時解析應用程式目前的金鑰和歷史金鑰。未經 HTTP 核心處理的獨立請求沒有應用程式加密器。在請求範圍內沒有請求參數的使用者可以用 `openrust::support::facades::Request::encrypter()?` 取得共用控制代碼。

```rust
use openrust::http::{HttpError, Json, Request};

async fn seal(request: Request) -> Result<Json<String>, HttpError> {
    request
        .encrypter()?
        .encrypt_string(b"payload")
        .map(Json)
        .map_err(|source| HttpError::Internal {
            source: Box::new(source),
        })
}
```

## 加密模型欄位 {#encrypting-model-columns}

使用文字欄位儲存密文，允許 SQL `NULL` 的欄位以 `Option` 包裝。在模型中宣告欄位，並在 `casts()` 回傳各欄位的 `encrypted_cast()`。`Encrypted<String>` 加密文字。清單、映射和衍生了 `openrust::database::Json` 的結構體加密為 JSON。

```rust
use openrust::database::eloquent::{ModelMetadata, ModelState, casts::AttributeCast};
use openrust::encryption::Encrypted;
use openrust::model::{Column, Model};

struct Vault(ModelState);

impl Vault {
    const TOKEN: Column<Self, Encrypted<String>> = Column::new("token");
    const CODES: Column<Self, Option<Encrypted<Vec<String>>>> = Column::new("codes");
}

impl Model for Vault {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("vaults")
            .fillable(&["token", "codes"]);
        &META
    }

    fn from_state(state: ModelState) -> Self { Self(state) }
    fn state(&self) -> &ModelState { &self.0 }
    fn state_mut(&mut self) -> &mut ModelState { &mut self.0 }

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        const CASTS: &[(&str, AttributeCast)] = &[
            Vault::TOKEN.encrypted_cast(),
            Vault::CODES.encrypted_cast(),
        ];
        CASTS
    }
}
```

向 `create!` 或 `update_filled` 傳入明文。呼叫欄位的 `read` 可取得 `Encrypted<T>`，解參照即可讀取明文。模型的 `to_array()` 和 JSON 投影會略過這些欄位，包裝型別的除錯輸出也會遮蔽明文。模型查詢選到無法解密的欄位時，錯誤會指出該欄位。

### 使用新金鑰重新加密欄位 {#re-encrypting-columns}

`uses_previous_key()` 可識別由 `APP_PREVIOUS_KEYS` 中的金鑰解密的值。載入模型並重新指定同一明文即可輪替該欄位。使用目前金鑰加密的欄位在指定同值時沿用原密文。可空的加密欄位可用 `is_null()` 篩選。

```rust
use openrust::encryption::Encrypted;
use openrust::model::{Fill, Model, update_filled};

#[derive(Fill)]
#[fills(Vault)]
struct Rotate {
    token: String,
    codes: Option<Vec<String>>,
}

let mut vault = Vault::find_or_fail(2).await?;
let token = Vault::TOKEN.read(&vault)?;
if token.uses_previous_key() {
    let codes = Vault::CODES.read(&vault)?.map(Encrypted::into_inner);
    update_filled(&mut vault, Rotate { token: token.into_inner(), codes }).await?;
}
```

設定舊金鑰時，應用程式的自訂 `Encrypter` 實作提供 `decrypt_string_with_key_status`，讓型別化欄位判斷實際用於解密的金鑰。
