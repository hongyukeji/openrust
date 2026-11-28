# Wallet Vanity Address Generation

[Web3](../web3.md)

## Enable and build

From the application root, estimate a search, generate a wallet, or build the release. Run the deployed executable from the application directory. Cargo is optional on the target machine.

```sh
cargo run --features web3 -- artisan web3:wallet:vanity --estimate
cargo run --features web3 -- artisan web3:wallet:vanity --count=1
```

Omit `--count` to keep searching and saving matches. Set `--count=1` to stop after saving one match. A resumed task uses its original limit.

```powershell
.\main.exe artisan web3:wallet:vanity --count=1
.\main.exe artisan web3:wallet:vanity --resume=TASK_ID --threads=4
.\main.exe artisan web3:wallet:vanity --export=TASK_ID --output=wallets
```

Use `./main` on Unix. Replace `TASK_ID` with the ID printed by the search. A binary built with the extension registers `web3:wallet:vanity`.

## Package for each operating system

Build on the deployment operating system and CPU architecture, or use a matching build machine. `standalone` loads `.env` and runtime resources from the executable's directory. `web3` enables the wallet command.

| Operating system | Intel / AMD 64-bit | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

Replace the example target with the matching value from the table. With `--target`, Cargo writes the executable under `target/<target>/release/`. To build for the host default, omit `--target` and use `target/release/`.

```sh
cargo +1.95.0 build --locked --release --features standalone,web3 --bin main --target x86_64-pc-windows-msvc
```

Create a clean `web3-package/` directory with `main.exe` on Windows or `main` on Linux and macOS. Preserve the relative paths of any `resources/views/` and `public/` assets the application uses, and include `.env.example` and the license. Configure the deployment `.env` separately and store wallet databases and exported keystores outside the archive.

Use PowerShell to create a ZIP on Windows. Use `tar.gz` on Linux and macOS.

```powershell
Compress-Archive -Path web3-package -DestinationPath web3-windows-x86_64.zip
```

```sh
tar -czf web3-linux-x86_64.tar.gz web3-package
```

Extract the archive on the target system, create `.env` next to the executable, and verify the extension with the command below. Use `./main` on Linux and macOS. See the [deployment guide](../../getting-started/deployment.md) for native build tools and runtime dependencies.

```powershell
.\main.exe artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

## Mini executable

For offline vanity search, build `web3-wallet-vanity` with the same matching, checkpoint and encryption code as the Artisan command. Place `.env` next to the executable. The default database is `storage/app/web3/vanity.sqlite` under that directory. It stores encrypted private keys and task checkpoints. To reuse an existing task, point `APP_STORAGE_PATH` to its storage directory.

```sh
cargo +1.95.0 build --locked --release -p openrust-web3 --bin web3-wallet-vanity --no-default-features --features mini
```

Extract the Windows package and run the commands from the executable’s directory. By default, creating and resuming a task uses an empty password without prompting. Add `--password` when creating a password-protected task or resuming one to enter its password privately. Anyone with the task database or exported Keystore can unlock an empty-password wallet. The estimate and generation commands below match addresses starting with `0x88`.

```powershell
.\web3-wallet-vanity.exe --prefix=88 --estimate
.\web3-wallet-vanity.exe --prefix=88 --count=1
.\web3-wallet-vanity.exe --resume=TASK_ID
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets
```

Omit `--count` for a continuous search. Press Ctrl+C to save a checkpoint and exit. Replace `TASK_ID` with the ID printed by the search and add `--password` when resuming a password-protected task. The export writes encrypted JSON files named by address into `wallets/`. Unlock them with the same password.

The measured Windows x64 release sizes were 5.06 MiB for the Mini executable and 2.47 MiB for its ZIP. The full executable was 85.50 MiB and its ZIP was 29.85 MiB.

Create a Windows ZIP containing `web3-wallet-vanity.exe`, the license and an example `.env` file. Use `./web3-wallet-vanity` on Unix.

## Configure the rule in `.env`

Add these variables to `.env` in the application root. Omit a variable or leave it empty to allow any value for that part. Write prefixes and suffixes as hexadecimal digits, for example `88`.

All three rules default to empty. Supply only the rules you need. With all three empty, every address matches. Separate excluded hexadecimal characters with ASCII commas, for example `4,7,a`.

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

```sh
cargo run --features web3 -- artisan web3:wallet:vanity --estimate
cargo run --features web3 -- artisan web3:wallet:vanity --count=1
```

With a packaged Windows binary, use `./main.exe artisan web3:wallet:vanity --estimate`. The next command reads your `.env` changes without rebuilding. If configuration caching is enabled, run `artisan config:clear` or regenerate the cache with `artisan config:cache` first.

Use `--prefix`, `--suffix`, and `--exclude` to override individual `.env` values. `--resume` uses the rule saved when the task was created.

## Search, resume, and export

For a quick run, set `WEB3_VANITY_PREFIX=88` in `.env` and leave the suffix and exclusion empty.

Tasks and encrypted results are stored in `storage/app/web3/vanity.sqlite`. The search checkpoints hourly by default and saves matches immediately. Set `--checkpoint-interval=5m` to change the interval or `--max-runtime=30m` to limit a run. Ctrl+C saves a checkpoint before exit. After a forced stop, resume from the last committed position with the original task password. The same password opens exported Web3 V3 keystores. Use a consistent SQLite snapshot to back up tasks and store the password securely.
