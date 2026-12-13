# Encryption

## Introduction

The application encrypter supports AES-128 and AES-256 with CBC or GCM. The default cipher is AES-256-CBC. CBC authenticates the payload with HMAC-SHA256. GCM uses its authentication tag.

## Configuration

Set `APP_KEY` in the environment file. Generate a key from the application’s configured cipher with Artisan. The command replaces the existing unquoted `APP_KEY=` assignment in the selected file. In production, replacing a nonempty key requires confirmation or `--force`. The `--show` option prints a new key for secure transfer without changing the file.

```sh
./artisan key:generate
```

### Gracefully Rotating Encryption Keys

Keep the previous keys in the comma-separated `APP_PREVIOUS_KEYS` value. Encryptions always use the current key. Decryption checks the current key followed by the previous keys in their configured order. Restart application processes with the new configuration, and retain a previous key for as long as the application must decrypt data written with it.

```ini
APP_KEY=base64:<current-key>
APP_PREVIOUS_KEYS=base64:<previous-key>
```

## Using the Encrypter

Use the `Crypt` facade within a request or command. `decrypt_string` returns bytes and reports invalid or unauthenticated payloads as errors. Use `encrypt(value, true)` and `decrypt(payload, true)` for interoperability with PHP’s serialized byte strings.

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

### The application's encrypter {#application-encrypter}

Use `app.encrypter()?` after creating the application to read the keys from its initial configuration. A subsequent boot with the same environment selection reuses that configuration. After boot, the accessor resolves the encrypter shared by HTTP requests and Artisan commands, including any configuration set by a provider. Artisan's explicit `--env` selection loads its own configuration.

The accessor returns `openrust::encryption::KeyError` for missing keys, invalid Base64, incorrect key lengths, invalid previous keys, unsupported ciphers, and configuration or service resolution failures. `InvalidPreviousKey` gives the key's position in `APP_PREVIOUS_KEYS`, counted from 1. `base64:` keys must use standard Base64 with padding where required.

### The current request's encrypter {#request-encrypter}

Use `request.encrypter()?` in a handler or exception renderer to borrow the encrypter registered by that request's application. It reads the application's current and previous keys when first used. A standalone request that has never entered the HTTP kernel has no application encrypter. Within a request, `openrust::support::facades::Request::encrypter()?` returns a shared handle for consumers without a request argument.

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

## Encrypting model columns {#encrypting-model-columns}

Store the ciphertext in a text column and wrap the field in `Option` when it accepts SQL `NULL`. Declare the columns and return their `encrypted_cast()` entries from the model’s `casts()` method. `Encrypted<String>` encrypts text. Lists, maps, and structures that derive `openrust::database::Json` encrypt JSON.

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

Use `create!` or `update_filled` with a plaintext value. Call `read` on the column to obtain an `Encrypted<T>` that dereferences to the plaintext. A model’s `to_array()` and JSON projection omit these columns. The wrapper redacts debug output. A model query with a selected encrypted column returns an error naming the column when the value cannot be decrypted.

### Re-encrypting columns with a new key {#re-encrypting-columns}

`uses_previous_key()` identifies values decrypted with `APP_PREVIOUS_KEYS`. Load each model and assign the plaintext again to rotate that column. An unchanged assignment keeps the existing ciphertext when it already uses the current key. Nullable encrypted columns support `is_null()` for selecting rows.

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

With previous keys configured, a custom implementation of the application `Encrypter` contract provides `decrypt_string_with_key_status` so typed columns can identify the key that decrypted a payload.
