# 钱包靓号生成

离线搜索自定义 EVM 地址。每个命中地址对应一把独立私钥，恢复钱包时使用这把私钥。任务 ID 用于续跑和导出。 [Web3](../web3.md)

## Windows 双击启动

将独立工具和 `.env` 放在同一个解压后的文件夹，用记事本编辑 `.env`，再双击 `web3-wallet-vanity.exe`。分享包预设前缀 `88`，生成一个钱包后自动导出到同目录的 `wallets/TASK_ID.csv`，按回车关闭窗口。

在 `.env` 中用 `WEB3_VANITY_COUNT` 设置生成数量，留空则持续搜索。按 Ctrl+C 保存断点并导出已命中的结果。要续跑，将窗口显示的任务 ID 填入 `WEB3_VANITY_RESUME` 后再次双击。续跑沿用原任务的规则和数量上限，清空该值会开始新任务。

## 快速上手

### 解压并打开终端

解压独立版，在 `web3-wallet-vanity.exe` 所在目录打开 PowerShell。Linux 和 macOS 使用 `./web3-wallet-vanity`。

### 试算并生成一个钱包

运行下面两条命令。第一条试算 `0x88` 开头的命中概率，第二条生成一个钱包并自动退出。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --suffix= --exclude= --estimate
.\web3-wallet-vanity.exe --prefix=88 --suffix= --exclude= --count=1
```

### 导出地址和私钥

记下输出中的 `任务 ID`。`已保存` 后面是钱包地址。把下面命令中的 `TASK_ID` 换成实际任务 ID。

```powershell
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets
```

用记事本打开当前目录下的 `wallets/TASK_ID.csv`。`address` 列是公开地址，`private_key` 列是带 `0x` 的 64 位十六进制私钥字符串。在钱包中选择「导入私钥」，粘贴该列中的完整字符串，再核对显示的地址。此工具不生成助记词。CSV 含明文私钥，请私下保管。

## 匹配规则

规则作用于 `0x` 之后的 40 个十六进制字符，字母大小写等价。把 `.env` 放在独立程序旁，或放在框架应用根目录。以下配置要求首尾各 6 个 `8`，两者之间不含 `4`。

```dotenv
WEB3_VANITY_PREFIX=888888
WEB3_VANITY_SUFFIX=888888
WEB3_VANITY_EXCLUDE=4
```

| 命令行 | 环境变量 | 用途 |
| --- | --- | --- |
| `--prefix` | `WEB3_VANITY_PREFIX` | 地址开头的固定字符，如 `88`。 |
| `--suffix` | `WEB3_VANITY_SUFFIX` | 地址结尾的固定字符，如 `88`。 |
| `--exclude` | `WEB3_VANITY_EXCLUDE` | 中间禁用的字符，可用半角逗号分隔多个值，如 `4,7,a`。 |

三项默认都为空。省略某个命令行选项会沿用配置值，显式传 `--suffix=` 可清除后缀。配置优先级从高到低为命令行、进程环境变量、`.env`。三个条件均为空时，每个地址都算命中。

首尾各 6 个 `8` 且中间不含 `4` 的规则，平均约需 1.715 × 10¹⁵ 个候选。试算只显示概率，不会开始搜索。

## 持续搜索和断点续跑

省略 `--count` 会持续搜索。以下命令将本次运行限制在约 30 分钟。也可以按 Ctrl+C 保存断点后退出。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --max-runtime=30m
.\web3-wallet-vanity.exe --resume=TASK_ID --threads=4 --max-runtime=30m
```

默认每小时保存一次断点，命中立即保存。强制退出后从最近成功提交的位置继续。续跑会沿用任务原来的规则和命中数量上限，线程数、运行时限和断点间隔可以调整。

## 密码和文件位置

默认使用空密码，生成、续跑和导出均无需输入。创建带密码的任务时加 `--password`，按提示输入两次。续跑或导出这类任务时加 `--password` 并输入原密码。

```powershell
.\web3-wallet-vanity.exe --prefix=88 --count=1 --password
.\web3-wallet-vanity.exe --export=TASK_ID --output=wallets --password
```

独立版默认把加密私钥和断点存入可执行文件旁的 `storage/app/web3/vanity.sqlite`。框架版使用应用的 `storage/app/web3/vanity.sqlite`。`APP_STORAGE_PATH` 可指定存储根目录，迁移任务时应保留数据库、任务 ID 和原密码。导出位置由 `--output` 指定。 空密码任务的数据库也可用空密码导出，请与 CSV 一起妥善保管。

## 常见问题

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
cargo +1.95.0 build --locked --release -p openrust-web3 --bin web3-wallet-vanity --no-default-features --features mini
cargo +1.95.0 build --locked --release -p openrust --bin main --features standalone,web3
cargo run --features web3 -- artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --estimate
```

| 操作系统 | x86_64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |

默认产物在 `target/release/`。指定 `--target` 时在 `target/<目标>/release/`。独立包放入程序、许可证和 `.env.example`。完整应用包还需按原路径放入用到的 `resources/views/` 和 `public/`。部署后在可执行文件旁配置 `.env`。

```powershell
.\main.exe artisan web3:wallet:vanity --prefix=88 --suffix= --exclude= --count=1
.\main.exe artisan web3:wallet:vanity --export=TASK_ID --output=wallets
```

下列命令在项目根目录运行。打包完整应用时，将归档命令中的文件名换成 `main.exe` 或 `main`，并加入应用所需的资源。

```powershell
Compress-Archive -Path target/release/web3-wallet-vanity.exe, LICENSE, .env.example -DestinationPath web3-wallet-vanity-windows.zip
```

```sh
tar -czf web3-wallet-vanity.tar.gz -C target/release web3-wallet-vanity -C ../.. LICENSE .env.example
```

依赖和部署约定见 [部署指南](../../getting-started/deployment.md) 与 [Web3 扩展启用说明](../web3.md)。
