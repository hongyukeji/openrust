# Tinker 原生交互控制台

## 选型与范围

将 `./artisan tinker` 作为可选开发扩展。复用 Evcxr 0.21.1 处理 Rust 片段编译、执行和会话变量。应用适配层构建为 Rust 共享库，每个执行会话启动一次应用，复用同一个应用容器和 Tokio 运行时。采用现有启动和 Facade 作用域，不启动 HTTP、队列或调度服务。默认应用和部署二进制无需引入 REPL 依赖。

固定基线为 [Artisan 教程](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/artisan.md#tinker-repl)。借鉴 [Tinker 的应用适配](https://github.com/laravel/tinker/blob/v3.2.0/src/Console/TinkerCommand.php) 与 [Evcxr 求值机制](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr/HOW_IT_WORKS.md)。教程中的介绍、安装、使用、命令允许清单、自动别名排除五节仍随扩展逐项验收。原生类型按 Rust 可见性和 `use` 导入处理，短名、冲突和排除由显式配置决定。

## 最小验证证据

基于 `9e60f8a6e0f69061850b00578aa0141c4aa6211a` 的隔离快照，在 macOS ARM64 上验证。Evcxr 0.21.1 本身可用 Rust 1.94.0 构建。最终验收使用同版本上游优化二进制，应用与 REPL 输入均由 Rust 1.94.0 编译。24 条真实 REPL 输入通过并正常退出：

- 定义并调用开发者函数，跨输入保留和修改变量，最终值为 42。
- 复用应用原有启动链，使用 Eloquent 创建、读取并更新自定义模型 `NotebookEntry`。
- 分别经 `Application::make` 与 `App::make` 解析自定义单例，`Arc::ptr_eq` 通过，跨输入状态为 7。
- 独立查询 SQLite，最终只有一行，触发器记录恰好一次 INSERT、一次 UPDATE。

证据在项目内 `target/tmp/tinker-probe.hog9oh/`。通过日志为 `repl-app-dylib.log`，输入为 `input`，驱动为 `drive.py`，适配层为 `source/repl_app.rs`，验收数据库为 `probe.sqlite`。

已观察到的失败和适配：

- 默认链接加 Evcxr 顶层 `.await` 在模型写入时触发 SQLx Tokio 上下文 panic，但 SQLite 已提交 INSERT。保留 `repl-acceptance.log` 与 `static-attempt.sqlite`。任何求值失败后都不得自动重放写入。
- Evcxr 整体强制动态链接在 Rust 1.94.0 上报 `core` 元数据错误，见 `repl-dylib.log`。采用仅应用适配层共享链接、应用持有 Tokio 的已验方案。`session.run(...)` 已通过，直接在提示符用顶层 `.await` 待验证。
- REPL 生成项目采用独立 Cargo 工作区和项目内缓存。在实际工作区根传播项目锁文件及本地补丁，验证解析结果，避免静默换用注册表里的同版本依赖。
- 本机关闭 REPL 动态库的调试符号剥离，并为执行进程提供对应 Rust 标准库和应用库的加载路径。只在扩展进程设置所需参数。验证正式实现的工具链和平台边界。

## Windows 引擎与共享库复验

2026-11-27 在 Windows x64 使用 Rust 1.95.0，校验并解压固定版本的 MSVC 制品。默认在项目内生成求值包时，Cargo 将其识别为外层应用工作区的未登记成员。给求值包和探测库使用独立工作区后，命令行求值连续两次读取同一 Rust 共享库状态，返回 1 和 2，进程退出码为 0。日志位于 `target/tmp/tinker-windows/probe-dynamic-checked.log`。下一步在同一机制上接入应用启动、容器和实际模型消费者。[固定上游制品](https://github.com/evcxr/evcxr/releases/tag/v0.21.1)

真实应用适配层复用 `bootstrap::create_application`，以 SQLite 内存库启动，比较应用容器与 Facade 解析结果的实例地址。默认 MSVC 报 `LNK1189`，`rust-lld` 确认完整 Rust DLL 的 665589 个导出超过 PE 的 65535 个上限。隔离探测按两个固定表达式保留导出后返回 1、2，退出码为 0。静态符号清单随求值片段变化，正式的任意 Rust 片段仍需可维护的链接策略。日志为 `target/tmp/tinker-windows/probe-application-rust-lld.log` 和 `probe-link-filter-more.log`。

Windows x64 的 Evcxr 0.21.1 和 Rust 1.95.0 验证了求值故障后的继续输入。为生成的求值包建立独立 Cargo 工作区并登记为成员。类型错误后，原变量仍为 41。捕获 panic 后继续求值得到 42，文件内容 `once:panic` 证实已执行的两段写入各发生一次。求值子进程主动以状态码 17 退出后，下一段表达式在新 PID 执行，控制台正常退出。脚本及日志在 `target/tmp/tinker-windows/failure-recovery/`。本次副作用证据来自文件，应用模型写入、Ctrl+C 和正式 Artisan 入口仍待验收。[固定引擎的子进程模型](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr/HOW_IT_WORKS.md)

2026-11-30 在 Windows x64、Rust 1.95.0 和上游 Evcxr 0.21.1 MSVC 制品上补验运行中断。ConPTY 能交互求值得到 42，但写入 Ctrl+C 后未观察到新提示符。另用独立 Windows 控制台投递 `CTRL_C_EVENT`，同样未在 8 秒内观察到提示符。第三轮只结束本轮长求值写出的执行子进程 PID，Evcxr 报告子进程退出并恢复提示符。下一条表达式在新 PID 执行，原标记文件仍保留旧 PID，`:quit` 以 0 退出。脚本与日志见 `target/tmp/tinker-windows/ctrl-c/` 下的 `verify-conpty-evaluation.log`、`native-signal.log` 和 `terminate-worker.log`。这批验证了定向终止后的引擎恢复，正式 Artisan 集成仍需验证 Ctrl+C 从终端传递到求值进程，以及应用数据库副作用的处理。[固定上游信号处理](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr_repl/src/bin/evcxr.rs#L353)

同日在相同制品上复用 `tests/console/artisan_dev_windows.py` 的启动约定，创建 Evcxr 进程前调用 `SetConsoleCtrlHandler(NULL, FALSE)`，清除子进程继承的 Ctrl+C 忽略标志。ConPTY 输入 Ctrl+C 后恢复提示符。独立 Windows 控制台连续投递两次 `CTRL_C_EVENT`，每次都中断已开始的长求值，随后在新的 PID 正常求值。两种夹具均确认中断前写入的文件标记仍在，`:quit` 以 0 退出。实测日志为同目录的 `verify-reset.log`、`native-signal-reset.log` 和 `native-signal-repeat.log`。正式 Artisan 启动器接入后需沿用该信号设置，并以应用模型验证数据库副作用。 [Windows 控制台信号继承规则](https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler)

#### Windows 静态应用库探针

以 `f814e0fdbc23393b233314aa68c7e3a3afe4e8f5` 的隔离快照，在 Windows x64、Rust 1.95.0 和 Evcxr 0.21.1 下验证应用作为普通 `rlib` 依赖链接到 Evcxr 生成的求值 DLL。探针复用 `bootstrap::create_application`，以 SQLite 内存配置启动应用，在 REPL 变量中持有应用和 Tokio 运行时。后续两条独立输入分别比较容器与 App Facade 解析的单例是否为同一实例，并将同一计数器递增为 1、2。会话以状态 0 退出，使用已有编译缓存的整轮耗时 62.2 秒。

求值 Cargo 工作区与应用工作区使用同级目录，求值工作区继承项目锁文件与本地补丁。第一次把应用放在求值工作区内时，Cargo 报告多个工作区根。移动后，Evcxr 无法推断会话变量的类型，显式声明 `tinker_application_probe::Session` 后通过。脚本和日志位于 `target/tmp/tinker-windows/static-app/`。此路径可继续验证正式 Artisan 装配，实际 Eloquent 读写、进程中断后的数据库副作用和正式启动性能仍待验收。 [Evcxr 求值和变量保存机制](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr/HOW_IT_WORKS.md) · [Rust 链接类型](https://doc.rust-lang.org/reference/linkage.html)

同一 Windows 探针换用文件 SQLite，跨独立输入通过 Eloquent 新增、读取和更新 `NotebookEntry`。最初从各个求值 DLL 直接执行数据库方法时，新增和读取成功，更新触发进程异常 `0xc0000005`。探针在启动会话时保存数据库操作的函数指针，后续输入通过这些指针在启动应用的 DLL 中运行操作，复验通过。

复验在一次新增提交后立即让求值进程以状态 17 退出。引擎恢复提示符，重新启动应用后读到已提交的记录。独立 SQLite 连接核对两行数据，并用触发器确认写入顺序恰好为新增、更新、新增。会话最终以状态 0 退出。证据为 `target/tmp/tinker-windows/static-app/` 下的 `verify-eloquent.log`、`verify-eloquent-cross-image.log` 和 `notebook.sqlite`。正式入口仍需验证任意用户表达式与应用模型的同一运行时，以及 Ctrl+C 期间的数据库副作用。

使用同一静态库探针和文件 SQLite，在独立 Windows 控制台送出两次真实 `CTRL_C_EVENT`。第一轮在 Eloquent 写入提交后发信号，第二轮在 `save_in_transaction` 成功且事务仍未提交时发信号。两轮都在写入后用标记文件同步，核对进程确已更换，并用独立 SQLite 连接在信号前后比对记录与触发器日志。已提交记录只出现一次，未提交记录及其触发器日志均未留下。重新初始化应用后，Eloquent 读到已提交记录，`:quit` 返回 0。脚本、日志和数据库分别为同目录的 `verify-database-signal.py`、`verify-database-signal.log` 和 `notebook-signal.sqlite`。正式 Artisan 启动器和面向任意应用模型的接口仍需端到端验收。

在同一 Windows 探针中公开 `NotebookEntry` 和通用 `Session::evaluate`，每条输入通过自己的 Tokio 运行时在同一个应用作用域执行用户编写的 Future。直接调用 Eloquent 新增及查询成功，更新所在的求值进程仍以 `0xc0000005` 退出。独立 SQLite 连接执行完整性检查通过，确认记录已更新为 `final`，触发器恰好记录一次新增和一次更新。更换每次求值的 Tokio 运行时仍会触发此故障，正式入口仍需为任意用户表达式提供可安全复用的应用执行环境。探针不得自动重放崩溃时的写入。脚本及证据位于同目录的 `verify-native-model.py`、`verify-native-model.log` 和 `notebook-native-model.sqlite`。

在同一 Windows x64 静态库探针上，将 Future 以闭包传入，由已有的 16 MiB 栈线程创建并执行。新增后可以从下一条输入读到 `draft`，更新仍使求值子进程以 `0xc0000005` 退出，后续输入未读到结果。外层 Evcxr 正常退出，夹具断言返回 1。独立 SQLite 完整性检查通过，记录已更新为 `final`，触发器各记录一次新增和更新。脚本及结果见 `target/tmp/tinker-windows/static-app/verify-native-model-factory{,-db}.log` 和 `verify-native-model-factory.py`。后续仍需验证跨求值库的应用执行路径。

Windows x64 隔离探针把求值线程栈由 16 MiB 增至 64 MiB 后，更新仍触发 `0xc0000005`。在 64 MiB 栈上进一步复用会话的 Tokio 运行时，仍在更新输入期间退出，后续求值也丢失会话变量。独立 SQLite 检查两库均完整。仅调整栈空间时，更新已提交且触发器各记录一次新增和一次更新。复用运行时的样本只保留新增记录，更新未提交。脚本及日志位于 `target/tmp/tinker-windows/static-app/verify-native-model-{stack64,reused-runtime}.*`，独立数据库核对结果见 `verify-native-model-stack-and-runtime-db.log`。记录每次尝试的实际事务结果，正式入口仍需解决跨求值库的执行问题。

Windows x64 继续用同一静态库探针，将 Eloquent 新增、更新及读回放入同一条输入。该输入依次读到 `draft` 和 `final`。下一条输入直接查询模型时，求值子进程以 `0xc0000005` 退出。另一次在两条模型输入之间插入简单求值，成功输出 42，随后调用会话保存的应用查询函数指针仍使子进程以同一状态退出。两个 SQLite 数据库均通过独立完整性检查，各有一条最终记录，触发器各记录一次新增和一次更新。脚本和日志见 `target/tmp/tinker-windows/static-app/verify-native-model-{single-input,input-boundary}.*`，数据库对照见 `verify-native-model-input-boundary-db.log`。

在 Windows x64 静态库探针中，每次成功求值后，在本次 Tokio 运行时内调用应用容器的 `DatabaseManager::purge(None)`，停用并移除默认连接的缓存。Evcxr 0.21.1 上两次均通过分开的 Eloquent 新增、查询、更新和再次查询输入。同一探针通过环境开关跳过 `purge` 时仍触发 `0xc0000005`，后续查询未返回。三个 SQLite 库的独立完整性检查均通过，触发器各记录一次新增和一次更新。该结果适用于文件 SQLite 的默认连接。正式入口仍需验收连接与事务跨输入时的语义。脚本与结果见 `target/tmp/tinker-windows/static-app/verify-native-model-purge*`。

Windows x64 另验单线程会话。应用和 Tokio 运行时在同一个专用线程启动，并在整个会话中通过通道接收各条输入的闭包。默认连接池随应用保留。新增和后续查询成功，更新输入仍触发 `0xc0000005` 并丢失会话变量。独立 SQLite 检查完整，保留 `draft` 和一次新增记录，更新未提交。日志及脚本见 `target/tmp/tinker-windows/static-app/verify-native-model-persistent*`。跨输入保留连接和事务仍待验证。

Windows x64 的跨输入事务探针已准备独立 SQLite 夹具，依次通过三条 REPL 输入开启事务、保存 Eloquent 模型并提交，再以独立连接核对落库和触发器记录。三次运行均在应用编译阶段触及 32 GB 磁盘停线，包括关闭增量和调试信息的一轮，构建守卫均以状态 75 退出。最后一轮持锁清理约 8.95 GB，可用空间恢复至约 48.95 GB。脚本和日志位于 `target/tmp/tinker-windows/static-app/verify-native-model-transaction*`。跨输入事务仍待取得实际运行结果，继续前需降低该探针的构建峰值或在满足项目停线的目标环境复验。

Windows x64 使用固定 Evcxr 0.21.1 和 Rust 1.95.0，在应用基线 `f814e0fdb` 的静态库探针上完成跨输入事务验收。求值编译采用 `opt-level=1`、16 个代码生成单元、禁用增量和剥离调试信息，完成构建。首轮无法推断会话变量类型，显式声明 `Transaction` 后复验通过。独立 REPL 输入依次开启事务、保存 Eloquent 模型、提交及重新读取。SQLite 独立连接校验完整性通过，确认只保存一条 `draft` 记录且触发器仅记录一次新增。复用编译缓存的复验耗时 109.8 秒，以状态 0 退出。日志见 `target/tmp/tinker-windows/static-app/verify-native-model-transaction-typed.log`，正式 Artisan 入口仍待验证。

同一 Windows x64 探针使用 Evcxr 的 `init.evcxr` 和 `prelude.rs` 自动加载应用依赖、启动会话和导入模型。标准输入只包含用户求值与退出命令。用前两次输入解析容器和 Facade 的同一单例，计数依次为 1 和 2，随后跨输入开启 SQLite 事务、保存模型、提交并重新读取。独立查询确认只有一条记录和一次新增，SQLite 完整性检查通过。复用编译缓存时耗时 90.8 秒，进程退出 0。脚本和日志见 `target/tmp/tinker-windows/static-app/verify-native-model-startup.py` 及同名日志。正式命令仍需把隔离工作区和启动文件接入 Artisan，并验证终端信号和历史。

Windows x64 的固定 Evcxr 0.21.1 制品在独立求值工作区中验证了历史写入。使用 EOF 正常结束两次会话，各自输入在同一 `history.txt` 中恰好出现一次。第三次执行一条表达式后使用 `:quit`，进程退出 0，但历史文件的内容保持在前两次的状态。固定引擎的 `:quit` 直接调用 `process::exit(0)`，历史写入在 REPL 循环返回后执行。正式入口的历史验收需覆盖 EOF 和 `:quit` 两条退出路径。脚本和结果见 `target/tmp/tinker-windows/history-probe/probe.py` 和 `probe-retry.log`。首轮求值目录未登记到独立工作区，登记后复验通过。[Evcxr 历史保存](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr_repl/src/bin/evcxr.rs#L308-L349) · [Evcxr 退出命令](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr/src/command_context.rs#L557-L560)

从固定 Evcxr 0.21.1 源码构建 Windows x64 Release，使用 Rust 1.95.0 和锁定依赖。隔离修复让 REPL 在读到 `:quit` 后结束输入循环，沿用 EOF 已有的历史保存逻辑。三次独立进程共用一个历史文件，两次 EOF 及一次 `:quit` 都以状态 0 退出，三次求值输入均在历史中恰好出现一次。修复样本、构建和探针日志见 `target/tmp/tinker-windows/history-fix/`。正式 Artisan 入口仍需接入并在真实终端复验。

可选 `openrust-tinker` 包经包发现注册 `artisan tinker`。开发者可用 `--workspace` 指定已配置的独立 Cargo 求值工作区，用 `--engine` 选择 Evcxr 可执行文件。Linux AMD64 Release 的命令验收覆盖包发现、缺失工作区报错、应用根目录及求值目录传递、`--plain` 参数、继承标准输入与子进程退出码 17。验收替身首轮收到 PowerShell 写入的 CRLF，按行协议处理行尾后通过。证据见 `target/tmp/tinker-artisan-entry/verify-retry.log`。工作区生成、真实引擎、应用模型和终端行为继续按下节验收。

Linux AMD64 Release 使用 Rust 1.95.0，经实际 `artisan tinker` 启动从固定源码构建且包含历史保存修复的 Evcxr 0.21.1。隔离工作区的 `prelude.rs` 初始化变量，两个后续输入分别更新及读取，结果为 42。执行 `:quit` 以状态 0 退出，两条输入各保存一次。首轮动态加载缺少工具链的 `libstd`，将 `rustc --print target-libdir` 加入验收进程的 `LD_LIBRARY_PATH` 后通过。脚本与结果见 `target/tmp/tinker-artisan-entry/real-repl.sh` 和 `real-repl-retry.log`。本轮使用标准输入逐行模式，终端信号、自动工作区配置和真实应用模型接续仍待验收。

Linux AMD64 的真实伪终端复现了 Ctrl+C 同时结束 Artisan 和求值子进程的问题。Tinker 入口使用 Artisan 的信号订阅让父进程继续等待，Evcxr 从前台进程组接收 SIGINT 并中止正在运行的求值。通过标记文件确认长求值已开始，再从伪终端输入 Ctrl+C。随后重新求值成功，`:quit` 返回 0，新输入恰好保存一次。夹具使用终端的括号粘贴模式提交长表达式，并等到提示符恢复后发送退出命令。脚本及结果见 `target/tmp/tinker-artisan-entry/pty-probe.py` 和 `pty-final.log`。Windows 的正式入口信号仍待复验。

2026-12-01 在 Windows x64、Rust 1.95.0 上使用冻结源码 `fb1a7cdff57423dfde633ff0e54023406a71d57b`，其 Tinker 命令包含 `43ffe04de` 的信号处理。两次使用 `cargo build --locked --release --features tinker --bin main` 均触及 32 GB 磁盘停线。首轮进入应用构建后停止，当时仍有项目构建进程占用。第二轮改为单任务，仍在框架编译阶段以状态 75 退出。守卫持锁清理释放 7,384,829,952 字节，可用空间恢复至 47,427,584,000 字节。标准 Release 产物和原生伪终端验收仍待完成。两轮日志位于 `target/tmp/tinker-artisan-win/` 的 `build.log` 和 `build-retry.log`。

同日在 Windows Chrome 中运行 `docs/tests/check_artisan_tutorial.mjs`。隔离副本的英语、简体中文、繁体中文 Artisan 正文与当前源码逐文件哈希一致，三语在两个站点基路径及两种视口下的 12 组浏览器检查均通过。日志见 `target/tmp/tinker-artisan-win/docs-check/artisan-browser-recheck.log`。

同日在 Windows x64 使用 Rust 1.95.0、Evcxr 0.21.1 和上述冻结源码完成低优化构建及原生 ConPTY 验收。构建显式传入隔离 `Cargo.toml`，使用 Release 配置并覆盖为 `opt-level=0`、128 个代码生成单元、关闭增量、剥离调试信息。真实 Artisan 通过 `list --raw`、`tinker --help` 及缺失工作区报错检查。修复前，先求值得到 42，再于长求值写入进程标记后发送 Ctrl+C，Artisan 以 `0xC000013A` 退出。将命令的中断订阅扩展至 Windows 后，ConPTY 实测 Evcxr 中止原求值进程、保留标记、新进程继续求值，`:quit` 以 0 退出，且中断后的输入在历史中恰好保存一次。日志为 `target/tmp/tinker-artisan-win/` 下的 `launcher-smoke.log`、`terminal-frozen-before-fix.log`、`terminal-windows-signal-fix.log` 和 `terminal-history-windows-signal-fix.log`。标准 Release、自动工作区和正式入口的应用模型读写仍待验。

正式入口的应用预载验收已接入隔离应用适配层和文件 SQLite 夹具。夹具通过 `artisan tinker --plain` 启动 Evcxr，计划核对容器与 Facade 同一单例、跨输入开启和提交事务，以及独立连接读回和触发器记录。第一轮在求值依赖编译期间触及 32 GB 停线，守卫以状态 75 退出，尚未取得应用模型行为结果。已依次重试应用、引擎和模型夹具，各阶段使用独占构建目录。第一轮脚本和日志见 `target/tmp/tinker-artisan-win/verify-artisan-model.py` 及同名日志。

自动工作区的 Cargo 解析已在 Windows x64、Rust 1.95.0 上使用同一隔离应用复核。求值包登记在独立工作区，工作区引用应用的本地补丁并复制应用锁文件。首次运行带 `--locked` 的 `cargo metadata` 返回 101，因为求值包尚未入锁；对副本执行一次离线解析后再以 `--locked --offline` 运行成功。比较应用与求值锁文件，共享的 634 个包的名称、版本、来源和校验和均一致。求值锁新增 `ctx` 并裁剪 334 个未用条目。固定后的锁文件移除本地补丁时，锁定解析拒绝更新。日志位于 `target/tmp/tinker-artisan-win/` 的 `fresh-lock-{initial,resolve,final}.log` 和 `workspace-metadata-without-patches.log`。这些结果覆盖 Cargo 解析，自动生成和真实模型运行仍待验收。

默认工作区已接入 `artisan tinker`。Windows x64 使用 Rust 1.95.0、低优化构建和 Evcxr 0.21.1，从真实 Artisan 入口连续运行两次。验收覆盖离线加载本地 Cargo 补丁、预载代码、两条历史各保存一次、正常退出及引擎启动失败时清理临时工作区。隔离检查另覆盖两种 TOML 补丁表写法、复制锁文件和同应用会话互斥。三语站点构建和 Artisan 浏览器 12 组检查通过。运行脚本为 `vendor/openrust-tinker/tests/workspace_acceptance.py`，运行日志见 `target/tmp/tinker-artisan-win/verify-generated-workspace.log`。模型夹具的冷编译重试超过 30 分钟，后续复用构建缓存并以文件记录子进程输出。

包含默认工作区实现的 `b27bb1cdd` 低优化构建也通过 Windows x64 原生 ConPTY 回归。显式 `--workspace` 路径在长求值写入标记后收到 Ctrl+C，Evcxr 更换求值进程并继续执行。标记保留，`:quit` 返回 0，中断后的输入只写入一次历史。日志见 `target/tmp/tinker-artisan-win/terminal-after-generation.log`。

Windows x64 的模型夹具在 `b27bb1cdd` 低优化 Artisan 和 Evcxr 0.21.1 上复用求值缓存，并将标准输出与错误输出写入文件。本轮再次在框架编译期间触及 32 GB 停线，以状态 75 退出。SQLite 只读连接核对完整性为 `ok`，模型和触发器表均为空。项目构建进程退出后，守卫事件记录持锁清理释放 9,408,110,592 字节，后续复核可用约 47.43 GB，验收数据库和日志仍在。见 `target/tmp/tinker-artisan-win/` 的 `verify-artisan-model-cached.log`、`model-cached-stderr.log` 和 `model-cached-cleanup.log`。该模型路径下一轮需要降低求值依赖的优化和编译峰值，或在有足够空间的 Windows 目标环境复验。

Windows x64 使用上游 Evcxr 0.21.1 制品复核单次求值的状态。六个独立进程均返回 0。IDE 模式把普通表达式与发生 panic 的表达式都标为 U+0091，把类型错误、求值进程退出和未知命令标为 U+0092。用户代码也可在标准输出中打印这两个字符。单次求值需要从引擎取得独立于普通输出的错误状态，并保留交互模式的 panic 恢复行为。测试脚本与结果见 `target/tmp/tinker-artisan-win/verify-evcxr-ide-status.py` 和 `verify-evcxr-upstream-ide-status-recheck.log`。

Windows x64 另用真实 Artisan 和上游 Evcxr 0.21.1 验证默认工作区的并发行为。第一个会话持有历史锁时，第二个进程收到 `session.lock` 错误并退出。第一个会话继续求值后经 EOF 正常退出，随后新会话成功取得锁。两次成功输入在同一历史文件中各保存一次，临时求值目录均已清理。脚本及结果见 `target/tmp/tinker-artisan-win/verify-session-lock.py` 和同名日志。

Windows x64 的低优化 Artisan 使用固定 Evcxr 0.21.1 和隔离应用适配层，通过真实 `artisan tinker --workspace ... --plain` 完成模型验收。关闭求值依赖优化后，启动预载成功，应用容器和 Facade 解析同一单例，跨输入计数依次为 1 和 2。后续独立输入开启 SQLite 事务、保存模型、提交并读回 `draft`。命令以状态 0 退出，共耗时 1312.6 秒。另用只读 SQLite 连接确认完整性为 `ok`，模型表只有一条记录，触发器只记录一次 INSERT。证据见 `target/tmp/tinker-artisan-win/verify-artisan-model-reduced.log` 和 `notebook-artisan-model-reduced.sqlite`。默认工作区的应用模型接入、事务中断和标准 Release 仍待验收。

Windows x64 的 Evcxr 0.21.1 隔离原型增加 `--execute`，将引擎识别的运行失败传给进程退出码。以 Rust 1.95.0 低优化构建，十项通过。普通表达式、用户自行捕获的 panic、普通 stderr 和包含 IDE 状态字符的 stdout 返回 0。编译错误、未捕获的 panic、经 `?` 提前返回、预载 panic 及提前退出的求值进程返回 1。预载失败阻止用户代码执行。多行求值在 panic 前追加的文件记录恰好出现一次。隔离源码和日志见 `target/tmp/tinker-execute-engine/` 的 `source/` 和 `verify.log`。Artisan 接入、引擎分发及真实数据库副作用仍待验收。

Windows x64 的真实 `artisan tinker --execute` 已通过上述十项验收。Artisan 将原始代码作为单个参数传给兼容引擎，并沿用引擎退出码，不解析普通输出中的状态字符。预载失败时用户代码未执行，panic 前的文件写入恰好执行一次。三语内容检查通过。构建与用例日志见 `target/tmp/tinker-execute-engine/artisan-build.log` 和 `artisan-verify.log`。本次使用低优化构建、显式工作区及带单次求值扩展的 Evcxr 0.21.1。兼容引擎的分发和数据库写入后失败仍待复验。

Windows x64 的低优化 Artisan 通过 `--execute` 运行隔离 Eloquent 应用适配层。代码提交一次模型写入后触发 panic，Artisan 返回 1。独立只读 SQLite 连接核对完整性为 `ok`，模型表有一条 `committed-once` 记录，触发器仅记录一次 INSERT。脚本和日志见 `target/tmp/tinker-artisan-win/verify-model-execute.py` 与 `verify-model-execute.log`。

兼容引擎的两个修改文件已作为 v0.21.1 源码补丁保留。将补丁应用到未修改的上游文件后，复核源码与已验引擎一致，Windows 转换的行尾除外。目标平台标准构建和制品分发仍待验收。 [补丁及构建命令](../../../vendor/openrust-tinker/patches/README.md)

Windows x64 通过真实 `artisan tinker --workspace ... --plain` 在独立原生控制台连续验证两次 Ctrl+C。低优化构建和隔离应用适配层分别在 Eloquent 写入已提交和事务仍打开时写入进程标记。两次中断后 Evcxr 都更换了求值进程。重新启动应用后读回已提交记录，`:quit` 返回 0。独立只读 SQLite 连接确认完整性为 `ok`，仅有一条已提交记录和一次 INSERT 审计，未提交的写入已回滚。脚本、日志与数据库在 `target/tmp/tinker-artisan-win/`，分别为 `verify-artisan-transaction-signal.py`、`verify-artisan-transaction-signal.log` 和 `notebook-artisan-transaction-signal.sqlite`。默认工作区的应用模型接入和标准 Release 仍待验收。

Windows x64 的默认工作区使用兼容 Evcxr 执行 `--execute '21 * 2'`，输出 42、返回 0，并清理临时工作区。组合 `--plain` 和 `--execute` 时，Artisan 报参数冲突并返回 1。首轮夹具误将冲突退出码预期为 2，修正后重试触及 32 GB 停线，上游未修补引擎的对照尚未执行。同一时段的守卫事件记录持锁清理释放 15,102,271,488 字节。脚本和日志位于 `target/tmp/tinker-artisan-win/`，文件名为 `verify-execute-default.py`、`verify-execute-default.log` 和 `verify-execute-default-retry.log`。

兼容引擎补丁已在干净的上游 v0.21.1 检出中验证。上游标签指向 `ace31b6c59c8b1280148424c4e3ee72eb5a71b72`，`git apply --check` 和应用补丁均通过。行尾归一化后，两份修改源码、`Cargo.lock` 及双许可证文件与此前 Windows x64 已验引擎的源码一致。证据见 `target/tmp/tinker-execute-engine/pinned-upstream.log`。

Windows x64 MSVC 的锁定引擎依赖树包含 237 条不同的普通依赖许可声明，均有声明。已选取六个归档按 `Cargo.lock` 验证 SHA-256。`clipboard-win` 5.4.1 的归档未包含许可证文件，从归档 `.cargo_vcs_info.json` 指向的固定提交取得 Boost Software License 1.0 原文。其余五个抽查归档均包含相应的许可证文件。完整制品的依赖许可与声明仍待复核。清单和归档核查见 `target/tmp/tinker-execute-engine/windows-declared-dependency-licenses.txt`、`windows-license-archive-check.log`。[固定 clipboard-win 许可证](https://raw.githubusercontent.com/DoumanAsh/clipboard-win/3b27cf2bfd1adcfa6e0264eb51c1025ddaf0f342/LICENSE)

随后按同一依赖树的包名及版本逐一与 `Cargo.lock` 配对，校验全部 235 个注册表归档的 SHA-256。其余两个包来自固定 Evcxr 检出。归档名称扫描有 46 项未发现独立许可文件，已按各归档记载的上游仓库和修订登记，其中 28 项来自同一个 rust-analyzer 提交，部分归档只记载仓库。扫描记录和来源索引见 `target/tmp/tinker-execute-engine/windows-normal-dependency-archives.log` 与 `windows-missing-notice-provenance.log`。制品的许可文本及原生构建依赖继续随发版验收。

已从归档指向的固定修订检出 rust-analyzer、Chalk 和 Salsa，取得分别对应 28、4、2 个归档的上游 MIT 与 Apache 许可文本。六份文件的修订和 SHA-256 见 `target/tmp/tinker-execute-engine/windows-upstream-notice-checksums.txt`。其余归档的许可来源及制品级核对继续随发布验收。

Windows x64 MSVC 的兼容 Evcxr 0.21.1 已从固定源码和仓库补丁构建标准 Release。Rust 1.95.0 执行 `cargo build --locked --release -p evcxr_repl --bin evcxr` 成功，耗时 20 分 41 秒。优化后的引擎通过全部 10 项单次求值回归。可执行文件为 25,947,136 字节，SHA-256 为 `9a5fb5a1afd6f1a847653b2c1ee35b8c390b2f4cd1b3a6e91c0c3ddd76c2957c`。日志见 `target/tmp/tinker-execute-engine/standard-release-build.log` 和 `standard-release-verify.log`。Windows Artisan 自身的标准 Release、默认工作区的应用模型接入和最终制品许可仍待验收。

单次求值的 10 项验收已纳入 `vendor/openrust-tinker/tests/execute_acceptance.py`。在 Windows x64 和 Rust 1.95.0 上通过构建守卫直接复跑上述标准 Release 引擎，10 项均通过。各用例的输出与写入证据位于 `target/tmp/tinker-execute-engine/tracked-execute-final/`。脚本也提供 `--artisan` 入口，留待 Windows Artisan 标准 Release 构建后复跑。

同一 Windows x64 标准 Release 引擎通过交互复验。两次 EOF 和一次 `:quit` 退出各保存一条历史。会话在类型错误后保留变量值 41，捕获 panic 后再次求值得到 42。求值进程以状态 17 退出后，下一条输入在不同 PID 执行，整个会话以状态 0 退出。夹具确认两段文件写入各执行一次。证据见 `target/tmp/tinker-execute-engine/standard-interactive-history.log` 和 `standard-interactive-recovery.log`。

七个 `ra-ap-rustc_*` 0.121.0 归档的 `Cargo.toml.orig` 声明同一个 Rust 源码提交 `d2baa49a106fad06fbf6202fb6ea8a0b3d2767cc`，该提交包含 MIT 和 Apache 许可原文。`line-index` 0.1.2 的归档修订已检出，根目录包含这两份许可。`pulldown-cmark-to-cmark` 10.0.4 的固定修订在清单中声明 Apache-2.0，根目录没有独立文本。`evcxr_input` 1.0.0 归档记录的提交无法从当前 Evcxr 远端获取。后两项与 `la-arena` 0.3.1 的许可来源继续复核。 [固定 Rust MIT 许可](https://raw.githubusercontent.com/rust-lang/rust/d2baa49a106fad06fbf6202fb6ea8a0b3d2767cc/LICENSE-MIT) · [固定 Rust Apache 许可](https://raw.githubusercontent.com/rust-lang/rust/d2baa49a106fad06fbf6202fb6ea8a0b3d2767cc/LICENSE-APACHE)

后续逐文件比较确认，`evcxr_input` 1.0.0 的归档实现与 Evcxr v0.21.1 检出中的 `src/lib.rs` 一致（忽略 Windows 行尾）。归档仍按其清单声明的 Apache-2.0 登记。`pulldown-cmark-to-cmark` 10.0.4 的实现与归档标注的固定提交一致。该提交附带的独立许可文本适用于 CommonMark 测试数据，库代码的 Apache-2.0 声明在清单中。`la-arena` 的两个候选 rust-analyzer 检出均声明相同版本和许可，两个实现文件与归档有差异，精确修订仍待追溯。比对证据见 `target/tmp/tinker-execute-engine/remaining-notice-source-check.log`。[固定 pulldown-cmark-to-cmark 清单](https://github.com/Byron/pulldown-cmark-to-cmark/blob/5f6ec453d5c44d45d09100749d1c1e2891e05bf7/Cargo.toml)

已打包 Windows x64 标准引擎的本地验收 ZIP，包含 `evcxr.exe`、Evcxr 上游许可、仓库补丁及构建和校验信息。ZIP 完整性检查通过，解包后确认 PE 架构为 x64，可执行文件 SHA-256 与受测文件一致，运行 `--version` 得到 0.21.1。ZIP 的 SHA-256 为 `8c3e60c444dfeafcd655b7fa81760456d713a52a7e297a4c7676228c7a9740ad`。包和复核日志见 `target/tmp/tinker-execute-engine/evcxr-0.21.1-openrust-windows-x64-validation.zip` 与 `standard-artifact-replay.log`。正式分发所需的第三方许可复核仍开放。

补验 `la-arena` 0.3.1 的发布来源。已定位 rust-analyzer 的发布提交 `a0467c546c1e412cd1b35257f8d5ae08f79072d6`，核对锁定归档的 SHA-256。归档的原始 Cargo 清单和两份 Rust 源文件与该提交一致，忽略行尾差异。该提交的 MIT 和 Apache-2.0 许可文本及校验记录保存在 `target/tmp/tinker-execute-engine/notice-provenance/la-arena-0.3.1/`。 [rust-analyzer 发布提交](https://github.com/rust-lang/rust-analyzer/commit/a0467c546c1e412cd1b35257f8d5ae08f79072d6)

Windows x64 Release 构建日志和 Cargo 产物确认实际编译了 MPL-2.0 依赖 `option-ext` 0.2.0。已按锁文件验明 crates.io 源码归档，将原归档、归档中的完整许可证和源码获取说明打成独立验收 ZIP，解包校验通过。包与校验日志位于 `target/tmp/tinker-execute-engine/`，分别为 `option-ext-0.2.0-source-validation.zip` 和 `option-ext-source-validation.log`。最终交付包需将可执行文件与相应源码获取说明一并复验。 [MPL 2.0 第 3.2 节](https://www.mozilla.org/en-US/MPL/2.0/#distribution-of-executable-form)

固定引擎源码在 Windows MSVC 目标上用 Cargo 锁定离线解析。普通依赖树有 237 个包，加入构建依赖后有 240 个，新增 `autocfg`、`cc` 和 `shlex`。三者以及 `mimalloc`、`libmimalloc-sys` 的归档 SHA-256 均与锁文件一致。构建输出声明静态链接 `mimalloc`，并产出 `mimalloc.lib`。已从锁定的 sys crate 提取 Rust 封装及内嵌 C 源码各自的许可证。依赖树、归档校验及许可原文见 `target/tmp/tinker-execute-engine/` 下的 `windows-edges-*.txt`、`windows-build-archive-verification.log` 和 `windows-native-notices/`。最终 ZIP 内的完整许可清单仍待核对。

已生成附许可材料的本地 Windows x64 引擎验收 ZIP，含锁定依赖树的 240 项索引、逐包许可材料、内嵌 mimalloc C 源码的许可证和 `option-ext` 源码及说明。校验覆盖全部注册表归档的锁文件摘要、索引所指文件和 454 个 ZIP 条目的完整性。解包后引擎的 SHA-256 与原 Release 一致，版本为 0.21.1，10 项单次求值回归均通过。ZIP 的 SHA-256 为 `96f5914e83d3ad11b01d68ca6eda4f9c6ba04ee868b0aa9967a04c9f4619ee44`。制品、打包脚本及两份日志见 `target/tmp/tinker-execute-engine/` 下的 `evcxr-0.21.1-windows-x64-notice-validation.zip`、`package-windows-notices.py` 和 `notice-package-*.log`。正式交付仍需按选定平台与最终制品核对实际链接内容及随包声明。

将同一 ZIP 解压到独立目录，以解包后的 `evcxr.exe` 在 Windows x64 和 Rust 1.95.0 上运行仓库内单次求值脚本，10 项全部通过。MSVC `dumpbin /DEPENDENTS /IMPORTS` 确认 PE 导入 `VCRUNTIME140.dll` 和 Windows UCRT API 集，验收机 System32 的 `VCRUNTIME140.dll` 为 `14.52.37029.0`。导入清单和逐项输出见 `target/tmp/tinker-execute-engine/packaged-execute/`。干净目标机的运行库前置条件仍待核对。本机 D 盘验收前可用约 33.47 GB，距 32 GB 停线约 1.47 GB。此前 Windows Artisan 标准 Release 在编译阶段触线，本轮保留该条目，待具备足够磁盘余量后复验。

Linux AMD64 Debian Bookworm 容器从固定提交 `4e25597f6` 使用 Rust 1.95.0、`standalone tinker` 和标准 Release 构建真实 Artisan，耗时 7 分 52 秒。使用上游 Evcxr 0.21.1 通过 `workspace_acceptance.py`，覆盖默认工作区的本地 Cargo 补丁、预载、两次历史各保存一条，以及正常退出和引擎缺失时的清理。构建和行为日志见 `target/tmp/tinker-linux-default-4e25597f6/` 的 `build.log`、`workspace.log` 和 `evidence/`。

同一 Linux Release 制品通过 `artisan tinker --engine … --plain` 的默认工作区接入隔离应用适配层。不同输入分别验证容器与 Facade 的单例身份、计数 1 和 2，以及开启事务、保存 Eloquent 模型、提交和重新读取。独立只读 SQLite 连接确认完整性为 `ok`，模型表只有一条 `draft` 记录，触发器只记录一次 INSERT。进程返回 0，临时工作区已清理。验收使用用户预载和独占的求值编译缓存，含冷编译约 6 分 56 秒。脚本和证据见同目录的 `verify-default-model.py`、`model-build.log` 和 `model-evidence/`。Windows 默认工作区模型、正式应用适配入口和三语用法仍待验收。

## 正式交付与验收

2026-12-25 开发基准 `4f307f7a6`。可选扩展公开 `Session::boot` 与 `Session::run`。会话启动一次应用，在同一 Tokio 运行时与应用容器内执行多段输入。应用骨架公开 `app::User`，教程采用 Evcxr 的 `:dep` 与 Rust 的显式导入。以应用自己的 `app::create` 启动时使用正式应用装配。Windows x64 与 Rust 1.99.0 经守卫执行应用 `tinker_session` 和扩展 `session_keeps_configuration_between_inputs_and_isolates_applications`，各一项通过。应用回归在独立入口用同一会话跨两次调用写入 SQLite 并通过公开模型读回，扩展回归验证会话内配置保留及两个应用之间的隔离。真实 Evcxr、终端信号和标准 Release 归集中验收。[固定 Evcxr 求值机制](https://github.com/evcxr/evcxr/blob/v0.21.1/evcxr/HOW_IT_WORKS.md) · [应用开发者用法](../../../docs/zh-Hans/digging-deeper/artisan.md#tinker)

Windows 原生补验使用 `207a65eb9` 的隔离快照和当前命令允许清单改动，Rust 1.95.0 以低优化 Release 构建 Artisan。构建中触及 32 GB 停线，守卫以状态 75 退出。清理复查仍检测到其他 Cargo 进程，需等其退出后由守卫持锁清理，再复跑。证据见 `target/tmp/tinker-allowlist-win/` 的 `revision.txt`、`artisan-build.log` 与 `disk-recovery.log`。

默认工作区模型事务的[复跑入口](../../../vendor/openrust-tinker/tests/README.md)已纳入扩展。用仓库内脚本和适配层从同一 Linux AMD64 Release 制品复跑通过。证据位于 `target/tmp/tinker-linux-default-4e25597f6/tracked-model-evidence/`，包含 Artisan 输出和 SQLite 审计数据库。

命令允许清单候选沿用固定 Laravel Tinker 的默认项和追加配置，以 Rust 的注册名称替代 PHP 类引用。候选通过 `call_artisan` 在当前应用内派发，以完整注册名称核对清单和命令表。三语站点构建与 12 组浏览器检查通过。Linux 实际求值在 Docker BuildKit RPC 断开后退出 1，未导出夹具退出码与 SQLite 证据。同一时段 C 盘可用 0 字节，D 盘约 32.89 GB。恢复 Docker 后复跑 `target/tmp/tinker-linux-default-4e25597f6/` 中的 `tracked-model.Dockerfile`，核对 `command-evidence` 的退出码、输出及数据库，本批待验收后提交。 [Laravel Tinker 固定命令实现](https://github.com/laravel/tinker/blob/v3.2.0/src/Console/TinkerCommand.php)

复查时 C 盘仍为 0 字节，Docker Engine 的版本接口返回 HTTP 500。夹具已补 `cache:table` 对照，普通 Artisan 应能按别名读取 `make:cache-table` 的帮助，Tinker 应拒绝同一别名，即使配置误将其列入。夹具已同步到隔离快照，Rust 格式和 Python 语法检查通过，运行结果待 Docker 恢复后确认。

用现存 Windows x64 Artisan 调用 `artisan cache:table --help`，返回 0 并显示完整命令 `artisan make:cache-table`，确认该别名可作为正常派发的对照。日志见 `target/tmp/tinker-linux-default-4e25597f6/windows-alias-baseline.log`。Tinker 的拒绝路径仍待候选构建后的实际求值。

命令夹具补齐配置类型错误、`--raw --quiet` 的输出抑制及不存在命名空间时的标准错误与退出码 1。已用现存 Windows Artisan 复核后两条常规命令行为，见 `target/tmp/tinker-linux-default-4e25597f6/windows-command-forwarding-baseline.log`。隔离快照与候选代码通过 SHA-256 核对。当前 Docker Engine 仍返回 HTTP 500，C 盘可用为 0 字节，候选入口的实测待恢复。

Docker 重装期间，在 Windows 原生隔离快照启动了 Tinker 命令夹具。构建触及 D 盘 32 GB 停线，守卫以状态 75 退出。RustRover 的 Cargo 检查仍持有项目构建资源，守卫复查时暂时无法持锁清理。待相关进程退出后用守卫清理，再复跑命令夹具和默认工作区验收。构建日志见 `target/tmp/commit-review-48d8d6dbb/tinker-command.log`。

磁盘空间恢复后，Windows x64 使用 Rust 1.95.0 成功构建启用 Tinker 的 Artisan。命令夹具独立在原生应用进程中执行通过，覆盖允许清单、配置错误、别名和缩写拒绝、参数、输出及退出码转发。通过真实 Artisan 和 Evcxr 0.21.1 运行默认工作区时，容器单例保持同一身份且 SQLite 写入提交后读回 `draft`，但 `call_artisan("env", …)` 在引导时因缺少 Artisan 注册作用域而失败，完整脚本未通过。将闭包注册访问移到非泛型函数后复跑仍有同一错误，已撤回该试验修改。待定位求值进程的注册作用域差异并复跑。证据见 `target/tmp/commit-review-48d8d6dbb/model-evidence/` 与 `model-fixed-evidence/`。

Artisan 现由应用创建时绑定的入口派发命令，使跨片段求值时的命令注册与应用回调使用同一动态库中的作用域。Windows x64 原生回归和真实 Evcxr 0.21.1 默认工作区验收均通过。夹具验证了默认命令和应用闭包命令、完整注册名称及别名限制、配置错误、输出和退出码转发。跨片段单例和 SQLite 事务通过，独立只读连接确认完整性为 `ok`，模型和审计表各写入一条记录，退出后临时工作区已清理。日志见 `target/tmp/commit-review-48d8d6dbb/` 下的 `tinker-command-dispatch.log`、`tinker-model-dispatch.log` 与 `model-dispatch-evidence/`。

1. 用独立可选包接入 Artisan 注册与配置。应用提供最小的可导入模型、服务和启动入口，保持现有二进制入口职责。无须自建 Rust 求值器、反射系统或第二套容器。
2. 用真实 `./artisan tinker` 验证安装、进入和退出、用户 Rust 代码、会话变量、实库模型读写、跨片段单例与 Facade 身份、历史写入次数、命令允许清单和别名排除。允许清单限制控制台命令入口，任意 Rust 代码按本地开发者权限运行。
3. 核对编译错误后的继续输入、panic、Ctrl+C、执行进程重启和变量状态，验证数据库副作用不会被自动重放。验证默认应用、生成项目、依赖补丁和部署产物边界。记录首启与热会话延迟，待验的平台单列。
4. 同步英、简中、繁中教程和 Artisan 逐节账本。隔离原型只证明上述链路，五节在正式入口通过验收前保留待完成状态。按项目规范验收后单独本地提交，先不推送。

<a id="windows-standard-release-lockfile"></a>

### Windows x64 标准 Release 与求值依赖锁定

2026-12-27，以 `ab14900d3` 的隔离快照叠加本批改动，使用 Windows x64 MSVC 和 Rust 1.99.0。原生 `cargo build --locked --offline --release --features standalone,tinker --bin main` 通过。固定 Evcxr `ace31b6c59c8b1280148424c4e3ee72eb5a71b72` 应用仓库补丁后，以 `cargo build --locked --offline --release -p evcxr_repl --bin evcxr` 构建通过。复核四份上游许可证及可执行文件摘要。应用和引擎的 SHA-256 分别为 `2eeab61fada54738989eee7ce3b1c2fdd72c4aacf4b832ca2ce69280fb7edc83` 和 `1e24fda876d13a806d7af3cc31d35a77729e32abea03f42453031ec06ec35d14`。引擎固定依赖仍有 `ra_ap_hir_def` 的未来不兼容提示。

模型入口首次离线启动时，空求值和临时依赖探测改写了复制的锁文件，Cargo 随后尝试下载 `clap_derive` 4.6.9，应用锁定的是 4.6.7。新兼容补丁在暂时采用其他依赖图的操作后恢复锁文件副本，实际求值时由 Cargo 解析。两份本地依赖版本的对照中，旧引擎求值得到新版，新引擎沿用应用锁定的旧版。原应用锁文件摘要一致。

实际 Release 引擎和 Artisan 各通过 10 种单次求值。`workspace` 通过两次预载、历史、引擎缺失及清理。两次独立会话约各 9 秒。完整锁定补丁的制品通过 ConPTY，真正的 `CTRL_C_EVENT` 中断已开始的长求值，返回提示符，更换执行进程，随后输入执行成功且在历史中恰好一次。`:quit` 退出 0，相关进程均结束。另用 `c0f3ffe41` 轻量 ZIP 对照关闭状态，实际命令拒绝且没有创建工作区。启用制品从实际 `list` 和 `help` 显示已注册命令及四个公开选项。

Windows 模型夹具采用 `rlib`，符合该平台已验的应用库形态。真实 Artisan 加载应用后，分次求值核对容器和 Facade 单例、命令允许清单、SQLite 事务写入与回读、只读完整性检查及临时工作区清理。兼容引擎解析得到锁定的 `clap_derive` 4.6.7 与 `mago-text-edit` 1.23.0，原应用锁文件内容一致。独立 Cargo 目标共发现 4 项，本机分两轮实测通过，验收目标的格式和严格 Clippy 通过。SQLite 的访问冲突及修复见[框架数据库账本](../audits/02-04/README.md#sqlite-native-connection-owner)。

恢复调用者的普通 Windows `PATH` 后，旧引擎因求值子进程找不到 Rust 动态标准库而报 `LoadLibraryExW failed`。兼容补丁从实际编译器取得动态库目录，只扩充求值子进程的搜索路径。更新引擎的标准 Release SHA-256 为 `daa9ba3b5a5cae19e43fc2bc62780f87790a3ce868925cbd132108b714b417dc`。真实 Artisan 在普通 `PATH` 求值得到 42，退出 0 并清理工作区。同一引擎复验 ConPTY 中断、求值进程更换及历史保存通过。Windows Cargo 夹具现直接使用调用者的库搜索路径。见 `tinker-native-path.log` 与 `tinker-native-path-fixed.log`。

完整日志、ConPTY 输出、旧版对照以及保存的制品位于 `target/tmp/artisan-db-sqlsrv/rc-ab14900d3/`。原生信号证据为 `tinker-conpty-enabled-evidence/`，依赖对照为 `tinker-lock-app-probe.log`，可选开关为 `tinker-feature-discovery-retry.log`。`tinker-lock-pe-imports.log` 确认两个制品都是 x64 PE，导入 `VCRUNTIME140.dll` 及 Windows UCRT。本机运行库版本为 `14.52.37029.0`。`evcxr-locked-license-graph.log` 核对了 Windows 目标的 240 项依赖及构建依赖许可声明，`evcxr-locked-archives.json` 核对其中 238 份注册表归档的锁定摘要。正式分发的目标平台和随附许可按 [REL-V01 分发条件](../audits/rel-v01-distribution.md#rel-v01-p0-12-approval)继续核对。

冻结候选 `5af36abe76733f0b9448770d2e0fbc41e2f03be9` 使用 Rust 1.99.0 重新构建同一 Windows x64 标准 Release。`main.exe` 的 SHA-256 为 `24703ed5becc6c5be2d89a0edc4befb552dca4342a13baeb3fc47f615e5903f8`。`cargo test --locked --offline --release --features standalone,tinker --test tinker_session` 通过公开应用模型的写入和读回。独立验收目标 `tinker_runtime` 发现并执行全部 4 项，通过原生求值、默认工作区与跨输入事务，独立目标的格式及严格 Clippy 通过。Release 实际入口以普通 `PATH` 求值并清理工作区，ConPTY 再次通过 Ctrl+C、子进程更换及历史记录。日志和制品保存在 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/`，对应 `tinker-windows-release.log`、`tinker-native-conpty.log` 和 `tinker-release-artifact/`。
