# 钱包靓号生成

[Web3](../web3.md)

## 启用和打包

在应用根目录试算、生成或构建发行版。部署时在应用目录运行发行版二进制，目标机器无需 Cargo。

```sh
cargo run --features web3 -- artisan web3:wallet:vanity --estimate
cargo run --features web3 -- artisan web3:wallet:vanity --count=1
```

省略 `--count` 时，程序会持续搜索并保存命中。指定 `--count=1` 时，保存一个后退出。续跑沿用任务创建时的数量设置。

```powershell
.\main.exe artisan web3:wallet:vanity --count=1
.\main.exe artisan web3:wallet:vanity --resume=TASK_ID --threads=4
.\main.exe artisan web3:wallet:vanity --export=TASK_ID --output=wallets
```

Unix 使用 `./main`。把 `TASK_ID` 替换为命令输出的任务 ID。打包时启用扩展的二进制会注册 `web3:wallet:vanity`。

## 按操作系统打包

在与部署目标相同的操作系统和 CPU 架构上构建，或在相应的构建机上执行。`standalone` 让二进制从自身所在目录读取 `.env` 和运行资源，`web3` 启用钱包命令。

| 操作系统 | Intel／AMD 64 位 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

显式指定目标时，将下列命令中的目标替换为表中对应的值。产物位于 `target/<目标>/release/`。省略 `--target` 时按构建机的默认目标编译，产物位于 `target/release/`。

```sh
cargo +1.95.0 build --locked --release --features standalone,web3 --bin main --target x86_64-pc-windows-msvc
```

建立一个干净的 `web3-package/`，放入 `main.exe`（Windows）或 `main`（Linux、macOS），保留应用所需的 `resources/views/` 和 `public/` 相对路径，并带上 `.env.example` 和许可证。实际 `.env`、钱包数据库和导出的 CSV 由部署者分别配置和保管。

Windows 在 PowerShell 中打 ZIP。Linux 和 macOS 使用 `tar.gz`。

```powershell
Compress-Archive -Path web3-package -DestinationPath web3-windows-x86_64.zip
```

```sh
tar -czf web3-linux-x86_64.tar.gz web3-package
```

在目标系统解包，在二进制旁创建 `.env`，用下面的命令验证扩展。Linux 和 macOS 使用 `./main`。原生构建工具要求和运行时依赖见[部署指南](../../getting-started/deployment.md)。

```powershell
.\main.exe artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

## 靓号 Mini 版

仅需离线靓号时，可构建 `web3-wallet-vanity`。它和 Artisan 命令共用匹配、断点和加密逻辑。将 `.env` 放在可执行文件旁。默认数据库位于同目录下的 `storage/app/web3/vanity.sqlite`，存放加密私钥和任务断点。若要续跑已有任务，可通过 `APP_STORAGE_PATH` 指向其存储目录。

```sh
cargo +1.95.0 build --locked --release -p openrust-web3 --bin web3-wallet-vanity --no-default-features --features mini
```

解压 Windows 包后，在程序所在目录运行。新建和续跑任务默认使用空密码，可直接运行。创建带密码的任务或续跑这类任务时，加上 `--password`，再按提示隐藏输入。拿到数据库 的人也可以用空密码解锁钱包。下面的试算和生成命令匹配 `0x88` 开头的地址。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --estimate
.\web3-wallet-vanity.exe --prefix=88 --count=1
.\web3-wallet-vanity.exe --resume=TASK_ID
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets
```

持续搜索时省略 `--count`，可用 Ctrl+C 保存断点后退出。把 `TASK_ID` 换成搜索输出的任务 ID，续跑带密码的任务时，加上 `--password` 并输入原密码。导出会生成 `wallets/TASK_ID.csv`，包含 `address` 和 `private_key` 两列。导出带密码的任务时加 `--password`。CSV 中的私钥是明文。

本次 Windows x64 发布构建中，Mini 版二进制为 5.06 MiB，ZIP 为 2.47 MiB。完整版二进制为 85.50 MiB，ZIP 为 29.85 MiB。

Windows ZIP 可放入 `web3-wallet-vanity.exe`、许可证和 `.env` 配置示例。Unix 使用 `./web3-wallet-vanity`。

## 用 `.env` 设置规则

在应用根目录的 `.env` 中添加以下变量。省略某项或将其留空表示该项不限。前后缀填写十六进制字符，例如 `88`。

前缀、后缀和排除项默认都为空，可按需设置。全部留空时，每个地址都算命中。排除多个十六进制字符可用英文半角逗号分隔，例如 `4,7,a`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

```sh
cargo run --features web3 -- artisan web3:wallet:vanity --estimate
cargo run --features web3 -- artisan web3:wallet:vanity --count=1
```

打包后的 Windows 二进制可运行 `./main.exe artisan web3:wallet:vanity --estimate`。修改 `.env` 后，下一次命令会读取新规则，无需重新构建。启用配置缓存时，先运行 `artisan config:clear` 或重新执行 `artisan config:cache`。

`--prefix`、`--suffix` 和 `--exclude` 可逐项覆盖 `.env` 的值。`--resume` 使用创建任务时保存的规则快照。

## 搜索、恢复和导出

快速调试时，在 `.env` 中设置 `WEB3_VANITY_PREFIX=88`，并将后缀和禁用字符留空。

任务及加密结果保存在 `storage/app/web3/vanity.sqlite`。默认每小时保存断点，命中后立即保存。可用 `--checkpoint-interval=5m` 修改间隔，用 `--max-runtime=30m` 限制本次运行。Ctrl+C 保存断点后退出。强制中断后从最近一次成功提交的位置恢复，恢复需要原任务密码。备份任务时使用一致的 SQLite 快照，并妥善保管密码。
