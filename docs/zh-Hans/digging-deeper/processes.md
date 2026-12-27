# 进程

## 运行进程 {#running-processes}

使用 `openrust::process::Process::new(["git", "status"])` 或 `process::run(["git", "status"])` 传入字面参数。`Process::shell` 接收显式 Shell 脚本。Builder 相对路径以应用根目录为基准，支持 `env`、`envs`、`without_inheriting_env`、`on_output` 和结果的 `ensure_successful()`。现有门面可通过 `openrust::support::facades::Process` 使用。字符串命令通过平台 Shell 运行。参数需要按原样传入时，使用参数数组。应用外使用 `openrust::process::Factory`。下面的示例使用 Unix Shell。

```rust
use openrust::{process::Factory, time::ToSpan};

let processes = Factory::new();
let result = processes.command(["/bin/sh", "-c", r#"printf '%s' "$MODE""#])
    .env([("MODE", "test")])
    .timeout(2.seconds())
    .run()
    .await?
    .throw()?;
assert_eq!(result.output(), b"test");
```

用 `path` 设置工作目录，用 `env` 和 `remove_env` 增删环境变量，用 `input` 发送字节。默认超时为 60 秒。`idle_timeout` 限制无输出的时间，`forever` 取消总超时。`exit_code` 可读取非零退出码，`throw` 可将其转换为错误。

`timeout` 和 `idle_timeout` 均支持 `5.minutes()` 和 `30.seconds()` 等原生时间区间。零或负时长关闭相应时限。测试中的进程记录通过 `timeout()` 和 `idle_timeout()` 返回可选精确时长以进行断言。

## 异步运行 {#running-asynchronously}

原生进程完成时发出包含程序名、退出码及耗时的 Debug 跟踪事件。事件省略命令参数。

原生进程错误保留 `run`、`start`、`wait` 和 `stop` 的消费者调用位置。请在应用作用域内执行原生构建器。

原生输出流和回调在跨次读取时保留完整的 UTF-8 字符，流结束时交付剩余的不完整字节序列。最终结果保留原始字节。

原生进程构建器的 `quietly()` 不保留最终输出，同时仍向输出回调或流交付数据块。空闲时限继续根据实际输出计算。启动失败保留原始 I/O 错误，并附带命令及工作目录上下文。

原生 `ProcessResult` 提供命令行、可选的退出码、通过 `output()` 和 `error_output()` 读取的文本，以及通过 `output_bytes()` 和 `error_output_bytes()` 读取的原始字节。进程被信号终止时没有退出码。执行失败时，`ensure_successful()` 返回包含结果的 `ProcessFailed`。超过执行时限时，可将应用错误向下转换为 `ProcessTimedOut`，读取已捕获的结果、时限及是否为空闲超时。Factory 和门面消费者使用 `FactoryProcessResult`，保留命令及字节输出方法。

只需要最终结果或 `on_output` 回调时，使用 `run()`，它不会额外缓存一份输出流。需要自行读取输出块时，使用 `start()`。

原生 `Process::start()` 返回 `RunningProcess`。可通过 `chunks()` 一次性取得输出流，或用 `wait_until` 消费数据块直到满足条件。输出流包含剩余的数据块，最终结果仍保留全部捕获的输出。实际子进程退出后仍可读取其进程 ID。进程替身的 `id()` 返回 `None`。

主进程退出后，原生接口最多再读取 100 毫秒的输出。后台子进程可以继续运行，继承的管道不会让 `wait()` 无限等待。调用 `wait()` 或 `stop()` 时会立即释放尚未取走的输出队列。已经通过 `chunks()` 取出的流、`on_output` 回调和最终结果的输出捕获设置不受影响。

```rust
use openrust::{process::Process, stream::StreamExt};

let mut process = Process::new(["git", "status"]).start()?;
let mut chunks = process.chunks();
while let Some(output) = chunks.next().await {
    print!("{}", output.text());
}
let result = process.wait().await?.ensure_successful()?;
```

在 Unix 上使用 `signal(openrust::console::Signal::Terminate)` 发送终止请求。原生句柄也支持带宽限时间的 `stop`。释放句柄会取消进程。

用 `start` 获取运行中的进程句柄。可读取 `output` 和 `error_output`，或通过 `latest_output`、`latest_error_output` 取得未读取的字节。`start_with_output` 对每个可用的 stdout 或 stderr 数据块调用回调。用 `wait` 等待结果，或用 `stop` 请求终止，宽限期结束后强制终止。运行中的进程或进程池的 `stop` 接受原生时间值，例如导入 `openrust::time::ToSpan` 后使用 `1.second()`。macOS 和 Linux 会在完成、超时或取消时清理进程组。

用 `pool` 和 `concurrently` 并行运行命名子进程。`pipe` 把每一步成功进程的 stdout 作为下一步输入，遇到失败时停止。

### 等待输出 {#waiting-for-output}

对捕获输出的进程调用 `wait_until`，会逐块接收 stdout 和 stderr，直到谓词匹配。匹配时返回 `true`，进程先退出时返回 `false`。再次等待时从未读片段继续，匹配可能跨块的标记时应累积字节。用 `wait` 获取最终退出码，或用 `wait_with_output` 观察剩余片段。超时可通过 `Error::result()` 读取已捕获的结果。

