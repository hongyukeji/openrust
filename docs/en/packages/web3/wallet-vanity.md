# Wallet Vanity Address Generation

Search for custom EVM addresses offline. Each match has its own private key, which you can use to restore the wallet. Use the task ID to resume the search or export its results. [Web3](../web3.md)

## Launch by double-clicking on Windows

Keep `.env` beside the extracted standalone executable. Edit `.env` in Notepad, then double-click `web3-wallet-vanity.exe`. The shareable ZIP includes a sample configured to save one wallet starting with `88`. The program automatically exports to `wallets/TASK_ID.csv` in the same folder. Press Enter to close the window.

Set `WEB3_VANITY_COUNT` in `.env` to limit the number of matches. Leave it blank to keep searching. Press Ctrl+C to save a checkpoint and export any matches. To resume, set `WEB3_VANITY_RESUME` to the task ID shown in the window and double-click again. Resuming uses the original rules and target count. Clear the setting to start a new task.

## Quick start

### Extract the package and open a terminal

Extract the standalone package and open PowerShell in the directory containing `web3-wallet-vanity.exe`. On Linux and macOS, use `./web3-wallet-vanity`.

### Estimate the odds and generate one wallet

Run the two commands below. The first estimates the odds of finding an address starting with `0x88`. The second saves one wallet and exits.

```powershell
.\web3-wallet-vanity.exe --prefix=88 --suffix= --exclude= --estimate
.\web3-wallet-vanity.exe --prefix=88 --suffix= --exclude= --count=1
```

### Export the address and private key

Copy the task ID from the `任务 ID` line. The `已保存` line shows the wallet address. Replace `TASK_ID` in the following command with the ID you copied.

```powershell
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets
```

Open `wallets/TASK_ID.csv` in a text editor. The `address` column is public. The `private_key` column contains `0x` followed by 64 hexadecimal digits. Choose the private-key import option in your wallet, paste the entire value and check the displayed address. This tool generates no recovery phrase. Keep the CSV private because it contains plaintext private keys.

## Matching rules

Rules apply to the 40 hexadecimal characters after `0x`, with lowercase and uppercase letters treated alike. Put `.env` beside the standalone executable or in the framework application root. This example requires six `8` digits at each end and excludes `4` in the middle.

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

| Command-line option | Environment variable | Purpose |
| --- | --- | --- |
| `--prefix` | `WEB3_VANITY_PREFIX` | Fixed characters at the start, such as `88`. |
| `--suffix` | `WEB3_VANITY_SUFFIX` | Fixed characters at the end, such as `88`. |
| `--exclude` | `WEB3_VANITY_EXCLUDE` | Characters excluded from the middle. Use ASCII commas for a list such as `4,7,a`. |

All three default to empty. Omit a command-line option to use the configured value, or pass `--suffix=` to clear the suffix. Command-line options take precedence over process environment variables, followed by `.env`. Every address matches when all three options are empty.

Six `8` digits at both ends with `4` excluded from the middle takes about 1.715 × 10¹⁵ candidates on average. The estimate reports the probability without starting a search.

## Continuous search and checkpoints

Omit `--count` for a continuous search. The following command runs for about 30 minutes. Press Ctrl+C to save a checkpoint and exit earlier.

```powershell
.\web3-wallet-vanity.exe --prefix=88 --max-runtime=30m
.\web3-wallet-vanity.exe --resume=TASK_ID --threads=4 --max-runtime=30m
```

The tool checkpoints every hour by default and saves matches immediately. After a forced exit it resumes at the last saved position. Resuming uses the original rules and match limit. You can change the thread count, runtime and checkpoint interval.

## Passwords and files

Tasks use an empty password by default, so generation, resume and export run without a prompt. Add `--password` and enter it twice to create a protected task. Add `--password` and enter the original password to resume or export it.

```powershell
.\web3-wallet-vanity.exe --prefix=88 --count=1 --password
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets --password
```

The standalone tool saves encrypted keys and checkpoints at `storage/app/web3/vanity.sqlite` beside the executable. The framework edition uses the application's `storage/app/web3/vanity.sqlite`. Set `APP_STORAGE_PATH` to choose a storage root. Keep the database, task ID and original password when moving tasks. `--output` selects the export directory. Anyone who has a database for an empty-password task can export it with an empty password. Store the database and CSV securely.

## Troubleshooting

- **The estimate differs from the configuration.** Check for process environment variables that override `.env`. If application configuration is cached, run `artisan config:clear` or regenerate the cache.
- **Export reports that the task is running.** Wait for the search to finish or press Ctrl+C before exporting. Repeating the export refreshes that task’s CSV with the current results.
- **Resume cannot find the task.** Check the task ID and `APP_STORAGE_PATH`. If you moved the program, point it to the original storage directory or move the database.
- **You forgot the task password.** If you already exported a CSV, use the private key in that file to import the wallet directly.

## Command reference

| Option | Purpose |
| --- | --- |
| `--estimate` | Validate the rules and estimate the match probability. |
| `--count=N` | Stop after saving N matches. N must be positive. The default is unlimited. |
| `--resume=TASK_ID` | Resume the specified task. |
| `--export=TASK_ID` | Export the specified task as CSV. |
| `--output=wallets` | Export directory. Use with `--export`. |
| `--password` | Prompt for the task password using hidden input. |
| `--threads=N` | Search thread count. Defaults to the available parallelism. |
| `--max-runtime=30m` | Limit the current run, for example `30m`. |
| `--checkpoint-interval=1h` | Checkpoint interval. Defaults to `1h`. Duration units are `s`, `m` and `h`. |

## Run from source and package

Use a build machine with the same operating system and CPU architecture as the deployment target. These commands build the standalone tool and the full Web3-enabled application.

```sh
cargo +1.95.0 build --locked --release -p openrust-web3 --bin web3-wallet-vanity --no-default-features --features mini
cargo +1.95.0 build --locked --release -p openrust --bin main --features standalone,web3
cargo run --features web3 -- artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

| Operating system | x86_64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

The default output is in `target/release/`. With `--target`, use `target/<target>/release/`. Include the executable, license and `.env.example` in the standalone package. For the full application, also preserve the paths to any `resources/views/` and `public/` resources it uses. Configure `.env` beside the executable after deployment.

```powershell
.\main.exe artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --count=1
.\main.exe artisan web3:wallet:vanity --export=TASK_ID --output=wallets
```

Run the following commands from the project root. To package the full application, substitute `main.exe` or `main` in the archive command and include the resources your application uses.

```powershell
Compress-Archive -Path target/release/web3-wallet-vanity.exe, LICENSE, .env.example -DestinationPath web3-wallet-vanity-windows.zip
```

```sh
tar -czf web3-wallet-vanity.tar.gz -C target/release web3-wallet-vanity -C ../.. LICENSE .env.example
```

See the [deployment guide](../../getting-started/deployment.md) and [Web3 setup guide](../web3.md) for dependencies and setup.
