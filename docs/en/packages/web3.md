# Web3 (Extension)

`openrust-web3` provides local EVM wallets and chain connections. The extension is disabled in default builds. To enable it permanently in a derived application, add the following to the existing `[features]` section, or append `"web3"` to its existing default list. Commit the application manifest so ordinary builds and tests enable the extension.

```toml
[features]
default = ["web3"]
```

Web3 error messages follow the application language.

## Enable Web3

```sh
cargo run --features web3 -- artisan list
```

## Tools

The separate `openrust-evm-wallet-vanity` package provides vanity addresses. Enable `evm-wallet-vanity` when needed.

- [Wallet Vanity Address Generation](evm-wallet-vanity.md)

## Configuration and connections

After you enable Web3, its service provider loads the package defaults. To customize connections, publish `config/web3.rs`.

```sh
cargo run --features web3 -- artisan vendor:publish --tag=web3-config
```

Declare `mod web3;` in `config/mod.rs` and add `("web3".to_owned(), web3::load(env)?),` to its configuration mapping. Rebuild after editing `config/web3.rs` and refresh any deployed configuration cache.

Resolve `Web3Manager` from the application container. Configure `web3.default` and `web3.connections` with an HTTP(S) URL and expected `chain_id` per connection. The manager validates the remote chain ID.

```rust
use openrust_web3::{Web3Manager, alloy::providers::Provider};

let web3 = app.make::<Web3Manager>().await?;
let chain = web3.connection(None).await?;
let height = chain.get_block_number().await?;
```

Use `wallet_connection(Some("local"), signer)` for a signing provider, then use Alloy's Provider API to check balances, send transactions, or call contracts. Load an exported wallet with `PrivateKeySigner::decrypt_keystore`. Offline vanity search requires no RPC endpoint.
