# Wallet Vanity Address Generation

Search for custom EVM addresses offline. Each match has its own private key, which you can use to restore the wallet. [Web3](web3.md)

Enable `evm-wallet-vanity` to use the tool in an application.

The standalone tool uses the framework's console-only startup and shares its application configuration, command handling, and localization. It loads the services required by the console and the wallet tool's provider.

The standalone tool follows the system language. Set `APP_LOCALE` in `.env` to override it. If the selected language is unavailable, the tool uses Simplified Chinese.

## Launch by double-clicking on Windows

1. In File Explorer, right-click the Windows x64 ZIP, select **Extract All**, and open the extracted folder.
2. Double-click `evm-wallet-vanity.exe` to search continuously for addresses that start with `0x8`, end with `88`, and have no `4` in between. Press Ctrl+C to save a checkpoint and export any matches. Press Enter to close the window after the export.
3. Open the CSV shown in the window. It is in the `wallets` folder beside the executable. In Notepad, copy the full `private_key` value including `0x`. Select **Import private key** in your wallet, then check the resulting address against the `address` column. Keep the CSV private.

### Change the rules

Edit `.env` beside the executable in Notepad, save it as UTF-8, and launch the tool again. If your edits have no effect, check whether the file was saved as `.env.txt`. The shareable ZIP uses these test settings.

```dotenv
EVM_WALLET_VANITY_PREFIX=8
EVM_WALLET_VANITY_SUFFIX=88
EVM_WALLET_VANITY_EXCLUDE=4
EVM_WALLET_VANITY_COUNT=
EVM_WALLET_VANITY_RESUME=
```

You can leave the prefix, suffix, or exclusions blank. Separate multiple exclusions with commas, for example `4,7,a`. Set `EVM_WALLET_VANITY_COUNT` to the number of matches you want, or leave it blank to keep searching.

### Pause and resume

- Press **Ctrl+C** to save a checkpoint and export any matches found so far. The tool also saves a checkpoint every hour by default.
- Leave `EVM_WALLET_VANITY_RESUME` blank and double-click again with the same rules and target count to resume. Changing either setting or finishing and exporting the last batch starts a new task on the next launch.
- To pick a specific task, set `EVM_WALLET_VANITY_RESUME` to its task ID from the window. The tool uses that task's saved rules and target count.

Double-click mode runs offline and uses an empty password. The tool generates addresses and private keys.

## Command-line quick start

### Extract the package and open a terminal

Extract the standalone package and open PowerShell in the directory containing `evm-wallet-vanity.exe`. On Linux and macOS, use `./evm-wallet-vanity`.

### Estimate the odds and generate one wallet

Run the two commands below. The first estimates the odds for the same test rule. The second saves one matching wallet and exits.

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --estimate
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --count=1
```

### Export the address and private key

Copy the task ID from the `任务 ID` line. The `已保存` line shows the wallet address. Replace `TASK_ID` in the following command with the ID you copied.

```powershell
.\evm-wallet-vanity.exe --export=TASK_ID --output=wallets
```

Open `wallets/TASK_ID.csv` in a text editor. The `address` column is public. The `private_key` column contains `0x` followed by 64 hexadecimal digits. Choose the private-key import option in your wallet, paste the entire value and check the displayed address. This tool generates no recovery phrase. Keep the CSV private because it contains plaintext private keys.

## Matching rules

Rules apply to the 40 hexadecimal characters after `0x`, with lowercase and uppercase letters treated alike. Put `.env` beside the standalone executable or in the framework application root. This example requires six `8` digits at each end and excludes `4` in the middle.

```dotenv
EVM_WALLET_VANITY_PREFIX=888888
EVM_WALLET_VANITY_SUFFIX=888888
EVM_WALLET_VANITY_EXCLUDE=4
```

| Command-line option | Environment variable | Purpose |
| --- | --- | --- |
| `--prefix` | `EVM_WALLET_VANITY_PREFIX` | Fixed characters at the start, such as `88`. |
| `--suffix` | `EVM_WALLET_VANITY_SUFFIX` | Fixed characters at the end, such as `88`. |
| `--exclude` | `EVM_WALLET_VANITY_EXCLUDE` | Characters excluded from the middle. Use ASCII commas for a list such as `4,7,a`. |

All three default to empty. Omit a command-line option to use the configured value, or pass `--suffix=` to clear the suffix. Command-line options take precedence over process environment variables, followed by `.env`. Every address matches when all three options are empty.

Six `8` digits at both ends with `4` excluded from the middle takes about 1.715 × 10¹⁵ candidates on average. The estimate reports the probability without starting a search.

### Publish application configuration

In a framework application, the vanity service provider loads the package defaults. You can set matching rules directly in `.env`. Publish `config/evm_wallet_vanity.rs` when you want to maintain your own Rust configuration.

```sh
cargo run --features evm-wallet-vanity -- artisan vendor:publish --tag=evm-wallet-vanity-config
```

Declare `mod evm_wallet_vanity;` in `config/mod.rs` and add `("evm_wallet_vanity".to_owned(), evm_wallet_vanity::load(env)?),` to its configuration mapping. Rebuild the application after editing the file and refresh any configuration cache.

## Continuous search and checkpoints

Omit `--count` for a continuous search. The following command runs for about 30 minutes. Press Ctrl+C to save a checkpoint and exit earlier.

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --max-runtime=30m
.\evm-wallet-vanity.exe --resume=TASK_ID --threads=4 --max-runtime=30m
```