```rust
use openrust::{process::OutputStream, support::facades::Process};
use std::time::Duration;

let mut process = Process::command("printf 'ready\n' >&2; sleep 0.1; printf 'done'")?
    .timeout(Duration::from_secs(3))
    .start()?;
let mut diagnostic = Vec::new();
let ready = process.wait_until(|stream, chunk| {
    if stream == OutputStream::Stderr {
        diagnostic.extend_from_slice(chunk);
    }
    diagnostic.ends_with(b"ready\n")
}).await?;
assert!(ready);
assert_eq!(process.wait().await?.output(), b"done");
```

### 连接控制终端 {#tty}

在 Unix 上，`tty(true)` 将三个标准流连接到控制终端。输入和输出直接经过终端，进程没有输出缓冲，也不调用输出回调。应用没有控制终端时返回 `Error::TtyUnavailable`。`tty(false)` 恢复普通捕获模式。

附着进程加入终端的前台进程组。终止操作作用于直接子进程。Unix 捕获模式的进程继续使用独立进程组并按组清理。

```rust
use openrust::support::facades::Process;

let result = Process::command("test -t 0 && test -t 1 && test -t 2 && printf 'terminal ready\n'")?
    .tty(true)
    .run()
    .await?
    .throw()?;
assert!(result.output().is_empty());
```

### 数值信号 {#numeric-signals}

在 Unix 上可通过 `Signal::Raw` 向运行中的进程发送平台信号编号。运行下例前，将 `PROCESS_EXAMPLE_SIGNAL` 设为本机 `SIGUSR1` 的数值。

```rust
use openrust::{process::Signal, support::facades::Process};
use std::time::Duration;

let number: i32 = std::env::var("PROCESS_EXAMPLE_SIGNAL")?.parse()?;
let mut process = Process::command(
    "trap 'printf caught; exit 6' USR1; printf ready; while :; do sleep 0.02; done",
)?
.timeout(Duration::from_secs(4))
.start()?;
assert!(process.wait_until(|_, bytes| bytes == b"ready").await?);
process.signal(Signal::Raw(number)).await?;
let result = process.wait().await?;
assert_eq!(result.exit_code(), 6);
assert_eq!(result.output(), b"readycaught");
```

## 测试 {#testing}

原生进程及其调用记录的 `Debug` 表示包含命令、工作目录、超时时限和环境变量名称，省略环境变量值和输入字节。

在应用上下文中保留 `process::fake()` 返回的句柄，在其存续期间执行待测代码。替身记录调用，默认对未匹配的命令返回空的成功结果，释放时恢复外层替身。首个匹配模式生效。参数数组的模式匹配及精确断言使用带 Shell 引号的命令行。

```rust
use openrust::process::{self, Process};

let processes = process::fake()
    .with("import *", process::result().output("finished").exit_code(0))
    .with("status", process::sequence(["pending", "ready"]))
    .prevent_stray_processes();
let result = Process::new(["import", "data.csv"]).run().await?;
assert!(result.successful());
processes.assert_ran_where(|invocation| invocation.arguments().len() == 1);
processes.assert_ran("import data.csv");
```

使用 `timed_out()` 模拟执行超时，使用 `failed_to_start(kind)` 模拟启动失败。序列耗尽后返回错误。各应用实例的调用记录彼此独立。

fake 和调用记录属于各自的工厂。用 `prevent_stray_processes(true)` 使未匹配的调用在启动可执行文件前失败。

```rust
use openrust::process::Factory;

let processes = Factory::new();
processes.fake_command("deploy *", Factory::result("deployed", "", 0));
processes.prevent_stray_processes(true);
let result = processes.run(["deploy", "preview"]).await?;
assert!(result.successful());
processes.assert_ran(|process, _| process.command == ["deploy", "preview"].into());
```

### 模拟进程脚本 {#scripted-fakes}

用 `Factory::describe()` 描述模拟进程的 ID、按顺序出现的输出行、`running()` 返回 true 的检查次数及退出码。将构建后的结果注册到 `fake_command` 或模拟序列。等待时按顺序播放输出，信号记录在模拟进程本地。

```rust
use openrust::process::{Factory, OutputStream, Signal};

let processes = Factory::new();
processes.fake_command("worker", Factory::describe()
    .id(321)
    .runs_for(2)
    .error_output("ready")
    .output("finished")
    .exit_code(0)
    .result());
processes.prevent_stray_processes(true);

let mut worker = processes.start("worker")?;
assert_eq!(worker.id(), Some(321));
assert!(worker.wait_until(|stream, bytes| stream == OutputStream::Stderr && bytes == b"ready\n").await?);
worker.signal(Signal::Terminate).await?;
assert!(worker.has_received_signal(Signal::Terminate));
assert_eq!(worker.wait().await?.output(), b"finished\n");
```


## 顺序断言

调用 `assert_nothing_ran()` 要求当前没有调用记录。`assert_not_ran(|process, result| ...)` 要求没有记录符合条件。`assert_ran_in_order(&[&first, &second])` 同时检查调用总数与顺序；每个谓词接收 `&RecordedProcess` 和 `Option<&FactoryProcessResult>`，失败的模拟操作可能没有结果。预期不符时断言 panic。在应用作用域内也可通过 `Process` Facade 调用这些方法。
