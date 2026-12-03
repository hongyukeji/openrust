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
