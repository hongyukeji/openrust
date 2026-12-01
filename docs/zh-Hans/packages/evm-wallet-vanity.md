# 钱包靓号生成

离线搜索自定义 EVM 地址。每个命中地址对应一把独立私钥，恢复钱包时使用这把私钥。 [Web3](web3.md)

应用内使用时启用 `evm-wallet-vanity`。

独立工具使用框架的纯控制台启动模式，复用应用配置、命令处理和本地化服务。启动时加载控制台所需的基础服务和钱包工具的 Provider。

独立工具默认跟随系统语言。需要指定语言时，在 `.env` 中设置 `APP_LOCALE`。没有对应语言资源时使用简体中文。

## Windows 双击启动

1. 在文件资源管理器中右击 Windows x64 ZIP，选择「全部解压缩」，打开解压后的文件夹。
2. 双击 `evm-wallet-vanity.exe`，程序会持续搜索以 `0x8` 开头、以 `88` 结尾且中间没有 `4` 的地址。想停止时按 Ctrl+C，程序会保存断点并导出已有结果。导出完成后按回车关闭窗口。
3. 打开窗口提示的 CSV，它在同目录的 `wallets` 文件夹。用记事本复制 `private_key` 列中带 `0x` 的完整私钥，在钱包中选择「导入私钥」，再核对 `address` 列。请私下保管 CSV。

### 修改规则

用记事本编辑 EXE 旁的 `.env`，保存为 UTF-8，再启动程序。若规则没有生效，检查文件是否误存成 `.env.txt`。下面是分享包的测试配置。

```dotenv
EVM_WALLET_VANITY_PREFIX=8
EVM_WALLET_VANITY_SUFFIX=88
EVM_WALLET_VANITY_EXCLUDE=4
EVM_WALLET_VANITY_COUNT=
EVM_WALLET_VANITY_RESUME=
```

前缀、后缀和排除项都可留空。排除多个字符时用英文逗号，例如 `4,7,a`。生成数量由 `EVM_WALLET_VANITY_COUNT` 控制，留空表示持续搜索。

### 暂停后继续

- 按 **Ctrl+C** 保存断点并导出已有结果。程序默认也会每小时保存一次断点。
- 将 `EVM_WALLET_VANITY_RESUME` 留空，规则和生成数量相同就能双击续跑。改动配置，或上一批已完成并导出，再双击会开始新任务。
- 只有要续跑指定任务时，才把窗口里的任务 ID 填入 `EVM_WALLET_VANITY_RESUME`。程序使用该任务原有的规则和数量。

双击版离线运行，任务使用空密码。工具只生成地址和私钥。

## 命令行快速上手

### 解压并打开终端

解压独立版，在 `evm-wallet-vanity.exe` 所在目录打开 PowerShell。Linux 和 macOS 使用 `./evm-wallet-vanity`。

### 试算并生成一个钱包

