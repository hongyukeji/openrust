# 加密

## 简介

应用加密支持 AES-128 和 AES-256 的 CBC 与 GCM 模式，默认使用 AES-256-CBC。CBC 用 HMAC-SHA256 认证载荷，GCM 使用认证标签。

## 配置

在环境文件中设置 `APP_KEY`。Artisan 按应用配置的密码算法生成密钥，并替换所选环境文件中已有且未加引号的 `APP_KEY=` 赋值。生产环境替换非空密钥时需要确认或传入 `--force`。`--show` 会输出新密钥供安全转存，同时保留原文件。

```sh
./artisan key:generate
```

### 平滑轮换加密密钥

将旧密钥保留在以逗号分隔的 `APP_PREVIOUS_KEYS` 中。加密始终使用当前密钥，解密先尝试当前密钥，再按配置顺序尝试旧密钥。使用新配置重启应用进程，并将旧密钥保留到相关数据无需再解密为止。

```ini
APP_KEY=base64:<current-key>
APP_PREVIOUS_KEYS=base64:<previous-key>
```

## 使用加密器

在请求或命令作用域中使用 `Crypt` 门面。`decrypt_string` 返回字节，载荷无效或认证失败时返回错误。可用 `encrypt(value, true)` 和 `decrypt(payload, true)` 与 PHP 的序列化字节字符串互操作。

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

### 获取应用的加密器 {#application-encrypter}

创建应用后即可调用 `app.encrypter()?`，从初始配置读取密钥。随后使用相同环境设置启动会复用该配置。启动后，访问器解析 HTTP 请求和 Artisan 命令共用的加密器，并采用 Provider 设置的配置。Artisan 显式指定 `--env` 时会加载对应环境的配置。

此方法通过 `openrust::encryption::KeyError` 报告缺少密钥、Base64 编码无效、密钥长度错误、历史密钥无效、密码算法不受支持、配置读取或服务解析失败。`InvalidPreviousKey` 给出错误密钥在 `APP_PREVIOUS_KEYS` 中的位置，从 1 开始。`base64:` 密钥使用标准 Base64，并在需要时保留填充字符。

### 获取当前请求的加密器 {#request-encrypter}

在处理器或异常渲染器中，用 `request.encrypter()?` 借用当前请求所属应用注册的加密器。首次使用时解析应用的当前密钥和历史密钥。未经 HTTP 内核处理的独立请求没有应用加密器。请求范围内没有请求参数的消费者可以用 `openrust::support::facades::Request::encrypter()?` 获取共享句柄。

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

## 加密模型列 {#encrypting-model-columns}

使用文本列存储密文，允许 SQL `NULL` 的字段用 `Option` 包装。在模型中声明列，并在 `casts()` 中返回各列的 `encrypted_cast()`。`Encrypted<String>` 加密文本。列表、映射和派生了 `openrust::database::Json` 的结构体加密为 JSON。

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

向 `create!` 或 `update_filled` 传入明文。调用列的 `read` 可取得 `Encrypted<T>`，解引用即可读取明文。模型的 `to_array()` 和 JSON 投影省略这些列，包装类型的调试输出也会脱敏。模型查询选中了无法解密的列时，错误会指出该列。

### 使用新密钥重新加密列 {#re-encrypting-columns}

`uses_previous_key()` 可识别由 `APP_PREVIOUS_KEYS` 中的密钥解密的值。加载模型并重新赋同一明文即可轮换该列。使用当前密钥加密的列在同值赋值时复用原密文。可空的加密列可用 `is_null()` 筛选。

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

配置旧密钥时，应用的自定义 `Encrypter` 实现提供 `decrypt_string_with_key_status`，以便类型化列判断实际用于解密的密钥。
