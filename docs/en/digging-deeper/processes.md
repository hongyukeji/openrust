# Processes

## Running processes {#running-processes}

Use `openrust::process::Process::new(["git", "status"])` or `process::run(["git", "status"])` for literal arguments. `Process::shell` accepts an explicit shell script. The builder resolves relative paths from the application root, supports `env`, `envs`, `without_inheriting_env`, `on_output` and `ensure_successful()` on the result. The existing facade is available as `openrust::support::facades::Process`. A command string runs through the platform shell. Pass an argument array when values should be passed literally. Outside an application, use `openrust::process::Factory`. The example below uses a Unix shell.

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

Set the working directory with `path`, add or remove environment variables with `env` and `remove_env`, and send bytes with `input`. The default timeout is 60 seconds. `idle_timeout` limits the time without output and `forever` removes the total deadline. Nonzero exit status is available through `exit_code`. Call `throw` to turn it into an error.

Both `timeout` and `idle_timeout` accept native time spans, such as `5.minutes()` and `30.seconds()`. Zero or negative durations disable the corresponding deadline. Recorded processes expose `timeout()` and `idle_timeout()` as optional exact durations for testing assertions.

## Running asynchronously {#running-asynchronously}

Native process completion emits a debug tracing event containing the program, exit code and elapsed time. Arguments are omitted from this event.

Native process errors retain the consumer's call location for `run`, `start`, `wait` and `stop`. Execute the native builder in an application scope.

The native output stream and callback preserve complete UTF-8 characters across reads. Any incomplete final byte sequence is delivered when its stream ends. The result retains the original bytes.

With the native process builder, `quietly()` discards retained output while still delivering chunks to an output callback or stream. Idle deadlines continue to track actual output. Launch errors preserve the original I/O error with the command and working directory as context.

Native `ProcessResult` exposes the command line, an optional exit code, output text via `output()` and `error_output()`, and the original bytes via `output_bytes()` and `error_output_bytes()`. A signal-terminated process has no exit code. `ensure_successful()` returns a `ProcessFailed` containing the result on failure. When execution exceeds a deadline, downcast the application error to `ProcessTimedOut` to inspect the captured result, the limit and whether it was an idle timeout. Factory and facade consumers use `FactoryProcessResult`, which retains the command and byte-oriented methods.

Use `run()` when you only need the final result or an `on_output` callback. It does not queue a separate stream of chunks. Use `start()` when you need to read chunks yourself.

The native `Process::start()` returns a `RunningProcess`. Take its output stream once with `chunks()`, or use `wait_until` to consume chunks until a predicate matches. The stream contains the remaining chunks and the final result retains all captured output. The process ID remains available after the child exits. A faked process returns `None` from `id()`.

After the main process exits, the native API drains remaining output for up to 100 ms. Background descendants can keep running, but inherited pipes no longer hold up `wait()` indefinitely. Calling `wait()` or `stop()` immediately releases the unread chunk queue unless you already took it with `chunks()`. This does not disable `on_output` or change whether the final result captures output.

```rust
use openrust::{process::Process, stream::StreamExt};

let mut process = Process::new(["git", "status"]).start()?;
let mut chunks = process.chunks();
while let Some(output) = chunks.next().await {
    print!("{}", output.text());
}
let result = process.wait().await?.ensure_successful()?;
```

On Unix, use `signal(openrust::console::Signal::Terminate)` to send a termination request. The native handle also supports `stop` with a grace period. Dropping the handle cancels the process.

Use `start` to get a live handle. Inspect `output` and `error_output`, or use `latest_output` and `latest_error_output` for unread bytes. `start_with_output` invokes a callback for each available stdout or stderr chunk. Use `wait` for the result, or `stop` to request termination and force it after the grace period. Pass a native time value such as `1.second()` (import `openrust::time::ToSpan`) to `stop` on a running process or process pool. On macOS and Linux the process group is cleaned up on completion, timeout, or cancellation.

Run named children together with `pool` and `concurrently`. `pipe` passes each successful child’s stdout as input to the next command and stops on failure.

### Waiting for output {#waiting-for-output}

Call `wait_until` on a captured process to receive stdout and stderr chunks until a predicate matches. It returns `true` on a match and `false` if the process exits first. A subsequent wait continues with unread chunks. Match using an accumulator when a marker can span chunks. Call `wait` to obtain the final exit code, or `wait_with_output` to observe the remaining chunks. A timeout carries the captured result through `Error::result()`.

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

### Attaching to a terminal {#tty}

Use `tty(true)` to attach all three standard streams to the controlling terminal on Unix. Terminal input and output go directly to the terminal. A process started this way has no buffered output and does not invoke output callbacks. Applications without a controlling terminal receive `Error::TtyUnavailable`. `tty(false)` restores regular capture.

The attached process shares the terminal’s foreground process group. Termination targets the direct child. Captured Unix processes retain their separate group and group cleanup.

```rust
use openrust::support::facades::Process;

let result = Process::command("test -t 0 && test -t 1 && test -t 2 && printf 'terminal ready\n'")?
    .tty(true)
    .run()
    .await?
    .throw()?;
assert!(result.output().is_empty());
```

### Numeric signals {#numeric-signals}

Use `Signal::Raw` to send a platform-specific Unix signal number to the active process. Before running the example, set `PROCESS_EXAMPLE_SIGNAL` to the host’s numeric value for `SIGUSR1`.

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

## Testing {#testing}

The `Debug` representation of a native process and its recorded invocation includes the command, working directory, deadlines and environment variable names. Environment values and input bytes are omitted.

Within an application scope, retain the handle returned by `process::fake()` while exercising the code under test. It records invocations, returns an empty successful result for unmatched commands by default, and restores any enclosing fake when dropped. The first matching pattern wins. Patterns and exact assertions use the shell-quoted command line for argument arrays.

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

Use `timed_out()` to simulate an execution timeout and `failed_to_start(kind)` for a launch failure. A sequence returns an error when exhausted. Separate application instances have independent recordings.

Fakes and recorded invocations belong to a single factory. Use `prevent_stray_processes(true)` to fail unmatched calls before launching an executable.

```rust
use openrust::process::Factory;

let processes = Factory::new();
processes.fake_command("deploy *", Factory::result("deployed", "", 0));
processes.prevent_stray_processes(true);
let result = processes.run(["deploy", "preview"]).await?;
assert!(result.successful());
processes.assert_ran(|process, _| process.command == ["deploy", "preview"].into());
```

### Scripted fake processes {#scripted-fakes}

Build a scripted fake with `Factory::describe()`. Specify an ID, ordered output lines, the number of checks for which `running()` reports true, and an exit code. Register the built result with `fake_command` or a fake sequence. Waiting plays the ordered lines and records signals locally.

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


## Ordered assertions

Call `assert_nothing_ran()` before any simulated invocation to require an empty record. `assert_not_ran(|process, result| ...)` rejects any matching record. `assert_ran_in_order(&[&first, &second])` requires exactly that many records in that order; each predicate receives `&RecordedProcess` and `Option<&FactoryProcessResult>`. A failed simulated operation may have no result. Each assertion panics when its expectation is violated; use the same methods on the `Process` facade inside an application scope.