运行下面两条命令。第一条试算同一测试规则的命中概率，第二条生成一个钱包并自动退出。

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --estimate
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --count=1
```

### 导出地址和私钥

记下输出中的 `任务 ID`。`已保存` 后面是钱包地址。把下面命令中的 `TASK_ID` 换成实际任务 ID。

```powershell
.\evm-wallet-vanity.exe --export=TASK_ID --output=wallets
```

用记事本打开当前目录下的 `wallets/TASK_ID.csv`。`address` 列是公开地址，`private_key` 列是带 `0x` 的 64 位十六进制私钥字符串。在钱包中选择「导入私钥」，粘贴该列中的完整字符串，再核对显示的地址。此工具不生成助记词。CSV 含明文私钥，请私下保管。

## 匹配规则

规则作用于 `0x` 之后的 40 个十六进制字符，字母大小写等价。把 `.env` 放在独立程序旁，或放在框架应用根目录。以下配置要求首尾各 6 个 `8`，两者之间不含 `4`。

```dotenv
EVM_WALLET_VANITY_PREFIX=888888
EVM_WALLET_VANITY_SUFFIX=888888
EVM_WALLET_VANITY_EXCLUDE=4
```

| 命令行 | 环境变量 | 用途 |
| --- | --- | --- |
| `--prefix` | `EVM_WALLET_VANITY_PREFIX` | 地址开头的固定字符，如 `88`。 |
| `--suffix` | `EVM_WALLET_VANITY_SUFFIX` | 地址结尾的固定字符，如 `88`。 |
| `--exclude` | `EVM_WALLET_VANITY_EXCLUDE` | 中间禁用的字符，可用半角逗号分隔多个值，如 `4,7,a`。 |

三项默认都为空。省略某个命令行选项会沿用配置值，显式传 `--suffix=` 可清除后缀。配置优先级从高到低为命令行、进程环境变量、`.env`。三个条件均为空时，每个地址都算命中。

首尾各 6 个 `8` 且中间不含 `4` 的规则，平均约需 1.715 × 10¹⁵ 个候选。试算只显示概率，不会开始搜索。

### 发布应用配置

在框架应用中，靓号包会加载包内默认配置。匹配规则可以直接通过 `.env` 设置。需要维护应用自己的 Rust 配置时，再发布 `config/evm_wallet_vanity.rs`。

```sh
cargo run --features evm-wallet-vanity -- artisan vendor:publish --tag=evm-wallet-vanity-config
```

在 `config/mod.rs` 添加 `mod evm_wallet_vanity;`，并在配置映射中加入 `("evm_wallet_vanity".to_owned(), evm_wallet_vanity::load(env)?),`。修改后重新构建应用，并更新已启用的配置缓存。

## 持续搜索和断点续跑

省略 `--count` 会持续搜索。以下命令将本次运行限制在约 30 分钟。也可以按 Ctrl+C 保存断点后退出。

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --max-runtime=30m
.\evm-wallet-vanity.exe --resume=TASK_ID --threads=4 --max-runtime=30m
```

默认每小时保存一次断点，命中立即保存。强制退出后从最近成功提交的位置继续。续跑会沿用任务原来的规则和命中数量上限，线程数、运行时限和断点间隔可以调整。

## 密码和文件位置

默认使用空密码，生成、续跑和导出均无需输入。创建带密码的任务时加 `--password`，按提示输入两次。续跑或导出这类任务时加 `--password` 并输入原密码。

```powershell
.\evm-wallet-vanity.exe --prefix=8 --suffix=88 --exclude=4 --count=1 --password
.\evm-wallet-vanity.exe --export=TASK_ID --output=wallets --password
```

独立版默认把加密私钥和断点存入可执行文件旁的 `storage/app/evm-wallet-vanity/vanity.sqlite`。框架版使用应用的 `storage/app/evm-wallet-vanity/vanity.sqlite`。`APP_STORAGE_PATH` 可指定存储根目录，迁移任务时应保留数据库、任务 ID 和原密码。导出位置由 `--output` 指定。 空密码任务的数据库也可用空密码导出，请与 CSV 一起妥善保管。

## 常见问题

- **CSV 中的值显示不全。** 用记事本查看，或在 Excel 选中两列后双击列标题右边界，让 Excel 按内容调整列宽。
- **试算与预期不同。** 检查进程环境变量是否覆盖了 `.env`。应用启用了配置缓存时，执行 `artisan config:clear` 或重新生成缓存。
- **导出提示任务正在运行。** 等待本次搜索结束，或按 Ctrl+C 保存后再导出。重复导出会用当前结果更新该任务的 CSV。
- **恢复提示找不到任务。** 核对任务 ID 和 `APP_STORAGE_PATH`。复制程序到新目录后，指定原来的存储目录或迁移数据库。
- **忘了任务密码。** 如果已经导出 CSV，可以直接用其中的私钥导入钱包。

## 命令选项速查

| 选项 | 作用 |
| --- | --- |
| `--estimate` | 仅校验规则并试算命中概率。 |
| `--count=N` | 保存 N 个命中后停止。N 必须是正整数，默认不限。 |
| `--resume=TASK_ID` | 续跑指定任务。 |
| `--export=TASK_ID` | 导出指定任务的 CSV。 |
| `--output=wallets` | 导出目录，与 `--export` 一起使用。 |
| `--password` | 隐藏输入任务密码。 |
| `--threads=N` | 搜索线程数，默认使用可用并行度。 |
| `--max-runtime=30m` | 限制本次运行时长，例如 `30m`。 |
| `--checkpoint-interval=1h` | 自动保存间隔，默认 `1h`。时长单位为 `s`、`m` 或 `h`。 |

