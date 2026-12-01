# Web3 扩展验收

## 范围与版本

默认应用通过可选 Cargo feature `web3` 加载 `openrust-web3`。本地钱包、地址和 V3 Keystore 复用 Alloy，锁定的 Alloy 版本为 1.8.3。首版搜索使用 CPU，分批生成随机种子，每轮并行检查连续候选，整轮完成后才推进安全位置。任务使用 SQLite 事务和进程文件锁。链上连接复用 Alloy HTTP Provider。

## Windows 验收

- 使用 Rust 1.95.0 在 `target/tmp/web3-win/src/` 隔离源码中构建。带 Web3 的发布构建、Cargo 源码入口试算、发布配置及部署目录内的 `main.exe` 均已验证。
- `cargo tree --locked -p openrust --edges normal` 对照默认与 `--features web3` 的依赖图。默认图移除扩展及 Alloy Provider，启用图包含两者。默认发布版的 Artisan 列表未注册钱包命令。派生应用设置默认 feature 并登记已发布配置后，普通 Cargo 测试、构建、试算及生成通过。应用骨架 Provider 检查通过，配置骨架全量检查单独报错，原因为基线已跟踪的 `config/ai.rs`。
- 包测试覆盖已知私钥地址、签名恢复、首尾与中间字符边界。使用 Foundry 1.10.1 的本地 Anvil 验证错误链 ID、默认连接、余额、签名转账及回执、合约部署和读取。
- `vendor/openrust-web3/tests/cli_acceptance.py` 检查试算、生成、加密导出与独立 Cast 解密、重复导出、密码错误、任务锁、定时断点、时限退出、强制中断恢复、模拟保存失败后的重放及 SQLite 快照恢复。恢复同一失败位置时更换线程数，生成的第一个命中地址一致。单线程的一秒测试观察到约 7 千至 1.6 万个候选，机器同时有其他构建负载。
- 在独立 Windows 控制台发送 Ctrl+C，命令返回 130 并提交最新候选位置。
- `npm run build` 通过，覆盖三语完整性、命令入口检查和站点构建。

正式示例 `lucky` 只做概率估算。网络验收使用本地 EVM 节点，原生二进制验收在 Windows 完成。

## 钱包靓号控制台排版

- 当前钱包工具的端到端验收入口为 [cli_acceptance.py](../../../../vendor/openrust-evm-wallet-vanity/tests/cli_acceptance.py)。

- 终端中的规则、概率与运行统计复用框架的 `Table`，以本地化表头和 ASCII 边框呈现，根据终端宽度限制列宽。窗口标题复用 `OutputStyle::title`，CSV 路径单独显示。 [Symfony Console 表格](https://symfony.com/doc/current/console/helpers/table.html)
- 实时速度继续使用框架的可重绘输出区。命中记录留在终端中，退出时清除动态行并留下平均速度。重定向时逐行输出明细。 [Symfony Console 输出区](https://symfony.com/doc/current/console.html#output-sections) · [indicatif 0.18.6 的进度输出策略](https://docs.rs/indicatif/0.18.6/indicatif/struct.ProgressDrawTarget.html#method.term)
- Windows 使用 Rust 1.95.0 构建独立发行版，验证 ConPTY 原地刷新、52 列无颜色终端的试算表头和列宽、重定向纯文本汇总和无参数启动导出，并通过 CLI 回归及 Cast 独立地址推导。