The tool checkpoints every hour by default and saves matches immediately. After a forced exit it resumes at the last saved position. Resuming uses the original rules and match limit. You can change the thread count, runtime and checkpoint interval.

## Passwords and files

Tasks use an empty password by default, so generation, resume and export run without a prompt. Add `--password` and enter it twice to create a protected task. Add `--password` and enter the original password to resume or export it.

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --count=1 --password
.\evm-wallet-vanity.exe --export=TASK_ID --output=wallets --password
```

The standalone tool saves encrypted keys and checkpoints at `storage/app/evm-wallet-vanity/vanity.sqlite` beside the executable. The framework edition uses the application's `storage/app/evm-wallet-vanity/vanity.sqlite`. Set `APP_STORAGE_PATH` to choose a storage root. Keep the database, task ID and original password when moving tasks. `--output` selects the export directory. Anyone who has a database for an empty-password task can export it with an empty password. Store the database and CSV securely.

## Troubleshooting

- **The CSV preview cuts off a value.** Open it in Notepad, or select both columns in Excel and double-click the right edge of a column header to fit the contents.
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
cargo +1.95.0 build --locked --profile evm-wallet-vanity-release -p openrust-evm-wallet-vanity --bin evm-wallet-vanity --no-default-features --features standalone
cargo +1.95.0 build --locked --release -p openrust --bin main --features standalone,evm-wallet-vanity
cargo run --features evm-wallet-vanity -- artisan evm:wallet:vanity --prefix=8 --suffix=88 --exclude=4 --estimate
```

| Operating system | x86_64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

The standalone build uses the size-optimized `evm-wallet-vanity-release` profile. Its output is in `target/evm-wallet-vanity-release/`, or `target/<target>/evm-wallet-vanity-release/` when you pass `--target`. The full application uses `target/release/`. Include the executable, license and `.env.example` in the standalone package. For the full application, also preserve the paths to any `resources/views/` and `public/` resources it uses. Configure `.env` beside the executable after deployment.

```powershell
.\main.exe artisan evm:wallet:vanity --prefix=8 --suffix=88 --exclude=4 --count=1
.\main.exe artisan evm:wallet:vanity --export=TASK_ID --output=wallets
```

### Package the Windows x64 standalone tool for sharing

Run these commands from the project root on Windows x64. The release build statically links the C runtime.

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo +1.95.0 build --locked --profile evm-wallet-vanity-release --target x86_64-pc-windows-msvc -p openrust-evm-wallet-vanity --bin evm-wallet-vanity --no-default-features --features standalone
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS

$package = 'target/tmp/evm-wallet-vanity-windows-x64'
New-Item -ItemType Directory -Path $package
Copy-Item target/x86_64-pc-windows-msvc/evm-wallet-vanity-release/evm-wallet-vanity.exe, LICENSE -Destination $package
```

Save the sample settings above as `.env` in the package directory. Copy the three steps under “Launch by double-clicking on Windows” into `README.txt` in the same directory. Include only the EXE, sample configuration, instructions, and license. Keep any `wallets/` and `storage/` directories created during testing on your own machine because they contain wallet data.

```powershell
$files = 'evm-wallet-vanity.exe', '.env', 'README.txt', 'LICENSE' |
    ForEach-Object { Join-Path $package $_ }
$dist = 'dist/evm-wallet-vanity/windows-x64'
New-Item -ItemType Directory -Path $dist -Force | Out-Null
Compress-Archive -LiteralPath $files -DestinationPath (Join-Path $dist 'evm-wallet-vanity-windows-x64.zip')
```

Before sharing, extract the ZIP to another directory and double-click the EXE to confirm that the sample generates a wallet and exports a CSV automatically. Then edit one rule in `.env` and double-click again to check the new result. The tested Windows x64 ZIP is about 18.3 MiB. The included executable is unsigned and uses the Microsoft Visual C++ runtime.

### Package for Linux and macOS

Run the following command from the project root. To package the full application, substitute `main` and include the resources your application uses.

Set `platform` to the current build platform, for example `linux-x64`, `linux-arm64`, `macos-x64`, or `macos-arm64`.

```sh
platform=linux-x64
dist="dist/evm-wallet-vanity/$platform"
mkdir -p "$dist"
tar -czf "$dist/evm-wallet-vanity-$platform.tar.gz" \
    -C target/evm-wallet-vanity-release evm-wallet-vanity -C ../.. LICENSE .env.example
```

See the [deployment guide](../getting-started/deployment.md) and [Web3 setup guide](web3.md) for dependencies and setup.