## 从源码运行和打包

在与部署目标相同的系统和 CPU 架构上构建最直接。以下命令分别构建独立工具和启用 Web3 的完整应用。

```sh
cargo +1.95.0 build --locked --profile evm-wallet-vanity-release -p openrust-evm-wallet-vanity --bin evm-wallet-vanity --no-default-features --features standalone
cargo +1.95.0 build --locked --release -p openrust --bin main --features standalone,evm-wallet-vanity
cargo run --features evm-wallet-vanity -- artisan evm:wallet:vanity --prefix=8 --suffix=88 --exclude=4 --estimate
```

| 操作系统 | x86_64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

独立工具使用面向体积优化的 `evm-wallet-vanity-release` 构建配置，产物位于 `target/evm-wallet-vanity-release/`。指定 `--target` 时位于 `target/<目标>/evm-wallet-vanity-release/`。完整应用的产物位于 `target/release/`。独立包放入程序、许可证和 `.env.example`。完整应用包还需按原路径放入用到的 `resources/views/` 和 `public/`。部署后在可执行文件旁配置 `.env`。

```powershell
.\main.exe artisan evm:wallet:vanity --prefix=8 --suffix=88 --exclude=4 --count=1
.\main.exe artisan evm:wallet:vanity --export=TASK_ID --output=wallets
```

### 打包 Windows x64 分享版

在 Windows x64 上，从项目根目录执行下面的命令。发布构建静态链接 C 运行库。

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo +1.95.0 build --locked --profile evm-wallet-vanity-release --target x86_64-pc-windows-msvc -p openrust-evm-wallet-vanity --bin evm-wallet-vanity --no-default-features --features standalone
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS

$package = 'target/tmp/evm-wallet-vanity-windows-x64'
New-Item -ItemType Directory -Path $package
Copy-Item target/x86_64-pc-windows-msvc/evm-wallet-vanity-release/evm-wallet-vanity.exe, LICENSE -Destination $package
```

把上面的示例配置保存为打包目录中的 `.env`，再将「Windows 双击启动」的三步保存到同目录的 `README.txt`。打包目录中只放 EXE、示例配置、说明和许可证。测试生成的 `wallets/` 和 `storage/` 含钱包数据，应留在本机。

```powershell
$files = 'evm-wallet-vanity.exe', '.env', 'README.txt', 'LICENSE' |
    ForEach-Object { Join-Path $package $_ }
$dist = 'dist/evm-wallet-vanity/windows-x64'
New-Item -ItemType Directory -Path $dist -Force | Out-Null
Compress-Archive -LiteralPath $files -DestinationPath (Join-Path $dist 'evm-wallet-vanity-windows-x64.zip')
```

分享前把 ZIP 解压到另一个目录，双击 EXE 验证默认规则能生成钱包并自动导出 CSV。再编辑 `.env` 改一条规则，双击确认新规则生效。已实测的 Windows x64 分享包约 18.3 MiB。包内程序未做数字签名，使用 Microsoft Visual C++ 运行库。

### Linux 和 macOS 归档

在项目根目录运行下列命令。打包完整应用时换成 `main`，并加入应用所需的资源。

将 `platform` 设为当前构建的平台，例如 `linux-x64`、`linux-arm64`、`macos-x64` 或 `macos-arm64`。

```sh
platform=linux-x64
dist="dist/evm-wallet-vanity/$platform"
mkdir -p "$dist"
tar -czf "$dist/evm-wallet-vanity-$platform.tar.gz" \
    -C target/evm-wallet-vanity-release evm-wallet-vanity -C ../.. LICENSE .env.example
```

依赖和部署约定见 [部署指南](../getting-started/deployment.md) 与 [Web3 扩展启用说明](web3.md)。
