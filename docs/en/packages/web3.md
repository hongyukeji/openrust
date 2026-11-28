# Web3 (Extension)

`openrust-web3` provides local EVM wallets, offline vanity address search, and chain connections. The extension is disabled in default builds. To enable it permanently in a derived application, add the following to the existing `[features]` section, or append `"web3"` to its existing default list. Commit the application manifest so ordinary builds and tests enable the extension.

```toml
[features]
default = ["web3"]
```

## Enable and build

From the application root, estimate a search, generate a wallet, or build the release. Run the deployed executable from the application directory. Cargo is optional on the target machine.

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

Use `./main` on Unix. Replace `TASK_ID` with the ID printed by the search. A binary built with the extension registers `wallet:vanity`.

## Configure the rule in `.env`

Add these variables to `.env` in the application root. Omit a variable or leave it empty to allow any value for that part. Write prefixes and suffixes as hexadecimal digits, for example `88`.

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE_MIDDLE=4
```

```sh
cargo run --features web3 -- artisan wallet:vanity --estimate
cargo run --features web3 -- artisan wallet:vanity --count=1
```

With a packaged Windows binary, use `./main.exe artisan wallet:vanity --estimate`. The next command reads your `.env` changes without rebuilding. If configuration caching is enabled, run `artisan config:clear` or regenerate the cache with `artisan config:cache` first.

Use `--rule=debug` or `--rule=lucky` to select a named rule explicitly. Use `--prefix`, `--suffix`, and `--exclude-middle` to override individual fields. `--resume` uses the rule saved when the task was created.

## Search, resume, and export

The `debug` rule matches addresses beginning with `0x88` and takes an average of 256 attempts. The built-in `lucky` rule requires six `8` digits at each end and excludes `4` in the middle. It takes about 1.715 × 10¹⁵ attempts on average. Override named rules with `--prefix`, `--suffix`, and `--exclude-middle`. Use `--estimate` to calculate the probability.

Tasks and encrypted results are stored in `storage/app/web3/vanity.sqlite`. The search checkpoints hourly by default and saves matches immediately. Set `--checkpoint-interval=5m` to change the interval or `--max-runtime=30m` to limit a run. Ctrl+C saves a checkpoint before exit. After a forced stop, resume from the last committed position with the original task password. The same password opens exported Web3 V3 keystores. Use a consistent SQLite snapshot to back up tasks and store the password securely.

## Configuration and connections

```sh
cargo run --features web3 -- artisan vendor:publish --tag=web3-config
```

Declare `mod web3;` in `config/mod.rs` and add `("web3".to_owned(), web3::load(env)?),` to its configuration mapping. Rebuild after editing `config/web3.rs` and refresh any deployed configuration cache. Named rules live under `web3.vanity.rules`.

Resolve `Web3Manager` from the application container. Configure `web3.default` and `web3.connections` with an HTTP(S) URL and expected `chain_id` per connection. The manager validates the remote chain ID.

```rust
use openrust_web3::{Web3Manager, alloy::providers::Provider};

let web3 = app.make::<Web3Manager>().await?;
let chain = web3.connection(None).await?;
let height = chain.get_block_number().await?;
```

Use `wallet_connection(Some("local"), signer)` for a signing provider, then use Alloy's Provider API to check balances, send transactions, or call contracts. Load an exported wallet with `PrivateKeySigner::decrypt_keystore`. Offline vanity search requires no RPC endpoint.
