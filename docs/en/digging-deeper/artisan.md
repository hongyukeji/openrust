# Artisan Console

A hand-written Clap command implements `console::Command` with `async fn handle(self, console: &mut Console<'_>) -> openrust::Result<u8>`. Use `Commands::add` to register it. Existing dynamic commands that implement `definition` and borrow `self` must import `console::ArtisanCommand` instead.

`console::commands().get_bin_name()` returns `app` outside dispatch, `artisan` during ordinary dispatch, or the configured name for a single-command tool. A struct command handler can return `()`, `u8`, `openrust::Result<()>` or `openrust::Result<u8>`. `CommandResult` maps unit success to zero and preserves explicit exit codes and errors.

Within an application scope, `openrust::console::commands()` returns an independent Clap definition. Before Artisan initializes it includes built-in and static commands. After initialization it also includes dynamically registered commands. Use `find_subcommand("route:list")` to look up a command without running it.

Use `builder.with_commands(|commands, _| { commands.add::<PublishPost>(); })` to register a command struct. Callbacks run in declaration order after startup configuration is finalized. For dynamic registration during Artisan initialization, use `with_artisan_commands`.

Derive `clap::Parser` on a command struct, annotate its inherent `impl` with `#[openrust::console::command]`, and define `async fn handle(self)`. Register it with `builder.with_services(|r| { r.commands().add::<PublishPost>(); })`. Each invocation parses a fresh value. The handler can also take `&mut Console` and injected services.

Use `registrar.commands().discover(env!("CARGO_CRATE_NAME"))` to discover only command functions. Repeated discovery of the same crate in one application has no effect. Application boot checks these static definitions without starting Artisan. Dynamic registrations are checked when Artisan initializes.

Artisan discovers command functions before running application command callbacks. An explicit registration can replace a discovered command with the same name. Two functions discovered in the same crate must have distinct command names. Artisan checks the final Clap definitions before caching the registry.

Artisan reserves `-q/--quiet`, `-v/--verbose` and `-n/--no-interaction`. Commands and nested subcommands inherit them. Remove conflicting local argument IDs, flags and aliases before registering a command.

Verbosity adds up across the invoked command path: `artisan -v reports export -vv` selects debug output. Combining quiet and verbose at different levels is an argument error. `Input::option("verbose")` reports whether the total is positive; native Clap counts are local to each level.

Use `openrust::console::command_span(&context)` to retrieve the command span from a captured application context, even inside a child span. Outside a command or in a command marked `long_running` or `with_ticks`, it returns a disabled span.

When a reader closes the console pipe early, Artisan exits with status 141 without reporting an exception. Call `ensure_written()` to handle a pending write failure once. A broken pipe from a child process is still a command failure.

## Introduction {#introduction}

The Console Kernel [boots the application](../architecture-concepts/lifecycle.md) before dispatching an Artisan command. The skeleton’s command listing and help run without an HTTP listener or a database connection.

```sh
./artisan list
./artisan list cache --format=json --short
./artisan help list
./artisan list --help
./artisan inspire
```

Running `./artisan inspire` prints a randomly selected quote and its author, then exits with status 0.

In a color terminal, the quote appears in bold and the attribution in gray. Redirected output is plain text by default. Use `--ansi` to force styles or `--no-ansi` to disable them.

On Windows, use `artisan.bat`. The compiled application accepts the same commands through `main artisan`.

Listing and help exit with status 0. An unknown command exits with status 1. An invalid option or a missing required argument exits with status 2. A `Planned` entry has help and exits with status 1 when invoked. An enabled extension can replace a placeholder or add its own commands to the list.

Artisan discovers functions marked with `#[command]` in compiled application modules. The generator updates each relevant `mod.rs`. Declare hand-written modules with `mod`.

The example in `app/console/commands/inspire.rs` receives `Inject<Inspiring>`. Run `./artisan inspire` to print a quote. Its schedule is off by default. Uncomment the example in `app/console/mod.rs` to run it hourly.

`Application::handle_command` calls the Console Kernel’s `handle` and `terminate` methods. After boot, the kernel loads deferred providers and registers the command catalog, built-in commands and application commands before dispatch.


### Application summary {#application-summary}

Run `./artisan about` for the application and framework versions, environment, configuration cache state, and configured database connection, cache store, session driver, and queue connection. The summary reads loaded configuration and does not connect to those services or display credentials. Use `./artisan about --json` for scripts.

### Run Artisan in Docker {#artisan-in-docker}

From the application directory, use the same [Docker Compose configuration](../getting-started/deployment.md#docker-deployment) for HTTP and Artisan. Use `exec` while the application container is running. Use a one-off `run` when you only need command help and the application is stopped.

```sh
docker compose --env-file .env -f docker/docker-compose.yml exec -T app /app/main artisan list
docker compose --env-file .env -f docker/docker-compose.yml run --rm --no-deps app artisan help migrate
```

### Interactive Application Shell {#tinker}

The command list shows `pail` and `tinker` only when their respective features are enabled. Enable `pail` for [live log output](../the-basics/logging.md#tailing-log-messages-using-pail) or `tinker` for the interactive application shell. The enabled extension registers the working command.

Enable the optional `tinker` feature to open an Evcxr session. Supply the executable with `--engine` or put it on your PATH. Artisan creates a temporary Cargo workspace using the application's local patches and a copy of its lock file when available. The compatible engine preserves that copy through startup and `:dep` probes, so Cargo can use the application's locked versions when resolving evaluation dependencies.

```sh
cargo run --features tinker --bin main -- artisan tinker --engine /path/to/evcxr
```

The default session reads Evcxr startup files and stores command history in `storage/framework/tinker`. Run one default session at a time for an application. To use your own workspace, pass `--workspace` with a directory containing a `Cargo.toml` that lists `eval` as a member, plus `eval` and `config` directories. Use `--plain` for line-based standard input.

To use the skeleton's models and services, load the application and Tinker crates in the Evcxr prompt. Replace the example paths with the absolute paths in your checkout. Run the migrations first if you want to query `User`.

```text
:dep app = { package = "openrust", path = "/path/to/openrust", features = ["tinker"] }
:dep openrust_tinker = { package = "openrust-tinker", path = "/path/to/openrust/vendor/openrust-tinker" }
use app::User;
let session = openrust_tinker::Session::boot(app::create)?;
let count = session.run(|| async { User::query().count().await })??;
count
```

Keep `session` across inputs to reuse the same application and runtime. Import other public application types explicitly, using Rust's `use ... as ...` for aliases.

From Rust code running in a booted application's scope, use `openrust_tinker::call_artisan("env", &[], &mut output).await`. The helper returns the command's exit status and writes to the supplied console output. The default allowlist covers the registered commands among `clear-compiled`, `down`, `env`, `inspire`, `migrate`, `migrate:install`, `optimize`, and `up`. Add full registered names to the `tinker.commands` configuration array to allow more commands. The helper rejects abbreviations and aliases. The allowlist applies to this helper. Rust code evaluated by Tinker runs with your local permissions.

Use `--execute '21 * 2'` to evaluate once and return the engine's exit status. This option requires an Evcxr build that supports `--execute` and cannot be combined with `--plain`.

Build the compatible engine by applying `vendor/openrust-tinker/patches/evcxr-0.21.1.patch` from your OpenRust checkout to the pinned Evcxr source. Run `cargo build --locked --release -p evcxr_repl --bin evcxr` in the Evcxr checkout, then pass the resulting `target/release/evcxr` (`evcxr.exe` on Windows) to `--engine`. [Pinned Evcxr source](https://github.com/evcxr/evcxr/tree/ace31b6c59c8b1280148424c4e3ee72eb5a71b72)

On Windows, the compatible engine locates the active Rust toolchain's dynamic libraries for the evaluation process. On Linux, if Evcxr reports that a generated library cannot load `libstd`, add the active Rust toolchain's library directory before starting the console.

```sh
export LD_LIBRARY_PATH="$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
```

## Source and Release Entrypoints {#source-and-release-entrypoints}

The source `artisan` script changes to the application directory and forwards its arguments unchanged to Cargo. Spaces, empty arguments and non-ASCII text are preserved. The script returns the command's exit status.

A standalone build uses `./main artisan list`, `./main artisan help inspire` or `./main artisan inspire` without Cargo. It finds configuration relative to the executable and works from a different working directory. See [deployment](../getting-started/deployment.md).

Run the compiled `main` without arguments to start the [configured application services](../getting-started/deployment.md#run-services-together). Use `main artisan` to dispatch a console command without starting those services. An unrecognized first argument prints the outer usage and exits with status 2 before creating the application. For Artisan, distinguish an unknown command (1) from a command-line parsing error (2).

In CMD, run `artisan.bat inspire`. In PowerShell, use `.\artisan.bat help inspire --format=json`. The source launcher requires `cargo.exe` on `PATH` and switches to the application directory. Read Artisan's exit code with `%ERRORLEVEL%` in CMD or `$LASTEXITCODE` in PowerShell. For a [standalone Windows release](../getting-started/deployment.md#windows-standalone), use `.\main.exe artisan inspire`.

### Development HTTP Server {#development-http-server}

Use `./artisan serve` to run HTTP on its own. The default address is `127.0.0.1:8000`. Set `SERVER_HOST` and `SERVER_PORT` to change the defaults, or pass `--host` and `--port` for one invocation. With no explicit port, `--tries` limits how many successive ports to try when a port is already occupied. The default is ten additional ports.

```sh
./artisan serve
./artisan serve --host=127.0.0.1 --port=8080 --no-reload
```

The server restarts after changes to the selected environment file and keeps its listening port. Use `--env=local` to select an environment and `--no-reload` to keep the current configuration until you stop the server. Press Ctrl+C to stop. Run the compiled `main` without mode arguments to [start configured services together](../getting-started/deployment.md#run-services-together).

### Exit Codes {#exit-codes}

An output-only closure that returns normally exits with status 0. For typed or fallible commands, return `Ok(0)` for success or `Ok(code)` to set an explicit status. The status is returned by `Artisan::call` and passed to the command-line launcher.

Use `Input::fail` or `CommandIo::fail` with `?` or return the resulting error directly. Artisan stops the command, renders the message through its error component, and returns status 1. `fail_default` uses the current application language. Other `ConsoleError` values still go through exception handling.

```rust
use openrust::console::{ConsoleError, Input, Output};
use openrust::support::facades::Artisan;

fn check_readiness(input: &Input) -> Result<(), ConsoleError> {
    if input.argument("state").and_then(|state| state.as_str().map(str::to_owned)).as_deref()
        != Some("ready")
    {
        input.fail("The job is not ready.")?;
    }
    Ok(())
}

fn register_exit_codes() -> Result<(), ConsoleError> {
    Artisan::command_with("jobs:check {state}", |input: &Input, output: &mut Output| {
        check_readiness(input)?;
        input.io(output).line("Ready");
        Ok(0)
    })?;
    Ok(())
}
```

## Development Processes {#the-dev-command}

Run the registered development processes together from the application directory. The default development server and queue listener use the same compiled executable as Artisan. Node is used only by Node-based entries such as Vite.

```sh
./artisan dev
./artisan dev --tabs
./artisan dev --stream
./artisan dev --inline --timestamps --no-restart
./artisan dev --json
```

Output lines are labelled by process and retain stdout or stderr. `--timestamps` adds UTC times to inline output. `--json` emits one versioned event per line, including process starts, output, exits, retry attempts and a final `done` event.

### Restarting Failed Processes {#restarting-failed-processes}

A process that fails after running for at least one second is retried up to five times with a one-second delay. A process that exits successfully is finished. A process that fails within a second is reported immediately. Disable retries for a run with `--no-restart`, or for the application with `DevCommands::disable_auto_restart()`. Use `DevCommands::with_timestamps()` to enable timestamps by default. The first permanent failure determines the exit code while other processes can keep running.

A usable Unix terminal opens the tabbed view by default. Start in the interleaved view with `--stream`. Redirected output, small terminals, Windows, `--inline`, and `--json` use the inline path. Interactive sessions return status 0 on normal exit, while inline and JSON runs report the first permanent failure.

Use `1`–`9` to select a tab, or focus the sidebar with Tab and use the arrow keys. Press `s` for the stream, `t` for tabs, `f` to filter the stream, `r` to restart the selected tab's process, and `c` to clear the current view. Search with `/`, then use `n` or `N` to move between matches. Use arrows or Page Up and Page Down to scroll logs.

`--buffer-size` and `--stream-buffer-size` control retained lines per tab and in the stream. The defaults are 2,000 and 10,000 lines. The application can configure these through `DevCommands::buffer_size()` and `stream_buffer_size()`, and select its default mode with `tabs()`, `stream()`, or `inline()`.

Press `q` or Ctrl+C to exit. Unix termination signals also request shutdown and allow up to six seconds for child processes to exit. Artisan restores the terminal and prints the retained stream to the corresponding output streams. The optional [Pail command](../the-basics/logging.md#tailing-log-messages-using-pail) can also run independently.

Press Ctrl+C in the Windows console to request shutdown. Each development command runs in its own Windows job. Artisan sends Ctrl+Break to its console process group and releases any remaining descendants when the grace period expires. With `--no-restart`, a failed command also shuts down the other development commands and returns the failure code.

### Listing Development Processes

Use `dev:list` to inspect the application's development process registry. It lists the [HTTP development server](#development-http-server) and queue listener by default. When the application has a `package.json`, it also lists Vite using Bun, pnpm, Yarn, or npm according to the application's lockfile. The list never starts a process. When the optional Pail provider is loaded, `logs` follows with `pail --timeout=0`, before Vite. This is a framework default, so it survives vendor-only exclusion and is removed by `without_default_commands()`. A package or application entry named `logs` can override it.

```sh
./artisan dev:list
./artisan dev:list --json
./artisan dev:list --no-interaction --filter=queue
```

JSON output is also used in non-interactive sessions. `--filter` matches a substring of the name or command. `--except-vendor` and `--only-vendor` filter package entries. A filter with no matches exits with status 1.

### Customizing Development Processes {#customizing-dev-processes}

In the `boot` method of your application service provider, use `openrust::foundation::DevCommands` to register processes. A registration with the same name overrides the default, and application registrations take precedence over package registrations.

```rust
use openrust::{console::ConsoleError, foundation::DevCommands};

fn register_development_processes() -> Result<(), ConsoleError> {
    DevCommands::artisan("serve --port=9000", Some("server"))?.green();
    DevCommands::node("storybook", Some("storybook"))?.blue();
    DevCommands::node_exec("tailwindcss --watch", Some("tailwind"))?.color("#ff6347");
    DevCommands::register("echo ready", Some("ready"))?.yellow();
    DevCommands::only(&["server", "tailwind", "ready"])?;
    DevCommands::except(&["ready"])?;
    Ok(())
}
```

### Filtering Development Processes {#filtering-dev-processes}

The example keeps `server` and `tailwind`. Call the registration function from your service provider’s `boot` method. `only` and `except` are applied together; a process in both lists is excluded.

Use `register` for shell commands and `node` or `node_exec` for package-manager commands. Pass `None` to use the first word of the command as its name. `only`, `except`, `order`, `without_vendor_commands`, and `without_default_commands` customize the application registry. Package registrations are recognized by their Rust caller's source path.

## Command Help and Output Formats {#command-help-and-output-formats}

`./artisan docs` prints a link to the documentation in your application language. Use `./artisan docs routing --lang=en` to look up a page by its short name. When several chapters share a name or the deployment omits `docs/`, use the full path, for example `./artisan docs the-basics/routing route-groups --lang=en`. The second argument is an optional section anchor.

`./artisan help migrate` and `./artisan migrate --help` read the same registered definition. They display arguments, options and descriptions without running the command. Exact command names and aliases take precedence. A unique abbreviation can shorten a complete name or its colon-separated segments.

```sh
./artisan list cache --format=json --short
./artisan help migrate --format=json
./artisan help migrate --format=xml
./artisan help migrate --format=md
```

`list` and `help` accept `txt`, `json`, `xml` and `md`. The text list shows the global options before the command catalog, including when you select a command namespace. Use `list --raw` for just the flat text list. `help --raw` prints the full help as plain text, even when ANSI output is enabled. `list --short` retains names, aliases and implementation status and omits command details. Structured output keeps command and option identifiers stable across locales. Successful help and list commands exit with status 0. Ambiguous and unknown commands exit with status 1. Command-line parsing errors, such as an unknown option or a missing required argument, exit with status 2.

`--quiet` suppresses normal output. `--silent` also suppresses console errors. The global `--no-interaction`, `--ansi`, `--no-ansi`, `--version` and verbosity flags are available in command definitions.

See [Artisan translations](./localization.md#artisan-translations) for language selection and overrides.

### Shell Completion {#shell-completion}

Run the line for your shell from the project root. Initialize `compinit` first in Zsh.

```shell
eval "$(./artisan completion bash)"
source <(./artisan completion zsh)
./artisan completion fish | source
./artisan.bat completion powershell | Out-String | Invoke-Expression
```

Type `./artisan route:l` or `./artisan route:list --ex` and press Tab. The script includes public commands, aliases, and options available when you generate it. Regenerate and reload the script after switching projects, changing commands, or enabling extensions.

## Programmatically Executing Commands {#programmatically-executing-commands}

Call a registered command from an HTTP handler or from another Artisan command with `Artisan::call(name, arguments, &mut output).await`. The call runs within the current application and returns the command's exit code. Unknown commands and invalid arguments return `ConsoleError`. Use a separate `Output` for each invocation to capture stdout and stderr.

```rust
use std::ffi::OsString;

use openrust::{
    console::{ConsoleError, Output},
    support::facades::Artisan,
};

async fn inspire_help() -> Result<(i32, String), ConsoleError> {
    let mut output = Output::default();
    let arguments = ["inspire", "--format=json"].map(OsString::from);
    let status = Artisan::call("help", &arguments, &mut output).await?;
    Ok((status, output.stdout))
}
```

Token arguments preserve literal boundaries, including spaces and empty values. For a complete command string, use `Artisan::call_line`. It parses quotes and escapes in the string and invokes the registered command in the application. Use `Artisan::call_silently(name, arguments).await` to discard both streams and keep the exit code.

#### Passing Array Values {#passing-array-values}

Use `Artisan::call_named` with argument names and option flags. Give an array to an option defined to accept multiple values. The registered command definition still validates the values.

#### Passing Boolean Values {#passing-boolean-values}

Pass `true` or `false` to a Boolean flag. The named API encodes the flag according to its declared action. Unknown or repeated argument keys return an error.

```rust
use openrust::{console::{ConsoleError, Output}, support::facades::Artisan};
use serde_json::json;

async fn send_reports(output: &mut Output) -> Result<i32, ConsoleError> {
    Artisan::call_named(
        "reports:deliver",
        &[
            ("user", json!("Ada Lovelace")),
            ("--id", json!([5, 13])),
            ("--urgent", json!(false)),
        ],
        output,
    ).await
}

async fn send_from_line(output: &mut Output) -> Result<i32, ConsoleError> {
    Artisan::call_line(
        r#"reports:deliver "Ada Lovelace" --id=5 --id=13 --urgent"#,
        output,
    ).await
}
```

### Queueing Artisan Commands {#queueing-artisan-commands}

Prepare a command with `Artisan::queue`. Call `dispatch().await` to send it to the queue and obtain the dispatch result. Specify a destination with `on_connection` and `on_queue`, or use the default connection and its queue.

```rust
use openrust::{
    queue::{DispatchResult, QueueResult},
    support::facades::Artisan,
};

async fn queue_inspire() -> QueueResult<DispatchResult> {
    Artisan::queue("inspire", &[])
        .on_connection("redis")
        .on_queue("commands")
        .dispatch()
        .await
}
```

Start a Worker for the selected destination with `./artisan queue:work redis --queue=commands`. The payload stores the command name and UTF-8 argument tokens as JSON. The Worker resolves the command in its own application, discards its console output and acknowledges a returned exit code, including a nonzero code. Return a `ConsoleError` from the command to use normal queue retries and failure recording.

#### Named arguments for queued commands {#queue-named-commands}

Use `Artisan::queue_named` for named, array and Boolean inputs. At dispatch, Artisan resolves the registered definition and encodes the supplied parameters as the same CLI tokens that the Worker already consumes. Unknown parameter names are reported before dispatch.

For a Redis destination, call `queue_report("redis")` and run `./artisan queue:work redis --queue=commands`. The command is resolved again against the Worker’s application when the job runs.

```rust
use openrust::{
    queue::{DispatchResult, QueueResult},
    support::facades::Artisan,
};
use serde_json::json;

async fn queue_report(connection: &str) -> QueueResult<DispatchResult> {
    Artisan::queue_named(
        "reports:deliver",
        &[
            ("user", json!("Ada Lovelace")),
            ("--id", json!([5, 13])),
            ("--urgent", json!(false)),
        ],
    )
    .on_connection(connection)
    .on_queue("commands")
    .dispatch()
    .await
}
```

## Calling Commands From Other Commands {#calling-commands-from-other-commands}

Use `CommandIo::call` to run a child command with the parent’s current output. Use `call_named` for named arguments, or `call_silently` to discard the child output and keep its exit code. The call inherits the parent’s ANSI, interaction, quiet and verbosity options. Explicit child options take precedence.

Pass any `AsOutput` adapter to `Artisan::call`, including a console section or an application’s wrapper. The base output retains its streams. A selected section receives that invocation’s buffered output. Use `call_captured` to return the exit code and a fresh output buffer together.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError, Output},
    support::facades::Artisan,
};

fn register_nested_commands() -> Result<(), ConsoleError> {
    Artisan::command("reports:prepare", |out| out.stdout.push_str("Preparing\n"))?;
    Artisan::command_with("reports:parent", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let status = io.call("reports:prepare", &[]).await?;
            if status != 0 {
                return Ok(status);
            }
            io.call_silently("reports:prepare", &[]).await?;
            io.line("Ready");
            Ok(0)
        })
    }))?;
    Ok(())
}

async fn capture_report() -> Result<(i32, Output), ConsoleError> {
    Artisan::call_captured("reports:parent", &[]).await
}
```

## Optional Route Installers {#optional-route-installers}

Run these commands from a source checkout to generate the route files and update the module and bootstrap declarations. Then rebuild the application. Existing route files are preserved.

```sh
./artisan install:broadcasting
./artisan install:grpc
```

Use `./artisan install:api` to create and register API routes. It preserves existing routes by default. See [Sanctum installation](../packages/sanctum.md#installation) for the feature flag and migration options. Broadcasting registers `/broadcasting/auth` and requires a driver and channel rules. For gRPC, register Tonic services and set `GRPC_HOST` and `GRPC_PORT` to enable the listener.

The installed `routes/channels.rs` registers `default-channel` as a private channel for authenticated users. Use `./artisan channel:list` after rebuilding to inspect the registered channels.

## Application initialization {#complete-installation}

Run `./artisan list install` to list the installers. Use `install:init` to choose features or `install:full` for the non-interactive [complete preset](../getting-started/installation.md). Prepare MySQL and Redis for the complete preset. Both commands accept `--dry-run`.

In an existing application, use `install:list` for the current build and manifest status, then `install:<extension>` or `uninstall:<extension>` to change a single official extension. See [Managing official extensions](packages.md#managing-official-extensions) for rebuild and queue shutdown steps.

Run `./artisan install:init` in a source checkout (`artisan.bat install:init` on Windows). The wizard reads existing values, asks for application, database, cache, session and queue settings, hides password input and checks connections before saving. Noninteractive use reads the project environment. Current initialization supports SQLite, MySQL/MariaDB and PostgreSQL, local/database/Redis services, and log/SMTP mail plus the built-in SMS providers. Selecting API enables Sanctum. Broadcasting and gRPC add their route registrations when selected. `REVERB_ENABLED` controls whether the installed Reverb package starts its server with the application. Initialization generates missing Reverb credentials when the server is enabled and keeps existing values. The default `--extensions=all` selection uses the standard initialization profile. Use `install:full` to enable every official extension.

```sh
./artisan install:init --dry-run
./artisan install:init
./artisan install:init --no-interaction
./artisan install:init --extensions=api --no-interaction
```

Choose `--extensions=all` (the default and the wizard recommendation), or select `api,broadcasting,reverb,grpc,inertia,passport,fortify,passkeys,socialite,precognition,oidc,sso`. `api` installs Sanctum; `passport` also selects `api`, `passkeys` selects Fortify, `sso` selects OIDC and Fortify, and `reverb` selects broadcasting. A later run can add extensions. Include Reverb if it is already configured. The API `/user` route retains `auth:sanctum`; Passport receives an independent `api` guard. An incompatible existing guard is preserved and reported as a conflict.

Fortify installs actions, its application provider, configuration and migrations. Newly generated initialization configuration uses `views=false` and enables email verification. Existing custom configuration is preserved. Configure your frontend password-reset URL with `ResetPassword::create_url_using`, or supply the named `password.reset` route; headless initialization does not generate frontend screens. Passkeys is enabled when selected. For a new configuration, set APP_URL to an exact HTTPS origin with a domain and no path; HTTP localhost is allowed for development, for example `APP_URL=http://localhost:8000`. HTTP IP addresses fail preflight before any writes. Socialite and OIDC packages are enabled, but provider credentials, registered callbacks, explicit local account binding and application routes remain application configuration. Selecting SSO does not create an identity provider or configure global logout. Precognition is built in: apply `precognitive` to the routes you choose. Installation status and these external prerequisites are reported separately.

Missing `.env` is copied from the example; existing keys and credentials are retained. Missing application keys use `key:generate`. Shared package services publish all selected resources under the source mutex. If selected installers are not compiled into the running program, one bootstrap build loads them; one final build compiles all generated modules before a single normal migration pass. No individual installation command is recursively run. Production requires confirmation or `--force`. Successful initialization tells you to run `cargo run`; it does not start a background server. `--without-migration` reports preparation with migrations pending. `--force` overwrites publishable configuration and scaffolding and permits production migration; it preserves APP_KEY, Passport keys, unrelated application modules and every historical migration. `--dry-run` does not connect, write, lock, build or migrate. Required failures return nonzero, stop dependent steps and retain completed changes for retry. Concurrent source installation fails immediately.

SMTP selection checks connectivity, TLS and authentication using the existing SMTP transport without sending an email. The wizard collects built-in SMS provider credentials; sender identities and business templates remain provider-specific configuration, and no SMS is sent or delivery claimed. Reverb listener and publishing addresses are prompted when enabled; its default mode is embedded. Existing configuration remains the default during the wizard.

Use `--env=acceptance` to initialize `.env.acceptance`; the same environment is forwarded to configuration clearing, key generation and migrations, leaving `.env` unchanged.

## Writing Commands {#writing-commands}

Use `make:command` for a new command file. Define its arguments and options before adding its business logic.

## Generating Commands {#generating-commands}

A destructive command can call `openrust::console::confirm_to_proceed(production, input.matches())?` and proceed only when it returns `true`. Set `production` from the application environment or the command’s confirmation condition. The shared localized prompt defaults to refusal; non-interactive input refuses, and a declared `--force` flag bypasses confirmation.

Generate an asynchronous command function from a source checkout.

```sh
./artisan make:command SendReport
./artisan make:command Reports/ArchiveReport --command=reports:archive
```

The first command writes `app/console/commands/send_report.rs` with the signature `app:send-report`. The second writes a command under the `reports` module and sets its signature explicitly. Use `-f` or `--force` to replace an existing file.

Edit the generated function and rebuild. Run `./artisan app:send-report` or `./artisan help app:send-report`. If a module conflicts with a file or an inline declaration, resolve the conflict before retrying.

To customize the template, create `stubs/console.rs.stub`. Use `{{class}}` for the type name, `{{function}}` for the Rust function identifier and `{{command}}` for the CLI name.

Keep the command attribute on the generated function. Rebuild and restart any long-running processes that need the new command.

### Generating an accompanying test {#generating-an-accompanying-test}

Add `--test` to create a feature test along with the command.

```sh
./artisan make:command SendReport --test
```

The test goes to `tests/feature/console/commands/send_report_test.rs`. Nested command names keep their subdirectories. Declare the test module and run it through Cargo using the [test setup](../testing/getting-started.md#creating-tests). The template starts with the same health check as `make:test`. Add assertions for your command to the generated test.

`--force` allows both generated files to be replaced. If test generation fails after the command is created, Artisan exits with status 1 and keeps the command file. Resolve the reported error and run `./artisan make:test Console/Commands/SendReportTest` to create the test separately.

## Command Structure {#command-structure}

A command type implements `ArtisanCommand`. Build its definition with `CommandDefinition::from_signature` and `with_description`. Artisan uses that same definition to parse input and show help. The `handle` method can resolve typed dependencies through the application container.

```rust
use std::sync::Arc;
use openrust::{
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    contracts::{container::Container, foundation::Application as _},
    foundation::{Application, configuration::ApplicationBuilder},
    support::{ProviderResult, ServiceProvider, facades::Artisan},
};

struct Reporter;

impl Reporter {
    fn report(&self, user: &str) -> String {
        format!("Report ready for {user}")
    }
}

struct SendReport(CommandDefinition);

impl ArtisanCommand for SendReport {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self, app: &'a Application, input: &'a Input, output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let reporter = app.make::<Reporter>().await.map_err(ConsoleError::from_source)?;
            let Some(user) = input.argument("user") else {
                return input.fail("A user is required.");
            };
            input.io(output).line(&reporter.report(user.as_str().unwrap_or_default()));
            Ok(0)
        })
    }
}

struct ReportProvider;

impl ServiceProvider for ReportProvider {
    fn register<'a>(
        &'a mut self, app: &'a Application,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ProviderResult> + Send + 'a>> {
        Box::pin(async move {
            app.container().instance(Arc::new(Reporter))?;
            let definition = CommandDefinition::from_signature("reports:send {user}")?
                .with_description("Send a report");
            app.container().bind::<SendReport, _>(move |_| {
                Ok(Arc::new(SendReport(definition.clone())))
            })?;
            Ok(())
        })
    }
}

fn configure_commands(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_providers(vec![Box::new(ReportProvider)]).with_command::<SendReport>()
}

async fn report_from_handler(user: &str, output: &mut Output) -> Result<i32, ConsoleError> {
    Artisan::call_type::<SendReport>(&[user.into(), "--no-ansi".into()], output).await
}
```

## Registering Commands {#registering-commands}

Annotate an async function with `#[openrust::console::command("reports:count")]` to declare an Artisan command. Its parameters are typed CLI arguments. Use `#[arg(long)]` for a named option, `&mut Console` for terminal output, and `Inject<T>` or `Section<T>` for application dependencies. The application discovers annotated functions in its compiled modules. Use `registrar.discover(env!("CARGO_CRATE_NAME"))` through a package Provider to discover its commands.

```rust
use openrust::console::{Console, ConsoleError, command};

#[command("reports:count")]
async fn report_count(count: u32, #[arg(long)] quiet_output: bool, console: &mut Console<'_>) -> Result<(), ConsoleError> {
    if !quiet_output {
        console.line(&count.to_string());
    }
    Ok(())
}
```

Register command structs explicitly with `with_commands(|commands, _| { commands.add::<PublishPost>(); })`. Both `with_commands` and `with_schedule` run synchronously during application creation with the final startup configuration. Artisan installs the declarations after discovery.

Use `with_commands_config` when registration needs application configuration. Its callback receives the Artisan registry and the configuration after providers have run. An application command can replace a package command with the same name. If both builder methods are called, the last registrar wins.

Artisan resolves a bound type during console registration and uses its same instance for future calls in that application. Call it by signature name or use `Artisan::call_type::<Type>`. Type-based calls reuse the registered instance when finding its name.

## Signal Handling {#signal-handling}

Pass a signal, array, slice or vector to `io.trap`. Each registration shares one mutable callback and delivers duplicate signal numbers only once. Empty groups and unsupported signals return an I/O error. When a signal arrives, the most recently registered callback runs first. Keep callbacks short and notify the async command so it can finish its own work and release resources.

Use `io.trap_shutdown()` to register Ctrl+C and, on Unix, SIGTERM. Clone the returned `Shutdown` to share `is_requested()` and `wait().await` across tasks. Scripted signals reach this trap. `io.shutdown().await` waits directly for an OS signal and stays pending in captured commands.

```rust
use openrust::{
    console::{AsyncCommandCallback, CommandSignal, ConsoleError},
    support::facades::Artisan,
};
use std::sync::Arc;
use tokio::sync::Notify;

fn register_signal_command() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "reports:watch {--once}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let mut io = input.io(output);
                let stop = Arc::new(Notify::new());
                let signal_stop = Arc::clone(&stop);

                #[cfg(unix)]
                let signals = [CommandSignal::Terminate, CommandSignal::Quit];
                #[cfg(windows)]
                let signals = [CommandSignal::Interrupt, CommandSignal::Break];

                io.trap(signals, move |_| signal_stop.notify_one())?;

                if io.option("once") != Some(serde_json::Value::Bool(true)) {
                    stop.notified().await;
                }

                io.line("Report watcher stopped");
                Ok(0)
            })
        }),
    )?;
    Ok(())
}
```

On Unix, use `kill -TERM <pid>` against a running `./artisan reports:watch`. On Windows, the matching console events are Ctrl+C and Ctrl+Break. Run `./artisan reports:watch --once` to exit without waiting for a signal.

Returning, failing, or cancelling the command releases its callbacks. Call `io.untrap()` to release them earlier. Nested commands share signal subscriptions with their caller and release only their own registrations. The async runtime owns the process-level handlers, which may stay installed after the command ends.

## Events {#events}

### Starting Artisan {#artisan-starting-event}

Artisan dispatches `ArtisanStarting` before finalizing the command registry, on the first console invocation for the application. A synchronous listener may call `with_artisan` to register commands. Use `with_event_manifest(DiscoverEvents::new(&[register_console_listeners]))` to register the listener. The registry becomes available for command execution after the startup event returns.

```rust
use std::sync::Arc;
use openrust::{
    console::events::ArtisanStarting,
    contracts::events::{Event, Listener},
    events::{
        Delivery, EventContext, EventError, EventFuture, EventResult,
        ListenerRegistry, ListenerResponse,
    },
};

struct RegisterReporting;

impl Listener for RegisterReporting {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<ArtisanStarting>() {
                event.with_artisan(|artisan| {
                    artisan.command("reports:about", |output| {
                        output.stdout.push_str("Reporting commands available\n");
                    })?;
                    Ok(())
                })
                .map_err(|source| EventError::Listener { source: Box::new(source) })?;
            }

            Ok(None)
        })
    }
}

fn register_console_listeners(registry: &mut ListenerRegistry) -> EventResult<()> {
    registry.listen(ArtisanStarting::NAME, Arc::new(RegisterReporting), Delivery::Sync)
}
```

### Command Execution Events {#command-execution-events}

Artisan emits `CommandStarting` before a resolved command runs and `CommandFinished` after it returns or fails. Both events contain the canonical command name and the parsed input snapshot. The finish event also has the exit code, duration, and captured standard output. If required input is missing or invalid, the snapshots contain the arguments the parser recognized and the command body is skipped.

This lifecycle applies to CLI execution and direct `Artisan::call` calls. A command invoked through `CommandIo::call`, `call_named`, or `call_silently` runs within the outer command; these helpers leave the outer command’s event pair in place. Listing and help are commands; `--version` displays the framework version directly.

Bind a `CommandLog` instance in your application service provider before registering the listeners.

```rust
use std::sync::{Arc, Mutex};
use openrust::{
    console::events::{CommandFinished, CommandStarting},
    contracts::events::{Event, Listener},
    events::{
        Delivery, EventContext, EventError, EventFuture, EventResult,
        ListenerRegistry, ListenerResponse,
    },
    support::facades::App,
};

#[derive(Default)]
struct CommandLog(Mutex<Vec<(String, Option<i32>)>>);

struct RecordCommands;

impl Listener for RecordCommands {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let entry = event.downcast_ref::<CommandStarting>()
                .map(|event| (event.command.clone(), None))
                .or_else(|| event.downcast_ref::<CommandFinished>()
                    .map(|event| (event.command.clone(), Some(event.exit_code))));

            if let Some(entry) = entry {
                let log = App::make::<CommandLog>().await.map_err(EventError::Unavailable)?;
                log.0.lock().unwrap().push(entry);
            }

            Ok(None)
        })
    }
}

fn listen_to_commands(registry: &mut ListenerRegistry) -> EventResult<()> {
    let listener = Arc::new(RecordCommands);
    registry.listen(CommandStarting::NAME, listener.clone(), Delivery::Sync)?;
    registry.listen(CommandFinished::NAME, listener, Delivery::Sync)
}
```

## Stub Customization {#stub-customization}

Publish the generator templates to the application’s `stubs/` directory. The command publishes templates for structs, traits, enums, commands, factories, migrations, models, policies, seeders and feature and unit tests. Edit the published template to change the next file that its generator creates.

```sh
./artisan stub:publish
./artisan stub:publish --existing
./artisan stub:publish --force
```

The default preserves existing templates and publishes missing ones. `--existing` replaces only templates already present, including when combined with `--force`. Use `--force` on its own to replace existing templates and publish missing ones.

A synchronous `foundation.publishing_stubs` listener can use the `PublishingStubs` event to add a source file, insert a compiled template, or remove a template before publication. Destinations are filenames within the application’s stubs directory.

### Controller Templates {#controller-templates}

The default template for `make:controller` is `stubs/controller.plain.rs.stub`. After publication, edit that file and run the generator. The type name replaces `{{class}}`; a name like `Admin/ReportController` creates `app/http/controllers/admin/report_controller.rs`.

```sh
./artisan stub:publish
./artisan make:controller Admin/ReportController
./artisan make:controller Api/ReportController --api
```

The invokable, resource, API, and singleton options select their own published templates. They use `{{actions}}` for the generated methods. Use `--type=report` with your own `controller.report.rs.stub`. A repeat generation preserves the existing controller unless you pass `--force`.

Declare the new file in its parent Rust module, then [bind the controller and register its routes](../the-basics/controllers.md).

## Generating Rust Types {#generating-rust-types}

Artisan generates Rust structs, traits and enums. Declare the resulting modules before using the types.

```sh
./artisan make:class Report
./artisan make:cast Money
./artisan make:cast Token --inbound
./artisan make:scope Active
./artisan make:channel OrderChannel
./artisan make:class SendReport --invokable
./artisan make:exception PaymentFailed --report --render
./artisan make:interface ReportStore
./artisan make:trait ReportFormatting
./artisan make:enum ReportState
./artisan make:enum ReportCode --int
./artisan make:enum ReportKind --string
```

`make:channel` generates a handler in `app/broadcasting/` that denies subscriptions by default. Declare the module, import the type, and call `channels.private("orders.{id}", OrderChannel::join);` in `routes/channels.rs`. Check that the current user owns the order in `join` before allowing a subscription.

`make:cast` creates a read and write cast in `app/casts/`. Use `--inbound` for a write-only cast. The templates pass values through unchanged. `make:scope` writes to `app/models/scopes/` if `app/models/` exists and to `app/scopes/` otherwise. Add query constraints in `apply`, then register the scope on your model.

`make:exception` generates a type implementing `std::error::Error` in `app/exceptions/`. Declare the module and import the type, then call `exceptions.report(PaymentFailed::report).render(PaymentFailed::render);` inside `with_exceptions` to register both optional methods. If you omit a flag, skip its registration call too.

`make:interface` and `make:trait` both generate Rust traits. Interface generation checks `app/contracts` then `app/interfaces`. Trait generation checks `app/concerns` then `app/traits`. Enum generation checks `app/enums` then `app/enumerations`. Each falls back to `app/`. Prefix a name with `App/` to start from `app/` explicitly.

An invokable struct has an explicit `invoke()` method. Integer-backed enums expose an `i64` value and string-backed enums expose a static string through `value()`. Use `-f` or `--force` to replace a generated file. Publish customizable templates with [`stub:publish`](#stub-customization). The interface command uses its built-in template.

## Command signatures and closure input {#command-signatures}

Declare required `{user}`, optional `{user?}`, default `{user=Taylor}`, required arrays `{user*}` or optional arrays `{user?*}`. Options use `{--force}`, `{--queue=}`, `{--queue=default}`, and `{--id=*}`; `{--Q|queue=}` declares a shortcut. Array defaults use `{user=*Taylor,Dayle}` or `{--id=*1,2}`. Put descriptions after ` : ` and split the signature over lines when needed.

```rust
use openrust::{
    console::{ConsoleError, Input, Output},
    support::facades::Artisan,
};

fn register() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "mail:send {user : User ID} {--Q|queue=default} {--id=*} {--force}",
        |input: &Input, output: &mut Output| {
            let user = input.argument("user").unwrap();
            let queue = input.option("queue").unwrap();
            output.comment(&format!("{user}: {queue}"));
            Ok(0)
        },
    )?.purpose("Send a marketing email")
}
```

`CommandDefinition::from_signature` creates the same definition for typed commands. `Input::argument` and `option` return JSON scalar/array values or `None` for unknown/unset names; `arguments` and `options` return each input group. Missing optional scalar values appear as JSON null in the group, while arrays remain arrays. Custom Clap value parsers should read their concrete types from `matches()`; these JSON accessors cover string, Boolean, numeric and UTF-8 OS-string values.

The original `Artisan::command(signature, |output| …)` remains available with exit status 0. `command_with` accepts an explicitly typed input/output closure returning `Result<i32, ConsoleError>`, or an async callback `fn(&Application, &Input, &mut Output) -> ConsoleFuture<Result<i32, ConsoleError>>`. Resolve services with `app.make::<Service>().await` inside that callback; resolution belongs to the current application and command execution, not registration. Explicit signatures avoid changing existing Rust closure type inference. This does not provide PHP parameter reflection or automatic injection of undeclared Rust types.

A callback whose first parameter is `Arc<Service>` is resolved automatically from the current application at execution. Register that service through your provider or the existing container type descriptors; constructors use the same container and are not run merely to list commands.

```rust
use std::sync::Arc;
use openrust::{console::{ConsoleError, ConsoleFuture, Input, Output}, support::facades::Artisan};

struct Mailer;
impl Mailer {
    fn send(&self, user: &str) -> String { format!("Sent to {user}") }
}
fn send<'a>(mailer: Arc<Mailer>, input: &'a Input, output: &'a mut Output)
    -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
    Box::pin(async move {
        output.comment(&mailer.send(input.argument("user").unwrap().as_str().unwrap()));
        Ok(0)
    })
}
fn register_injected() -> Result<(), ConsoleError> {
    Artisan::command_with("mail:send-injected {user}", send)?.purpose("Send with an injected service")
}
```

## Command Input and Output {#command-io}

Use `input.io(output)` to access the command’s parsed values and its original output together. See [typed input](#typed-command-input), [interactive questions](#interactive-questions), [messages](#writing-output), [tables](#tables), and [progress bars](#progress-bars).

## Typed command input {#typed-command-input}

`Input::input()` returns a `CommandInput` snapshot. `input_value(key, default)` reads one value. The bag offers `string`/`str`, `integer`, `float`, `boolean`, their `_or` and `_strict` variants, `clamp`, `date`, `interval`, backed `r#enum`/`enums`, `array`, and `collect`, reusing the request input conversion rules. Date parsing uses the application time zone unless supplied, and returns an error for invalid input; the original error remains available through `ConsoleError::source`.

```rust
use openrust::{console::{ConsoleError, Input, Output}, support::facades::Artisan};

fn register_typed() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "reports:send {--from=} {--limit=10} {--active}",
        |input: &Input, output: &mut Output| {
            let data = input.input();
            let date = data.date("from", Some("!Y-m-d"), Some("UTC"))?;
            let limit = data.integer_strict("limit", 10);
            output.comment(&format!("limit={limit}, active={}, date={}", data.boolean("active"), date.is_some()));
            Ok(0)
        },
    )?.purpose("Send a typed report")
}
```

`arguments()` and `options()` keep their groups. For a `CommandInput` built with conflicting groups, the fixed implementation merges options then arguments, so arguments win. `all`/`to_array` return the combined data; `all_keys` retains missing selections as null and an empty selection returns the whole bag, while `only` omits missing paths. `get`, `has`/`exists`, `has_all`, `has_any`, `missing`, `filled`, `is_not_filled`, `any_filled`, and `except` use the existing dot-path rules. False, zero and empty arrays count as filled; empty strings and null do not.

Conditional `when_has`, `when_filled`, `when_missing`, and `when_enum` return `Option<R>` (the enum variant also returns `Result`). `None` means the callback was not invoked; use `or_else` for a fallback. Rust keeps explicit callback return types rather than PHP’s truthiness-based union of the bag and callback value. Read dynamic properties with `get`/`exists`. These adapters do not execute arbitrary PHP expressions.

## Isolatable commands {#isolatable-commands}

Implement `contracts::console::Isolatable` on a command and register it with `Artisan::add_isolatable`, `console::Application::add_isolatable_command`, or the Console Kernel contract’s `register_isolatable_command`. This adds `--isolated[=code]` automatically. Rust explicitly selects the trait-aware registration path because an erased `dyn Command` cannot discover an unrelated trait implementation. The original `add` and `CommandDefinition::isolatable()` remain available; the latter uses the command name and a one-hour lease.

```rust
use openrust::{
    cache::Ttl,
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    contracts::console::Isolatable,
    foundation::Application,
    support::facades::Artisan,
};

struct SendReports(CommandDefinition);
impl Default for SendReports {
    fn default() -> Self {
        Self(CommandDefinition::from_signature("reports:isolated {user}").expect("valid signature"))
    }
}
impl ArtisanCommand for SendReports {
    fn definition(&self) -> &CommandDefinition { &self.0 }
    fn handle<'a>(&'a self, _app: &'a Application, input: &'a Input, output: &'a mut Output)
        -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            output.comment(&format!("Report for {}", input.argument("user").unwrap()));
            Ok(0)
        })
    }
}
impl Isolatable for SendReports {
    fn isolatable_id(&self, input: &Input) -> Result<Option<String>, ConsoleError> {
        Ok(input.argument("user").and_then(|value| value.as_str().map(str::to_owned)))
    }
    fn isolation_lock_expires_at(&self, _input: &Input) -> Result<Ttl, ConsoleError> {
        Ok(Ttl::Seconds(300))
    }
}
fn register_isolated() -> Result<(), ConsoleError> {
    Artisan::add_isolatable(Box::<SendReports>::default())
}
```

Isolation is optional: normal calls do not acquire a lock. With `--isolated`, contention skips the handler and returns 0, or the code supplied by `--isolated=12`. The default trait methods also use the command name and one hour. Override `isolatable_id` to add an input-dependent suffix and `isolation_lock_expires_at` for `Ttl::Seconds` or `Ttl::Until(SystemTime)`. Empty IDs and absent IDs are distinct.

All participating processes must use the same lock-capable cache store and namespace. Array stores coordinate only within the application process; file stores require a shared filesystem, and database/Redis stores use their configured backends. Normal completion, errors and in-runtime cancellation release owned locks. A terminated process relies on expiry. Expired owners cannot release their replacement’s lock. Database whole-second locks use Unix seconds plus the lease; subsecond leases retain their native rounding policy.

## Global options and validated input edits {#editing-command-input}

Dispatched `Input` helpers include the invoked `command` argument (including aliases) and inherited global options: `verbose` is boolean, `env` is a nullable string, and `ansi` is null/true/false. `no-ansi` contributes to `ansi` rather than appearing as a separate option. `matches()` retains native Clap flags, environment values and verbosity counts; existing CLI parsing and output precedence remain unchanged. A standalone `CommandDefinition::parse` retains its declared argument scope. `Input::clone` keeps the registered definition identity and shutdown token, so an edited clone remains usable by the Console Kernel.

```rust
use openrust::{console::{ConsoleError, Input, Output}, support::facades::Artisan};
use serde_json::json;

fn register_edited() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:edit {user} {--queue=default}", |input: &Input, output: &mut Output| {
        let mut edited = input.clone();
        edited.set_argument("user", ["42"])?;
        edited.set_option("queue", json!("priority"))?;
        let data = edited.input();
        output.comment(&format!("user={}, queue={}", data.string("user"), data.string("queue")));
        Ok(0)
    })?.purpose("Edit parsed command input")
}
```

`set_argument` takes CLI tokens; `set_option` takes JSON strings, Boolean switches, counts, arrays, or null for a bare optional value. Each edit reuses the original Clap parser and constraints and updates `matches()` as well as the typed helpers. The original remains unchanged if validation fails; other values, empty strings and non-UTF-8 OS arguments are preserved.

These are CLI revalidation adapters, not arbitrary PHP object mutation. A value that cannot be represented by the definition, a positional gap, or clearing a nonempty default array returns an error rather than silently rebinding another field or restoring its default. Reading or editing global input does not reconfigure an output stream that has already been created.

## Prompting for missing arguments {#prompting-for-missing-input}

Implement `PromptsForMissingInput` and retain it with `.prompting()` before registering the command. Required arguments are collected in declaration order before final validation and isolation. Supplied arguments are not prompted again; `--no-interaction`, `--quiet`, and `--silent` skip prompting and still rejects missing required arguments.

```rust
use openrust::{
    console::{ArtisanCommand, CommandDefinition, CommandRegistration, ConsoleError,
        ConsoleFuture, Input, MissingInputPrompt, Output},
    contracts::console::PromptsForMissingInput,
    foundation::Application,
    support::facades::Artisan,
};
use std::collections::BTreeMap;

struct Deliver(CommandDefinition);
impl ArtisanCommand for Deliver {
    fn definition(&self) -> &CommandDefinition { &self.0 }
    fn handle<'a>(&'a self, _: &'a Application, input: &'a Input,
        output: &'a mut Output) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            output.stdout.push_str(&format!("user={}, queue={}",
                input.argument("user").unwrap().as_str().unwrap(),
                input.option("queue").unwrap()));
            Ok(0)
        })
    }
}
impl PromptsForMissingInput for Deliver {
    fn prompt_for_missing_arguments_using(&self) -> BTreeMap<String, MissingInputPrompt> {
        BTreeMap::from([("user".into(),
            MissingInputPrompt::text("Which user should receive the report?", "e.g. 123"))])
    }
}
fn register_prompted() -> Result<(), ConsoleError> {
    Artisan::add(Box::new(CommandRegistration::new(Deliver(
        CommandDefinition::from_signature("reports:prompt {user} {--queue}")?
    )).prompting()))
}
```

The default question uses the argument description or name. `MissingInputPrompt::text` supplies a label and placeholder; `MissingInputPrompt::custom` accepts an asynchronous application/mutable-input/output callback returning CLI tokens (`Vec<OsString>`), including multiple array values. A custom callback may return `"0"`; the default text question rejects an empty answer or `"0"`, matching required-text validation. Question definitions are reevaluated for each missing argument.

`after_prompting_for_missing_arguments` runs only after at least one missing argument was collected. It receives mutable `Input` and may call `set_option` or `set_argument`; final validation precedes execution. Compose `.prompting().isolatable()` on the same `CommandRegistration` when both traits are implemented. The adapter retains trait objects before type erasure and uses the existing registration, cache-lock and lifecycle pipeline.

Default text questions require an attached terminal; captured HTTP/programmatic output does not read process stdin. Supply explicit arguments or a custom callback in those environments. No interaction is started for help. Cancellation and callback failures propagate through the existing error handling; callbacks do not hold the isolation lock while awaiting input.

## Command registration lifetime {#command-lifecycle}

Commands are assembled once per application after providers are ready. Subsequent Facade calls, HTTP requests and managed runners reuse the registered command instances and closure captures. Separate application instances and separate CLI processes have separate registries. The following closure returns `1`, then `2` when called twice in the same application.

```rust
use openrust::{console::{ConsoleError, Input, Output}, support::facades::Artisan};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

fn register_counter() -> Result<(), ConsoleError> {
    let calls = Arc::new(AtomicUsize::new(0));
    Artisan::command_with("reports:count", move |_: &Input, output: &mut Output| {
        output.stdout.push_str(&(calls.fetch_add(1, Ordering::SeqCst) + 1).to_string());
        Ok(0)
    })?.purpose("Count calls within this application")
}
```

Each invocation keeps its own input, output, verbosity and lifecycle scope. A command failure does not rebuild the registry. Failed registration does not publish a partial registry and may retry. No registry lock is held during command execution, so nested calls remain possible.

Concurrent requests may execute the same command object. Keep shared fields thread safe, and resolve request-specific inputs, users and dependencies inside `handle` or the current `command_with` callback; do not capture request data while registering commands.

<a id="writing-output"></a>

## Writing command output {#writing-command-output}

Use `input.io(output)` for command I/O. Write results to stdout with `line` and status messages to stderr with `info`. Both return `()`. Other helpers include `comment`, `question`, `warn`, `error`, `alert` and `new_line(count)`. Use `output_components()` for styled components. Inspect output failures through `ConsoleError::source`.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError},
    support::facades::Artisan,
};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

fn register_output() -> Result<(), ConsoleError> {
    let calls = Arc::new(AtomicUsize::new(0));
    Artisan::command_with("reports:output", AsyncCommandCallback::new(move |_, input, output| {
        let calls = calls.clone();
        Box::pin(async move {
            tokio::task::yield_now().await;
            let mut io = input.io(output);
            io.info("Report ready");
            io.markup("<options=bold>Summary</>");
            io.comment("Report generated")?;
            io.question("Review the report")?;
            io.warn("One record was skipped");
            io.error("A record needs correction");
            io.new_line();
            io.alert("Check complete")?;
            io.output_components().info("Saved")?;
            io.line(&format!("Calls: {}", calls.fetch_add(1, Ordering::SeqCst) + 1));
            Ok(0)
        })
    }))?.purpose("Display a report")
}
```

Named style tags, foreground/background colors, options and hyperlinks are formatted before writing. Unknown tags remain literal; escaped angle brackets remain visible. Unclosed style state belongs to the output object and does not leak into a different output. Malformed nesting, colors or options return `ConsoleFormatError`. `--ansi` and `--no-ansi` control decoration; `--quiet` and `--silent` suppress normal messages.

The normal CLI entry streams these helpers immediately and sends any pending components first. It does not keep an unbounded terminal transcript in `stdout`. Programmatic `Output::default()` captures the text in `stdout` for HTTP responses or assertions. Native buffered command-event metadata contains pending/captured text, rather than an archive of raw terminal writes.

`AsyncCommandCallback::new` supplies the boxed-future return type for capturing asynchronous closures. It passes the same callback to the existing `command_with` dispatcher without a second executor or extra callback layer. Named asynchronous functions remain supported. Input definitions can be checked with `has_argument`/`has_option`, including declared inputs whose current value is missing; `input()` exposes the typed bag and `input_value` reads a value with a fallback.

For per-message verbosity or direct styled writes, use the interfaces below. Questions, tables, and progress bars are separate from these message methods.

## Output style and verbosity {#output-style-verbosity}

`get_output()` returns the actual `console::OutputStyle`; its `get_output()` borrows the underlying `Output`. `write`, `writeln`, and `new_line` use the same formatter and stream. Pass a string or a slice of strings; `writeln` adds a newline to each item. `OutputFormat::Raw` preserves tags, while `Plain` formats then removes remaining markup. Use `OutputOptions` to combine a format with a verbosity threshold. `write_iter` and `writeln_iter` accept string iterators, including owned strings and single-pass iterators; they preserve the same per-item and counter rules.

The default message threshold is `Normal`. Use the `_with` methods to set a threshold without changing the one-argument methods. `line_with` also accepts an optional style. `Verbose`, `VeryVerbose`, and `Debug` require `-v`, `-vv`, and `-vvv`; `Quiet` remains visible with `--quiet`, and `--silent` suppresses every message. `OutputVerbosity::from_name` maps `v`, `vv`, `vvv`, `quiet`, and `normal`; unknown names use `Normal`.

`new_lines_written` starts at one and `new_line_written` starts false. They track writes through this style object; direct buffer edits or raw writes do not update them. Hidden `write` and `writeln` have different counter rules, so check the counter rather than inferring it from captured text. `is_quiet`, `is_verbose`, `is_very_verbose`, and `is_debug` query the current output. `set_input` replaces command input reads; `set_output` accepts a real `OutputStyle` borrowing the replacement stream. Rust borrows keep the replacement input and output alive.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, OutputFormat, OutputVerbosity},
    support::facades::Artisan,
};

pub fn register_styled() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:styled", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        io.info_with("Details", OutputVerbosity::Verbose)?;
        io.warn_with("Essential", OutputVerbosity::Quiet)?;
        io.line_with("Summary", Some("info"), None)?;
        let style = io.get_output();
        style.write(&["<raw>", "text"], false, OutputFormat::Raw)?;
        style.new_line(1)?;
        Ok(0)
    })?;
    Ok(())
}
```

## Interactive questions {#interactive-questions}

Use asynchronous command I/O for text, confirmation, hidden input and completion. Specify `.default(false)` to decline when the command cannot prompt. Without a default, a non-interactive confirmation returns `PromptError::NonInteractive`.

```rust
use openrust::{
    console::{AsyncCommandCallback, CompletionCallback, ConsoleError},
    support::facades::Artisan,
};

fn register_questions() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:questions", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let name = io.ask_with("Name", Some("Guest")).await?;
            let proceed = io.confirm("Continue").default(false).await?;
            let token = io.secret("Token").await?;
            let color = io.anticipate("Color", CompletionCallback::values(vec!["blue".into(), "green".into()]), Some("blue")).await?;
            io.line(&serde_json::json!({"name": name, "proceed": proceed, "token_present": token.is_some(), "color": color}).to_string());
            Ok(0)
        })
    }))?.purpose("Collect report options")
}
```

`--no-interaction`, `--quiet`, and `--silent` disable questions, including automatic missing-argument prompts; missing required arguments still fail. Captured HTTP calls do not read process stdin. A missing input source returns the default, or a typed error when no default is available, then disables further interaction for that input.

For custom validation, create `Question`, set `QuestionCallback` with `set_normalizer` or `set_validator`, then call `get_output().ask_question(&question).await`. Validators may return structured JSON; `ask_with_validator` and `ask_hidden_with` retain that result. Noninteractive defaults run the validator without the normalizer. `set_max_attempts`, `set_trimmable`, `set_multiline`, and `set_timeout` configure retries and reading.

`Input::set_stream` accepts a `ConsoleInputStream` wrapping an asynchronous buffered reader. Input clones share the stream position but snapshot the interaction setting; supplying Input to the Kernel shares that invocation state. Completion callbacks run in the command application scope, including across await. `CompletionCallback::iter` lazily caches a single-pass iterator, and `pairs` provides string keys followed by values. Ctrl+C returns 130; cancellation, timeout, and validation failure restore terminal mode. Windows terminal acceptance remains part of the release matrix.

## Choices and multiple selections {#choice-questions}

`choice` accepts a list with no default. Use `choice_with` to provide a default, maximum attempts, and the multiple-selection flag. In multiple mode, enter comma-separated indices or values; the result is an array. `choice_pairs_with` preserves declared order and returns association keys. Canonical integer strings are treated as numeric keys; other strings retain their exact spelling.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError},
    support::facades::Artisan,
};

fn register_choices() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:choices", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let channel = io.choice_with("Channel", ["email", "sms"], Some(serde_json::json!(0)), Some(2), false).await?;
            let formats = io.choice_with("Formats", ["csv", "json"], Some(serde_json::json!("0,1")), Some(2), true).await?;
            let priority = io.choice_pairs_with("Priority", [("normal", "Normal"), ("urgent", "Urgent")], Some(serde_json::json!("normal")), Some(2), false).await?;
            io.line(&serde_json::json!({"channel": channel, "formats": formats, "priority": priority}).to_string());
            Ok(0)
        })
    }))?.purpose("Collect report choices")
}
```

Text, number and boolean choices use the existing scalar comparison rules. Ambiguous duplicate labels require a key instead. A question without a default returns null in noninteractive mode; an invalid default fails validation. `OutputStyle::choice_with` additionally resolves a default value to its key; command I/O uses the supplied default directly.

For custom prompts or error text, create `ChoiceQuestion::new` or `from_pairs`, use `set_prompt`, `set_error_message` (one answer argument: `%s`, repeatable `%1$s`, width/precision, and `%%` for a percent sign), `set_multiselect`, then pass `as_question()` to `ask_question`. `get_choices`, `get_prompt` and `is_multiselect` read the actual definition. Changing the trim setting updates retained default validators. Native Question clones own their settings; explicit callback and completion cache handles remain shared. Format tags should surround complete graphemes. Formatted visible text follows NFC and grapheme boundaries; Raw output, hyperlink targets and returned keys keep their original data.


Use `ConsoleError::from_runtime_source` for operational callback failures: they stop retries and retain the original error type and cause. Ordinary validation errors remain retryable. Missing-input failures use the validated default and disable further interaction. The terminal is restored before a normalizer or validator runs. A template that produces invalid UTF-8 returns `ConsoleQuestionError::InvalidEncoding` with its original source; arbitrary PHP binary strings are not returned as Rust text.

Wrap a type implementing `Display` in `ChoiceLabel(value)` when using application label objects. Labels are captured as text in the native JSON answer model; PHP object identity is not carried through answers. Associative helpers retain the original key, so application objects can remain in the caller’s collection.

## Tables {#tables}

`console.table(["Name", "Status"], [["Ada", "Ready"]])` checks column counts at compile time. Unicode and multiline cells wrap to terminal width. Captured or redirected output uses the full content width.

Use `spinner` for open-ended work, `progress` for a known total and `progress_group` for concurrent tasks. `spin` wraps one async operation. `progress_each` runs items in order, passes a `ProgressUpdate` to each callback and stops on the first error. Dropping an unfinished handle cancels its display. Captured commands write start and end lines to stderr unless quiet.

Use `input.io(output).table_dynamic(headers, rows)` to render a table. Headers and rows accept iterators; JSON scalar cells use the shared scalar conversion without adding JSON quotes. Select model columns in the desired order before passing their values to the table.

```rust
use openrust::{
    console::{ConsoleError, Input, Output},
    support::facades::Artisan,
};

fn register_tables() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:table", |input: &Input, output: &mut Output| {
        let users = serde_json::json!([
            {"name": "Ada", "email": "ada@example.test"},
            {"name": "Li", "email": "li@example.test"}
        ]);
        let rows = users.as_array().unwrap().iter().map(|user| {
            [user["name"].clone(), user["email"].clone()]
        });
        input.io(output).table_dynamic(["Name", "Email"], rows)?;
        Ok(0)
    })?;
    Ok(())
}
```

`table_with` selects a `TableStyle`; `table_with_columns` additionally accepts `(column_index, style)` pairs. `TableStyle::from_name` provides `default`, `markdown`, `borderless`, `compact`, `symfony-style-guide`, `box`, and `box-double`. Customize a style with its border, padding and format setters. `TablePadding::{Left, Right, Both}` names the side that receives padding; `Right` is the default.

For direct rendering, build `Table::new(io.get_output())?`, set headers, rows and column styles, then call `render()`. `TableCell::display(value)` explicitly adapts a business type implementing `Display`; JSON values and ordinary scalars convert directly. Multi-line cells, visible Unicode width, formatter tags, ANSI output and quiet/silent filtering share the original output pipeline. This rectangular-table interface does not claim support for the entire inherited helper SDK.

## Progress Bars {#progress-bars}

Use `with_progress_bar_iter` for a countable collection. The callback receives the item, the current bar, and its original integer or string key; the helper advances only after the callback succeeds and returns the original collection. `Vec`, arrays, ordered maps, base collections, model collections, and borrowed collections implement `ProgressIterable`. No model cloning is required.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, ProgressBar, ProgressFormatter},
    support::facades::Artisan,
};
use std::sync::Arc;

fn register_progress() -> Result<(), ConsoleError> {
    ProgressBar::set_format_definition(
        "reports",
        "%task% %current%/%max% [%bar%] %percent:3s%%",
    )?;
    Artisan::command_with("reports:progress", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        let mut processed = Vec::new();
        let items = io.with_progress_bar_iter(vec!["csv", "json", "html"], |item, _, _key| {
            processed.push(item.to_uppercase());
            Ok(())
        })?;
        io.new_line();

        let count = i64::try_from(items.len()).map_err(ConsoleError::from_source)?;
        let mut bar = io.get_output().create_progress_bar(count)?;
        let label: ProgressFormatter = Arc::new(|bar| {
            Ok(bar.get_message().unwrap_or("work").to_owned())
        });
        bar.set_format("reports")
            .set_message("build")
            .set_placeholder_formatter("task", label);
        bar.start()?;
        let mut total = 0;
        for item in &items {
            total += item.len();
            bar.advance()?;
        }
        bar.finish()?;
        drop(bar);
        io.new_line();
        io.info(&format!("{}:{total}", processed.join(",")));
        Ok(0)
    })?;
    Ok(())
}
```

For a numeric total, use `with_progress_bar(steps, callback)` and call `advance` or `advance_by` from the callback. For manual control, obtain a bar with `create_progress_bar(total)`, then call `start`, `advance`, and `finish`. These callbacks execute synchronously. Callback errors propagate without silently finishing the bar.

The factory uses the existing output: captured command calls retain progress in their buffer; an actual console streams progress to stderr and keeps ordinary stdout separate. Quiet and silent flags suppress rendering. The default redraw interval is 40 ms, with completion always considered for display. Empty collections, unknown totals, and repeated `finish` calls retain their own lifecycle behavior. `progress_start`, `progress_advance`, and `progress_finish` provide stored style-level progress; `progress_finish` additionally writes two newlines and releases that stored state.

Customize a bar with its format, message, bar characters, width, redraw-frequency and placeholder methods. Shared named formats and placeholder definitions belong to the current application; set them during command registration or execution. A bar retains its owning application definitions. A standalone bar can use literal formats and instance placeholders. A placeholder callback borrows the actual bar and returns `Result<String, ConsoleError>`. The memory placeholder reports native process resident memory; it does not report a language VM heap.

The numeric and collection helpers have separate Rust methods so their callback and return types remain explicit. Passing `&items` preserves caller ownership on failure. This section verifies synchronous collection and manual progress; lazy iterator adapters, asynchronous/mutable task callbacks and the remaining inherited output contracts are tracked separately.

## Lazy progress iteration {#lazy-progress-iteration}

Use `OutputStyle::progress_iterate(items)` to iterate through tasks. It starts on the first `next()`, advances when the next item is requested, and finishes only on natural exhaustion. Each item is a `Result`: propagate output errors with `?`. Early `break`, callback failure, or dropping the iterator does not add a completed frame or the final two style newlines.

```rust
use openrust::{
    console::{ConsoleError, Input, Output},
    support::facades::Artisan,
};

fn register_progress_iteration() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:iterate", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        let mut sum = 0;
        for number in io.get_output().progress_iterate([2, 4, 6]) {
            sum += number?;
        }
        io.info(&format!("sum:{sum}"));
        Ok(0)
    })?;
    Ok(())
}
```

Manual bars provide `iterate(items)` and `iterate_with_max(items, max)`; use `iterator.progress_bar()` to access that same bar between items. The style variants include `progress_iterate_with_max`. `None` and `Some(0)` infer the total from an exact iterator size hint; otherwise the total remains unknown or the existing manual maximum is retained. A positive explicit total overrides inference. Items, tuple keys, and borrowed model identities remain unchanged; conversion to the underlying iterator is also deferred. An empty exact iterator finishes without a start frame. Asynchronous and mutable callback helpers are described below; these entries do not block or run tasks in the background.

## Awaited and mutable progress callbacks {#async-progress-callbacks}

Use `with_progress_bar_async` for a numeric total, `with_progress_bar_iter_async` for read-only items, or `with_progress_bar_iter_mut_async` for explicit in-place changes. These use the same progress and command execution pipeline; each boxed future is awaited before advancing.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError},
    support::facades::Artisan,
};

fn register_progress_async() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:async", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            io.with_progress_bar_async(1, |bar| Box::pin(async move {
                tokio::task::yield_now().await;
                bar.advance()?;
                Ok(())
            })).await?;
            io.new_line();

            let mut values = vec![1, 2, 3];
            io.with_progress_bar_iter_mut_async(&mut values, |value, _, _key| {
                Box::pin(async move {
                    tokio::task::yield_now().await;
                    *value *= 2;
                    Ok(())
                })
            }).await?;
            io.new_line();
            io.info(&format!("values:{}", values.iter().sum::<i32>()));
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`ProgressIterableMut` supports slices, arrays, vectors, ordered maps, base collections, model collections and mutable references. Keys and model identities are preserved. A mutable model callback can await `model.save()` and propagate its concrete error through `ConsoleError::from_source`. `with_progress_bar_iter_mut` is the synchronous alternative. In-place changes are explicit native behavior; default callbacks remain read-only. The helpers do not implicitly create transactions or roll back completed writes. Errors and cancellation do not finish the bar; passing a mutable reference retains ownership and any changes already made.

## Placeholder output access {#progress-placeholder-output}

Within a `ProgressFormatter`, use `bar.get_output()` to borrow the actual `ProgressOutput` stream. It exposes `write`, `writeln`, single-pass iterable variants, verbosity queries and `is_decorated`. `OutputOptions` controls format and message verbosity. CLI writes target stderr; captured calls retain the same output buffer.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, OutputFormat, ProgressFormatter},
    support::facades::Artisan,
};
use std::sync::Arc;

fn register_progress_output() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:progress-output", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        let mut bar = io.get_output().create_progress_bar(2)?;
        let label: ProgressFormatter = Arc::new(|bar| {
            let current = bar.get_progress();
            bar.get_output().writeln(format!("step:{current}").as_str(), OutputFormat::Raw)?;
            Ok(format!("stage:{current}"))
        });
        bar.set_format("%stage%")
            .set_placeholder_formatter("stage", label);
        bar.start()?;
        bar.advance_by(2)?;
        bar.finish()?;
        Ok(0)
    })?;
    Ok(())
}
```

The callback receives the bar; its output is borrowed only while used. This avoids overlapping mutable references to the bar and its output. Read the needed bar state before borrowing the output, then continue after that borrow ends. Writes share the existing formatter and error chain and do not update outer style newline counters. A placeholder may be evaluated repeatedly while formatting; keep business side effects outside it. This view does not claim the complete inherited output SDK: formatter replacement and output configuration are described below.

## Output configuration {#output-configuration}

`Output` and `OutputStyle` expose `set_verbosity` and `set_decorated`; the style also provides `get_verbosity`, `is_decorated` and `is_silent`. These change the actual backend. Already accepted messages stay visible when a later setting becomes Quiet or Silent. Runtime setters can explicitly override CLI levels; the example respects an initial Quiet/Silent request.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, OutputOptions, OutputVerbosity},
    support::facades::Artisan,
};

fn register_output_configuration() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:output-config", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        let style = io.get_output();
        let previous = style.get_verbosity();
        if previous <= OutputVerbosity::Quiet {
            return Ok(0);
        }
        style.set_verbosity(OutputVerbosity::Verbose);
        style.write("details;", false, OutputVerbosity::Verbose)?;
        style.set_verbosity(OutputVerbosity::Quiet);
        style.write("quiet;", false, OutputVerbosity::Quiet)?;
        style.set_verbosity(previous);
        let decorated = style.is_decorated();
        style.set_decorated(false);
        style.write("<info>plain</info>", false, OutputOptions::default())?;
        style.set_decorated(decorated);
        Ok(0)
    })?;
    Ok(())
}
```

A progress output view has its own `set_verbosity` and `set_decorated`. On a real console they configure stderr independently; a primary style setter updates both streams. Captured single-stream output shares the same settings. Progress formatting reads its selected stream, and nested explicit CLI flags temporarily apply to both. The existing command scope restores parent settings on completion and cancellation. Native direct string-buffer edits remain subject to command filtering; prefer the output methods for level-aware writing. See Output formatters for the sharing rules after explicit replacement.

## Styles and the style stack {#formatter-styles}

Low-level `OutputFormatterStyle` provides foreground, background, options and hyperlink configuration. It implements the public `OutputFormatterStyleInterface`; `FormatterStyle` is a shared trait-object handle. `apply` produces ANSI text independently of output decoration. Use Raw only when intentionally writing prepared control sequences.

```rust
use openrust::{
    console::{ConsoleError, FormatterStyle, Input, Output, OutputFormat,
        OutputFormatterStyle, OutputFormatterStyleStack},
    contracts::service::ResetInterface,
    support::facades::Artisan,
};
use std::sync::Arc;

fn register_formatter_styles() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:styles", |input: &Input, output: &mut Output| {
        let style = Arc::new(OutputFormatterStyle::new(Some("green"), None, &["bold"])?);
        let shared: FormatterStyle = style.clone();
        let mut stack = OutputFormatterStyleStack::default();
        stack.push(shared.clone());
        shared.set_foreground(Some("blue"))?;
        let rendered = stack.get_current().apply("ready")?;
        let mut io = input.io(output);
        io.get_output().write(rendered.as_str(), false, OutputFormat::Raw)?;
        let reset: &mut dyn ResetInterface = &mut stack;
        reset.reset();
        io.new_line();
        io.info(&format!("stack:{}", stack.get_current().apply("plain")?));
        Ok(0)
    })?;
    Ok(())
}
```

A cloned handle retains the same object; cloning the concrete style creates an independent configuration. `OutputFormatterStyleStack` retains references, supports ordinary and matching-style pops, and shares its styles when cloned. `reset` clears entries while keeping the configured empty style and is also available through `contracts::service::ResetInterface`. Matching uses actual empty-text style output, including hyperlink behavior.

Setters return typed errors and may preserve the previous compiled display while later operations validate the latest fields. Propagate failures with `?`; `ConsoleError` retains their sources. Generic iterator and string adapters run before acquiring the default style lock. These types reuse the existing formatter pipeline. Named-style registration and whole-formatter replacement are described in Output formatters.

## Output formatters {#output-formatters}

`OutputFormatter` provides named style registration and lookup, escaping, optional text formatting and grapheme-based wrapping. Width zero disables wrapping. Formatting retains unclosed style state between calls; `get_style_stack()` returns a handle to that same stack. Cloning the concrete formatter deep-copies named styles while retaining stack style references.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, OutputFormat, OutputFormatter,
        OutputFormatterStyle},
    support::facades::Artisan,
};
use std::sync::Arc;

fn register_formatter() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:format", |input: &Input, output: &mut Output| {
        let formatter = Arc::new(OutputFormatter::new(false));
        formatter.set_style("report", Arc::new(OutputFormatterStyle::new(
            Some("green"), None, &["bold"],
        )?));
        let wrapped = formatter.format_and_wrap(Some("one two three"), 7)?;
        let mut io = input.io(output);
        let style = io.get_output();
        style.set_formatter(formatter);
        style.write("<report>ready</report>", true, OutputFormat::Normal)?;
        style.write(wrapped.as_str(), true, OutputFormat::Raw)?;
        style.get_formatter().set_decorated(true);
        style.write("<report>done</report>", true, OutputFormat::Normal)?;
        Ok(0)
    })?;
    Ok(())
}
```

`OutputFormatterInterface` supports custom implementations and optional output; returning `None` emits no text. Implement `WrappableOutputFormatterInterface` and return it from `as_wrappable` to expose wrapping through a type-erased handle. The native capability method avoids unsafe trait-object casts. Propagate errors with `?`; their concrete sources are retained.

`Output`, `OutputStyle` and `ProgressOutput` expose `get_formatter` and `set_formatter`. Cloning the returned Arc shares the same object. Explicit primary replacement on a real console shares the object with stderr; changing decoration through either handle then affects both. Without replacement their default formatters remain independent. Replacing only the progress output affects stderr; captured commands have a single shared stream. Raw output bypasses the formatter, including progress cursor control sequences.

Nested CLI flags restore decoration when their original output objects remain installed. Explicit replacement keeps the new formatter’s configuration instead of overwriting it with the previous object’s flags. Custom style callbacks can safely register styles, reset the same stack or perform finite nested formatting. Formatter calls are synchronous; no async work runs while holding the ordering lock.

## Colors and terminal capabilities {#colors-terminal}

`Color::new(foreground, background, options)` compiles ANSI sequences. `set` and `unset` expose the opening and closing sequences; `apply` combines them with text. `Color::default()` is empty. These low-level methods do not read output decoration: respect the output flag before writing pre-rendered text with Raw. Invalid colors and options return typed errors.

```rust
use openrust::{
    console::{Color, ConsoleError, Input, Output, OutputFormat, Terminal},
    support::facades::Artisan,
};

fn register_colors() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:colors", |input: &Input, output: &mut Output| {
        let color = Color::new("green", "", &["bold"])?;
        let terminal = Terminal::new();
        let mut io = input.io(output);
        let style = io.get_output();
        let text = if style.is_decorated() {
            color.apply("ready")
        } else {
            "ready".to_owned()
        };
        style.write(text.as_str(), true, OutputFormat::Raw)?;
        style.write(
            format!("terminal:{}x{}", terminal.get_width(), terminal.get_height()).as_str(),
            true, OutputFormat::Raw,
        )?;
        Ok(0)
    })?;
    Ok(())
}
```

`AnsiColorMode::{Ansi4, Ansi8, Ansi24}` provides `convert_from_hex_to_ansi_color_code`. `Terminal::get_color_mode()` detects COLORTERM before TERM and caches the first result. The default is `Terminal::DEFAULT_COLOR_MODE` (Ansi4). `Terminal::set_color_mode(Some(mode))` forces a process-wide mode; `None` resets detection. Configure it during startup rather than per request. Existing Color objects keep their compiled sequences; future objects and rebuilt styles use the current mode.

`Terminal::get_width` and `get_height` read COLUMNS and LINES on every call, including zero, negative and numeric-prefix values. Without overrides they cache native device dimensions, falling back to 80 columns and 50 rows. Unix reads the stdin terminal device directly, including when stdout and stderr are redirected; Windows uses ANSICON when configured and the native console otherwise. `has_stty_available()` separately caches the result of querying stty; ordinary dimension reads do not launch it. Windows execution remains part of platform release acceptance.

## Table widths and titles {#table-layout-controls}

Use `set_column_width` for one minimum or `set_column_widths` for a sequential list. The bulk setter replaces earlier minima. `set_column_widths_with_keys` accepts indexed pairs for sparse columns. `set_column_max_width` checks the active formatter’s wrapping capability immediately and returns an error if it is unavailable; the built-in formatter supports it. A maximum takes precedence over a minimum.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, Table},
    support::facades::Artisan,
};

fn register_layout() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:layout", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        let mut table = Table::new(io.get_output())?;
        table.set_headers(["Name", "Count"])
            .set_rows([["longer name", "42"]])
            .set_column_widths([12, 8])
            .set_header_title(Some("Report"))
            .set_footer_title(Some("done"));
        table.set_column_max_width(0, 8)?;
        table.get_style_mut().set_header_title_format("[%s]");
        table.render()?;
        Ok(0)
    })?;
    Ok(())
}
```

Titles use `set_header_title` and `set_footer_title`; pass `None` to clear them. The header treats empty text and "0" as absent, while an explicitly empty footer still uses its title format. `get_style_mut` and `get_column_style_mut` provide mutable access without removing the existing read-only getters. An unconfigured column falls back to the table’s actual style.

Widths remain signed: non-positive values follow their rendering rules rather than being silently replaced with defaults. A zero maximum does not wrap text; incompatible effective widths can fail during rendering after earlier output has already been written. Propagate `render` failures. Wrapping reuses the active `WrappableOutputFormatterInterface`, including custom implementations. Titles are centered and truncated using their visible width and configured formats. Named definitions and merged layouts are covered in [Named Table Styles](#table-style-definitions) and [Spanning Cells](#table-cell-spans).

Table uses returned wrapping text for line expansion only when it contains LF. Otherwise it keeps the original cell; existing raw newlines remain raw rather than being expanded into table rows. Custom wrapping is not a general cell-content transformation hook.

## Table rows and orientation {#table-rows-orientation}

`add_row` and `add_rows` return `Result`; use `?` to propagate exhausted numeric-index errors instead of panicking. Successful earlier additions remain. `set_row` replaces an integer or string key without changing insertion order, or appends a new key. Canonical numeric strings reuse integer keys. Negative keys influence the next numeric index, and `set_rows` resets both rows and indexing.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, Table},
    support::facades::Artisan,
};

fn register_rows() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:rows", |input: &Input, output: &mut Output| {
        let mut io = input.io(output);
        let mut table = Table::new(io.get_output())?;
        table.set_headers(["Name", "Value"])
            .set_rows([["alpha", "1"]]);
        table.add_rows([["beta", "2"]])?;
        table.set_row(0_i64, ["changed", "1"])
            .set_vertical(true);
        table.render()?;
        Ok(0)
    })?;
    Ok(())
}
```

`set_headers_rows` accepts multiple header rows; the existing `set_headers` remains the single-row form. `set_horizontal(true)` transposes the first header row into leading header cells. `set_vertical(true)` formats records with labels from that same first header row and separators between records. Both setters with false restore the default orientation rather than a previous direction. Layout derives from stored rows on each render and preserves width/title settings. See [Named Table Styles](#table-style-definitions), [Row Separators](#table-row-separators) and [Spanning Cells](#table-cell-spans) for those layout options.

## Named Table Styles {#table-style-definitions}

Use `Table::set_style_definition` and `get_style_definition` inside the current application scope. Each application has its own built-in and custom definitions; they persist across commands and requests in that application. A table keeps its creating application's definitions even after the outer scope changes. A standalone table has private built-ins; changing named definitions without an application returns an error.

Pass `&style` to share one mutable style object; `style.clone()` explicitly copies its configuration. Modifying a shared definition also changes tables already using it. Replacing a definition by name affects subsequent lookups, while existing tables keep the original object. `TableStyle::from_name` remains an independent copy of a built-in preset.

`Table::new` returns `Result` because resolving application services can fail. Style text and array getters return owned snapshots, so shared mutation cannot invalidate a borrowed reference. Use `TableStyle::from(table.get_style())` or the column getter to retain a shared handle. Formatting callbacks run outside style locks.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, Table, TableStyle},
    support::facades::Artisan,
};

fn register_table_styles() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:table-styles", |input: &Input, output: &mut Output| {
        let mut style = TableStyle::from_name("box")?;
        Table::set_style_definition("report", &style)?;
        let mut io = input.io(output);
        let mut table = Table::new(io.get_output())?;
        table.set_headers(["A", "B"]).set_rows([["one", "two"]]);
        table.set_style_named("report")?;
        style.set_horizontal_border_chars("!", None);
        table.render()?;
        Table::set_style_definition("report", TableStyle::from_name("compact")?)?;
        table.render()?;
        table.set_style_named("report")?.render()?;
        Ok(0)
    })?;
    Ok(())
}
```

`set_style_named` and `set_column_style_named` resolve names and return errors for undefined definitions. The typed setters also accept borrowed styles. The `table` convenience method uses the application's current default. Use `table_named` or `table_with_named_columns` for named table and column styles. Separator cells and spans are described in [Spanning Cells](#table-cell-spans).

## Explicit Row Separators {#table-row-separators}

Use `TableRow` for a collection containing both data rows and whole-row separators. `TableSeparator::new()` is a separator, while an empty data array is an empty row. Ordinary arrays and iterators still convert to data rows automatically.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, TableRow, TableSeparator},
    support::facades::Artisan,
};

fn register_separators() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:separators", |input: &Input, output: &mut Output| {
        let rows = [
            TableRow::from(["one", "two"]),
            TableSeparator::new().into(),
            TableRow::from(["three"]),
        ];
        input.io(output).table_named(["A", "B"], rows, "box-double")?;
        Ok(0)
    })?;
    Ok(())
}
```

`set_rows`, `add_rows`, `add_row` and the table convenience methods accept these heterogeneous rows. `add_row` and `add_rows` continue to propagate index exhaustion with `?`; `set_row` replaces a separator with a data array at the same key. Leading, trailing and consecutive separators retain their declared order. Horizontal and vertical layouts omit explicit whole-row separators; vertical layout continues to generate its own record separators. Cell-level separator options and spans are described in [Spanning Cells](#table-cell-spans).

## Cell Styles and Inner Separators {#table-cell-styles}

Create `TableCellStyle` from option pairs, or use `Default` for `fg=default`, `bg=default`, no text options, left alignment and no custom format. Supported keys are `fg`, `bg`, `options`, `align` and `cellFormat`; the last key retains its configuration spelling. `align` accepts `left`, `center` or `right`. Unknown keys and invalid non-null alignment fail during construction.

`get_options` and `get_tag_options` return independent maps; null tag values are omitted. `get_pad_by_align` and `get_cell_format` return `Result`, preserving delayed failures for explicit null alignment and invalid format types. Scalar formats follow the existing string conversion. `DEFAULT_ALIGN` is `left`.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, TableCell, TableCellStyle, TableSeparator},
    support::facades::Artisan,
};

fn register_cell_styles() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:cell-styles", |input: &Input, output: &mut Output| {
        let style = TableCellStyle::new([
            ("fg", serde_json::json!("green")),
            ("align", serde_json::json!("right")),
        ])?;
        let rows = vec![
            vec![TableCell::new("Ada").with_style(style), "42".into()],
            vec![TableSeparator::new().into(), TableSeparator::new().into()],
            vec!["Li".into(), "7".into()],
        ];
        input.io(output).table_named(["Name", "Score"], rows, "box-double")?;
        Ok(0)
    })?;
    Ok(())
}
```

Use `TableCell::with_style` to attach an immutable style and `get_style` to inspect it. Existing complete formatter tags keep their text styling, while the cell alignment still applies. Without such tags, `cellFormat` overrides the generated color tag. Width wrapping and multi-line expansion create plain line cells and can discard the original per-cell style; horizontal layout preserves moved cell styles, while vertical layout converts values to text.

A `TableSeparator` converted into a cell draws that column's inside border using its column style. It differs from a whole-row `TableRow::Separator`. For spans and separator constructor options, see [Spanning Cells](#table-cell-spans).

Each physical output line snapshots its row text format at the start. Formatting callbacks can change subsequent borders and the next line; a format change does not rewrite cells already being rendered.

## Spanning Cells and Constructor Options {#table-cell-spans}

Use `with_colspan` and `with_rowspan` for merged cells. `get_colspan` and `get_rowspan` return signed integers using the shared scalar conversion rules. Both default to `1`; constructor options retain supplied values, including zero and negative values, and the layout propagates calculation errors when those values cannot be used.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, Table, TableCell},
    support::facades::Artisan,
};

fn register_spans() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:spans", |input: &Input, output: &mut Output| {
        let headers = vec![
            vec![TableCell::new("Summary").with_colspan(2)],
            vec!["Name".into(), "Score".into()],
        ];
        let rows = vec![
            vec![TableCell::new("Ada").with_rowspan(2), "42".into()],
            vec!["7".into()],
            vec![TableCell::new("Total").with_colspan(2)],
        ];
        let mut io = input.io(output);
        Table::new(io.get_output())?
            .set_headers_rows(headers)
            .set_rows(rows)
            .set_style_named("box-double")?
            .render()?;
        Ok(0)
    })?;
    Ok(())
}
```

`TableCellOptions` groups `colspan`, `rowspan` and `style`; pass it to `with_options` on a cell or separator. Span fields store JSON values, while `style` is `Option<TableCellStyle>`. Unknown fields and values pretending to be a style object fail type checking. `TableCell::default()` creates an empty cell; wrapping an existing cell with `TableCell::new` starts with default options again.

`TableSeparator` retains its options and inherited getters, and supports `Clone`. Use a clone when reusing one separator in multiple owned rows. Spans interact with multi-row headers, row filling, orientation and column wrapping. Layout can update column minima; `set_column_widths([])` clears those minima and retains maximum-width constraints. Section redraw is described below.


## Console sections and table updates {#console-sections}

`Output::section()` creates a section on the current output stream. `write`/`writeln`, `clear`, `overwrite`, `set_max_height`, `get_content` and `get_visible_content` operate on that section. Rewriting an earlier section erases and restores later sections in order; maximum height scrolls visible content. Without decoration, writes remain ordinary output and clearing does not redraw.

`ConsoleSectionOutput` temporarily borrows the original output. Keep its `handle()` and use `section_output(&handle)` to borrow it again after writing another section. Handles are bound to one output and are rejected by another. `style(input)` binds the existing style/table pipeline to the section. This explicit borrowing replaces shared mutable stream references; it creates no additional output stream.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, OutputOptions, Table},
    support::facades::Artisan,
};

fn register_sections() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:sections", |_input: &Input, output: &mut Output| {
        let first = {
            let mut section = output.section();
            section.writeln("prefix", OutputOptions::default())?;
            section.handle()
        };
        {
            let mut section = output.section();
            section.writeln("other section", OutputOptions::default())?;
        }
        let mut section = output.section_output(&first)?;
        let mut table = Table::new(&mut section)?;
        table.set_headers(["A", "B"]).set_rows([["x", "y"]]);
        table.append_row(["one", "two"])?;
        table.append_row(["longer", "last"])?;
        Ok(0)
    })?;
    Ok(())
}
```

`append_row` requires a section, clears the calculated table region after the first render, adds the row and renders it again while preserving later sections. On ordinary output it returns an error before adding the row; use `add_row` to build a table without redrawing. Section verbosity is independent; the formatter is shared initially and can be replaced for that section. Selected progress and question output are described below.


## Selected output, progress and questions {#section-consumers}

`OutputStyle::get_output()` returns an `OutputReference` carrying the currently selected stream and section identity. `OutputStyle::new`, `ProgressBar::new` and `new_with_redraw_interval` accept it as well as the original `&mut Output`; ordinary calls keep the same syntax. Helpers with explicit `&mut Output` parameter annotations should accept `&mut impl AsOutput` when they need to support sections. The reference allows reading the original capture buffer, and forwards configuration and writes to the selected output; it cannot be mutably dereferenced to bypass the section.

Progress clear/redraw uses section line accounting and restores later sections. `bar.get_output()` provides the same selected stream for callback writes and configuration; `as_section()` exposes section operations or returns an error on ordinary output. This sequential borrow is the native alternative to capturing both a mutable stream and its progress bar in one closure.

```rust
use openrust::{
    console::{ConsoleError, Input, Output, OutputOptions, OutputStyle, ProgressBar},
    support::facades::Artisan,
};

fn register_section_progress() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:section-progress", |input: &Input, output: &mut Output| {
        let first = {
            let mut section = output.section();
            section.writeln("prefix", OutputOptions::default())?;
            section.handle()
        };
        {
            let mut section = output.section();
            section.writeln("later", OutputOptions::default())?;
        }
        let mut section = output.section_output(&first)?;
        let mut style = OutputStyle::new(input, &mut section);
        let mut bar = ProgressBar::new(style.get_output(), 3)?;
        bar.set_format("<info>%current%/%max%</info>")
            .min_seconds_between_redraws(0.0)
            .max_seconds_between_redraws(0.0)
            .set_redraw_frequency(Some(1));
        bar.start()?;
        bar.advance()?;
        bar.display()?;
        bar.get_output().writeln("notice", OutputOptions::default())?;
        bar.advance()?;
        bar.clear()?;
        bar.display()?;
        bar.finish()?;
        Ok(0)
    })?;
    Ok(())
}
```

Questions use the selected formatter and account for the submitted input line before the following blank line. Validation retries prepend the block once rather than repeating it on every attempt. Normal terminal editing echoes input directly without storing the echo a second time in section content. Stream-input questions, confirmation, hidden input, retries, cancellation and a normal interactive PTY have been verified. Completion and multiline behavior are described below.


## Section completion and multiline input {#section-editors}

Completion starts without a selected suggestion. Up/Down select the last/first initial candidate; typing filters candidates, Tab accepts the current candidate, and Enter accepts a selected candidate or the entered/default value. When a suggestion is visible, Backspace first removes the suggestion; another Backspace removes the entered character. Choice and multiple-choice questions use the same editor, including comma-separated matches.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError, OutputOptions, Question},
    support::facades::Artisan,
};

fn register_editor() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:editor", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut section = output.section();
            let mut style = section.style(input);
            let mut question = Question::new("Name", Some("Guest".into()))?;
            question.set_autocompleter_values(Some(vec![
                "Ada".into(), "Adam".into(), "Beta".into(),
            ]))?;
            let answer = style.ask_question(&question).await?;
            style.writeln(
                format!("answer={}", answer.as_str().unwrap_or_default()).as_str(),
                OutputOptions::default(),
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`Question::set_multiline(true)` reads until the native EOF key, preserving embedded line breaks. An initial empty Enter uses the default. If completion and multiline are both enabled, completion takes precedence and Enter finishes that answer. Plain multiline echo uses the native asynchronous editor rather than the operating system canonical echo; its terminal redraw bytes differ, while the answer and section bookkeeping match.

Ctrl+C keeps exit status `130` and restores the terminal mode before command handling finishes. Cancellation and timeout keep the existing question error/default rules. Windows terminal acceptance remains part of the release checks.

## Nested output styles {#nested-output-styles}

`OutputStyle::new(input, &mut parent)` wraps the existing style. It forwards writes and settings to that same output, and preserves the parent’s newline and question-buffer state. `console::contracts::NewLineAware` exposes the real newline contract to helpers.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, OutputOptions, OutputStyle,
    contracts::NewLineAware,
};
use openrust::support::facades::Artisan;

fn register_nested() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:nested", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut first = OutputStyle::new(input, output);
            first.new_line(1)?;
            {
                let mut second = OutputStyle::new(input, &mut first);
                second.write("A", false, OutputOptions::default())?;
                second.new_line(2)?;
                let inner = second.get_output().as_new_line_aware().unwrap();
                assert_eq!(NewLineAware::new_lines_written(&inner), 2);
                second.writeln("B", OutputOptions::default())?;
            }
            let count = NewLineAware::new_lines_written(&first);
            first.writeln(format!("count={count}").as_str(), OutputOptions::default())?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`new_lines_written()` delegates to the deepest wrapped style; `new_line_written()` also preserves a true value on any wrapping layer. `new_line(n)` writes newline text to the parent, rather than calling its `new_line(n)`. These operations therefore have different counting behavior.

`get_output()` borrows the immediate selected output. On an `OutputReference`, `as_new_line_aware()` is `Some` only when that target is a wrapped style; `get_output()` can then borrow its underlying output. A plain stream has neither capability. Rust’s exclusive borrow prevents concurrent writes through a parent while a child is using it.

A wrapped style is not a direct console section: table append/redraw rejects it, and progress uses its ordinary cursor output without redirecting it to stderr. Use the section directly when section-specific behavior is required. General custom output streams and the remaining component helpers are separate capabilities.

## Headings, text and lists {#style-text-layout}

`OutputStyle` provides `title`, `section`, `text` and `listing`. Titles use `=` underlines and sections use `-`, measured with the selected formatter and Unicode display width. Text has a single-space indent; lists use ` * `. Existing output determines the blank lines between blocks.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle};
use openrust::support::facades::Artisan;

fn register_text_layout() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:text-layout", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            style.title("Hello")?;
            style.section("Part")?;
            style.text(&["one", "two"])?;
            style.listing(["A", "B"])?;
            style.title("")?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`text` accepts a string or a borrowed string array. `listing` accepts a string iterator. Empty arrays retain each helper’s spacing behavior. Inline formatter tags remain active; title underlines ignore decoration, and trailing backslashes remain visible. Invalid formatting returns the existing typed console error and preserves output written before the failure.

`OutputStyle::section("Part")` writes a heading. `Output::section()` creates a redrawable output region. These are separate APIs. All four helpers support selected sections and borrowed nested styles; they preserve the same formatter, verbosity and newline state.

## Styled message blocks {#styled-message-blocks}

Use `comment`, `success`, `error`, `warning`, `note`, `info` and `caution` for standard message blocks. `block` exposes their shared renderer with explicit `BlockOptions`.

```rust
use openrust::console::{AsyncCommandCallback, BlockOptions, ConsoleError, OutputStyle};
use openrust::support::facades::Artisan;

fn register_blocks() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:blocks", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            style.comment("Preparing report")?;
            style.success("Report ready")?;
            style.warning("Review the queue")?;
            style.block(&["Build finished", "Ready to deploy"], BlockOptions {
                kind: Some("BUILD"),
                style: Some("fg=blue"),
                padding: true,
                ..BlockOptions::default()
            })?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`BlockOptions::default()` has no `kind` or `style`, a single-space `prefix`, `padding: false` and `escape: true`. `kind` is the optional bracketed label. Borrowed options represent optional arguments without copying application strings. All helpers accept the same borrowed string or string-array messages as `text`.

Standard status blocks escape message tags; `comment` keeps inline formatting active. Set `escape: false` only when the message should use formatter markup. `padding` adds top and bottom rows only to decorated output. Blocks wrap at the width captured when the style is constructed, capped at 120 columns; a configured zero width uses 120 before the one-column Windows margin. Changing `COLUMNS` later does not change that style’s block width.

`error` prints an error block; the command’s return value still controls its exit status. Invalid formatting or a zero-width section can return a typed console error after partial output. Question validation retries use this same error-block renderer, including its formatter, escaping and captured width.

## Style-level question helpers {#style-question-helpers}

The style also exposes the question helpers directly. Use the short method for defaults and the `_with` variants for optional arguments. They share `Question`, `ChoiceQuestion`, `ConfirmationQuestion`, input streams and cancellation with `ask_question`.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, OutputFormat, OutputStyle, QuestionCallback,
};
use openrust::support::facades::Artisan;
use serde_json::json;

fn register_style_helpers() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:style-questions", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            let profile = style.ask_with_validator("Name", Some("Ada"), Some(
                QuestionCallback::sync(|value| Ok(json!({"name": value}))),
            )).await?;
            let _token = style.ask_hidden("Token").await?;
            let confirmed = style.confirm("Continue").await?;
            let color = style.choice_with(
                "Color", ["red", "green"], Some(json!("green")), false,
            ).await?;
            style.writeln(
                json!({"profile": profile, "confirmed": confirmed, "color": color})
                    .to_string().as_str(),
                OutputFormat::Raw,
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`ask` and `ask_with` return `Option<String>`. `ask_with_validator` returns the validator’s complete JSON result. `ask_hidden` returns hidden text; `ask_hidden_with` also retains a structured validator result. The example uses the token without printing it.

`OutputStyle::confirm` defaults to `true`. Set an explicit default with `confirm_with` on either style or command I/O. Style `choice_with` resolves a matching default value to its choice key; `choice_pairs_with` preserves named keys. The final boolean enables multiselect.

A non-null noninteractive default runs the validator. A null default returns null without calling it. Validation errors follow the existing retry rules; `ConsoleError::from_runtime_source` explicitly marks an error that must stop immediately. Create a `Question` and call `ask_question` when configuring attempt limits, completion or timeout.

## Table output targets and the style factory {#table-output-factory}

`Table::new` accepts the existing `AsOutput` adapters: `Output`, `ConsoleSectionOutput`, `OutputReference`, `OutputStyle` and boxed adapters. A plain output can construct a table without an input object. The table now has a single output-borrow lifetime: explicit `Table<'a, 'o>` annotations become `Table<'a>`; ordinary constructor calls keep their syntax.

`OutputStyle::create_table` selects the underlying output, clones the named style-guide definition and uses the `info` header format. A real console gets a dedicated section; capture output stays a capture stream. It does not add a trailing blank line.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle};
use openrust::support::facades::Artisan;

fn register_factory_table() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:factory-table", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
        let mut style = OutputStyle::new(input, output);
        let mut table = style.create_table()?;
        table.set_headers(["H", "V"]).set_rows([["x", "y"]]);
        table.render()?;
        Ok(0)
        })
    }))?;
    Ok(())
}
```

The actual constructor target determines append support. Use `Table::new(&mut section)` or `Table::new(style.get_output())` for a directly selected section. Passing `&mut style` wraps that style, so `append_row` rejects it even if the style ultimately writes to a section. Render and configuration still pass through the same formatter and verbosity rules.

Factory style changes are local to the returned table. They do not mutate the application’s named style-guide definition. The constructor adapters above do not claim support for the remaining general custom-output interface.

## Style tables and definition lists {#style-table-helpers}

`OutputStyle::table` and `horizontal_table` use the existing table factory and add one blank line only after successful rendering. Neither method inserts a leading block separator. Rows accept `TableRow`, including explicit `TableSeparator` values. Flat header arrays work directly; `TableHeaders::rows` distinguishes multiple header rows from cell values.

`definition_list` accepts an iterator of `DefinitionListItem`: a title spans two columns, `entry` provides one key/value pair, `entries` preserves ordered array input and renders only its first pair, and `TableSeparator::new().into()` adds a separator. An empty `Entries` value retains an empty item. This enum expresses the source string/array/separator union; unsupported types are rejected during compilation.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, DefinitionListItem, OutputStyle, TableCell, TableHeaders};
use openrust::support::facades::Artisan;

fn register_style_tables() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:style-tables", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let rows = vec![
                vec![TableCell::from("Ada"), TableCell::from(42)],
                vec![TableCell::from("Lin"), serde_json::Value::Null.into()],
            ];
            let mut style = OutputStyle::new(input, output);
            style.table(["Name", "Value"], rows)?;
            style.horizontal_table(TableHeaders::rows([["A", "B"], ["C", "D"]]), [["x", "y"]])?;
            style.definition_list([
                DefinitionListItem::from("Profile"),
                DefinitionListItem::entry("Name", "Ada"),
                DefinitionListItem::entry("Count", 42),
            ])?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

Use `serde_json::Value::Null.into()` for a nullable scalar cell. A null value and an empty string display alike in an ordinary cell, but horizontal tables must distinguish them: null under a spanning title is omitted, while an empty string remains a cell. Explicit styled/spanning cells remain cell objects. Definition-list titles use this same general table behavior, rather than a separate renderer. Formatting errors return the existing `ConsoleError` with its original source and preserve partial output; no success blank line is added after an error.

## The style interface {#style-interface}

`openrust::console::style::StyleInterface` is a public trait; `openrust::console::StyleInterface` re-exports the same type. It exposes titles, sections, lists, text, success/error/warning/note/caution messages, tables, four question helpers, newlines and progress start/advance/finish. `OutputStyle` implements all 18 entries, so services can accept a generic style or `&mut dyn StyleInterface`.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle};
use openrust::console::style::StyleInterface;
use openrust::support::facades::Artisan;

fn render_report<S: StyleInterface + ?Sized>(style: &mut S) -> Result<(), ConsoleError> {
    style.title("Report")?;
    style.table(["Name", "Value"].into(), vec![["Ada", "42"].into()])?;
    style.success("Ready".into())
}

fn register_style_interface() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:interface", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            render_report(&mut style)?;
            let dynamic: &mut dyn StyleInterface = &mut style;
            render_report(dynamic)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

Trait calls use explicit parameters instead of optional PHP arguments: `ask` takes an optional default and validator, `ask_hidden` an optional validator, `confirm` a boolean default, and `choice` an ordered `Vec<(ChoiceKey, Value)>` with an optional default. Integer keys express sequential choices; string keys preserve associative results. Questions retain the complete `serde_json::Value` result. `table` takes `TableHeaders` and `Vec<TableRow>`, messages use the existing `OutputMessages`, and `new_line`/`progress_advance` take explicit counts. The existing concrete-type convenience methods remain available.

The four asynchronous trait methods return the existing `ConsoleFuture`. This adds one future box at the trait boundary to support dynamic dispatch; directly calling the concrete `OutputStyle` async methods does not add this layer. Synchronous trait methods do not box futures. The trait requires `Send` for the existing asynchronous command execution, and does not require `NewLineAware`. Consecutive questions share the same input and output history, including hidden input and failure recovery.

## Error styles and the base style type {#error-style}

`OutputStyle::get_error_style` returns the base `ConsoleStyle`, also available at `openrust::console::ConsoleStyle`. The base provides the same existing rendering helpers and implements `StyleInterface`, but does not implement `NewLineAware` or expose the derived newline counters. You can also construct it with `ConsoleStyle::new(input, output)`.

A directly wrapped real console selects stderr. Capture streams, sections and wrapped styles keep their selected output; the method does not force all output into a separate error buffer. Formatter, decoration and verbosity settings follow that selected target. Changing a direct console error style’s settings does not change stdout settings.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle};
use openrust::console::style::ConsoleStyle;
use openrust::support::facades::Artisan;

fn register_error_style() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:error-style", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut original = OutputStyle::new(input, output);
            {
                let mut errors: ConsoleStyle<'_> = original.get_error_style();
                errors.warning("Review")?;
                errors.table(["Name", "Value"], [["Ada", "42"]])?;
            }
            original.info("Done")?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

The returned style borrows its output exclusively. End its scope before writing through the original style; it shares the real target rather than copying buffered output. Newline-counter lookup stops at a base-style boundary, while actual writes still reach the underlying target. Nested error-style creation returns another base style.

`ConsoleStyle::write_iter` and `writeln_iter` write each item before requesting the next one. The derived `OutputStyle` retains its existing preparation for newline statistics. Both types use the same formatter and rendering engine; this does not add general third-party `OutputInterface` support. Tree helpers and the remaining component APIs are tracked separately.

## Tree nodes and lazy children {#tree-nodes}

`TreeNode` stores a read-only label and shared node identity. Use `new(value)` for an empty node, `with_children(value, children)` to add initial children, or `default()` for an empty label. `add_child` accepts a node, a string or `TreeChild::lazy`; cloning a node shares its identity rather than copying the tree.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputOptions, OutputStyle, TreeChild, TreeNode, TreeValue};
use openrust::support::facades::Artisan;

fn register_tree_nodes() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:tree-nodes", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let root = TreeNode::from_values(
                [("languages", TreeValue::branch([(0_i64, "Rust"), (1_i64, "Go")]))],
                Some(TreeNode::new("Project")),
            )?;
            root.add_child("Ready");
            root.add_child(TreeChild::lazy(|| [Ok(TreeNode::new("Generated"))]));
            OutputStyle::new(input, output).writeln(
                format!("{}:{}", root.get_value(), root.count()?).as_str(),
                OutputOptions::default(),
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`from_values` accepts ordered key/value pairs. `TreeValue::branch` represents nested values; nested keys become labels, while scalar keys are ignored. A `TreeValue::Node` is iterable and expands its children under the supplied key, discarding that node's label. Use `add_child(node)` when you want to retain the node itself. Passing `Some(root)` appends to that same root; `None` creates an empty root.

`get_children`, `get_iterator` and iteration over `&TreeNode` return `Result<TreeNode, ConsoleError>` items. They snapshot children on the first advance. Changes made before that advance are included; later additions are seen by a new traversal. Factories run outside the node lock and are invoked again by every traversal, including `count()`. Factories return owned `Send` iterators and may propagate errors. `lazy_keyed` preserves `ArrayKey` keys, available through the iterator's `key()`; `lazy` numbers each factory's items from zero. Direct children have their own sequential keys.

Node ownership uses standard `Arc`, without a cycle collector. Use `downgrade`/`WeakTreeNode::upgrade` for callback backreferences. If you explicitly create a strong-reference cycle, call `clear_children` to break it when finished; `ptr_eq` compares node identity. Expanding a cyclic node through `from_values` returns an error instead of recursing indefinitely. The ordinary root and its children are released when their owners and iterators are dropped.

Fallible input producers use `try_from_values` with `Result<(key, value), ConsoleError>` items; an error leaves already appended siblings intact.

Nested one-shot producers use `TreeValue::iterable` or `try_iterable`. They own a `Send + 'static` iterator; the latter accepts fallible items. They are consumed in order, without collecting first, and the nested branch is attached only after it has finished successfully. `TreeValue` does not clone or replay a one-shot producer.

## Trees and tree cursors {#trees}

`OutputStyle` and the base `ConsoleStyle` provide `tree(values, root)` and `create_tree(values, root)`. They use the same `TreeHelper` as the direct constructor. Pass an empty string for the default empty root; even an empty tree writes its root line. Tree output does not add a blank line after rendering.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle, TreeHelper, TreeNode, TreeStyle, TreeValue, TreeValues};
use openrust::support::facades::Artisan;

fn register_tree_output() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:trees", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            style.tree([(0_i64, "A"), (1_i64, "B")], "Project")?;
            {
                let mut tree = style.create_tree(
                    [("Group", TreeValue::branch([(0_i64, "Leaf")]))], "Root",
                )?;
                tree.render()?;
            }
            let root = TreeNode::with_children("Styled", ["Leaf"]);
            TreeHelper::create_tree(
                &mut style, root, TreeValues::new(), Some(TreeStyle::rounded()),
            )?.render()?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`TreeHelper::create_tree(output, root, values, style)` accepts a root label, an existing `TreeNode` or `None`. Pass an empty `TreeValues` to keep only existing children, and `None` for the default style. Values append to the same root node. A style factory creates a section only when directly wrapping a real console; captures, existing sections and wrapped styles retain their selected output. Error styles retain their stdout/stderr selection.

The helper exposes `current`, `key`, `advance`, `rewind`, `valid`, `has_children` and `get_children`. Construction primes the first child. `advance()` advances without returning a node; standard iterators keep their element-returning `next()`; `current()` returns the same shared node identity, and `key()` returns an integer. Invalid current/key access returns `ConsoleTreeError`. Numeric string keys follow the existing weak scalar rules; nonnumeric or overflowing keys fail. Use `for item in &mut helper` for direct children, or `recursive_iterator()` for depth-first `TreeEntry { node, line }` items. The latter omits the root and does not write output. `TreeStyle::apply_prefixes` configures that iterator; `render()` performs duplicate-node detection.

The cursor is single-use. Rewinding is allowed before it advances past the first yield, and empty cursors remain rewindable. Rewinding an advanced nonempty cursor fails, including a second `render()`; rendering writes the root before that rewind error. Create a fresh helper for another traversal. `get_children()` borrows the selected output: end the child helper's scope before using its parent again. The last yielded node remains owned until the cursor is dropped, even when `valid()` is false.

Factories may run during construction, child probing and child cursor creation, so do not assume one call per node. Child-probe failures are treated as no children by the underlying traversal; failures while advancing the iterator propagate and can leave partial output. During rendering, revisiting the same node identity raises `ConsoleTreeError::Cycle`, including reuse in a DAG. Distinct nodes with equal labels remain valid. Visited nodes stay owned throughout rendering so temporary-node allocation cannot cause false duplicate detection.

`TreeStyle` offers `default`, `r#box`, `box_double`, `compact`, `light`, `minimal` and `rounded`. `r#box` uses Rust's raw identifier syntax because `box` is reserved. `TreeStyle::new` takes six immutable prefixes in this order: end-with-next, end-last, left, middle-with-next, middle-last, right. Presets use static strings; custom prefix definitions are shared when child helpers are created.

## Component text mutators {#component-mutators}

The four public mutators share the object-safe `Mutator::apply(&str) -> Result<String, ConsoleError>` interface. Explicit `apply` replaces callable objects; implementing Rust’s callable traits directly would require unstable language features. Text input is a string; this API does not reproduce PHP weak conversion for arbitrary objects or null.

```rust
use openrust::console::{ConsoleError, view::components::mutators::{EnsureDynamicContentIsHighlighted, EnsureNoPunctuation, EnsurePunctuation, EnsureRelativePaths, Mutator}};

fn transform_component_text(value: &str) -> Result<String, ConsoleError> {
    let value = EnsureDynamicContentIsHighlighted.apply(value)?;
    let value = EnsurePunctuation.apply(&value)?;
    let value = EnsureRelativePaths.apply(&value)?;
    EnsureNoPunctuation.apply(&value)
}
```

Highlighting wraps nonempty `[content]` in bold markup. Punctuation recognizes only final ASCII `.`, `?`, `!` and `:`; it does not trim whitespace or normalize Unicode punctuation. `EnsureNoPunctuation` removes exactly one final character. Relative paths remove every exact `base_path + "/"` occurrence inside the current application scope, without canonicalizing the path. Outside an application or without its `path.base` binding, text is unchanged. This is display formatting, not path validation. These types are available independently.

## Line components {#line-components}

`Info`, `Success`, `Warn` and `Error` add a badge, highlight bracketed dynamic content and ensure sentence punctuation. Each type accepts the selected output through `new(output)` and provides `render(text)` at normal verbosity or `render_with(text, verbosity)` for an explicit threshold. `render_with` also accepts `OutputOptions` to preserve raw or plain output modes alongside the verbosity threshold.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle, OutputVerbosity,
    view::components::{Error as ErrorComponent, Info, Line, Success, Warn}};
use openrust::support::facades::Artisan;

fn register_line_components() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:components", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            Info::new(&mut style).render("Creating [reports]")?;
            Success::new(&mut style).render("Ready")?;
            Warn::new(&mut style).render("Check [configuration]")?;
            ErrorComponent::new(&mut style).render("Missing [field]")?;
            Line::new(&mut style).render("info", "Custom [line]")?;
            Line::new(&mut style).render_with("warn", "Verbose detail", OutputVerbosity::Verbose)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`Line` accepts the `info`, `success`, `warn` and `error` style keys; an unknown key returns `ConsoleError` without writing a line. Components borrow the same selected output, formatter and newline state. An `Error` component renders an ERROR badge on that output; use `get_error_style()` to select stderr when the underlying console exposes it.

Component text collapses ASCII spaces, tabs and line endings. NUL becomes a space and other C0 controls are removed, including raw ANSI escape characters; nonbreaking spaces are retained. Use formatter tags for styled content. Long text is not automatically wrapped. Existing newline-aware styles determine the leading margin; base styles and raw captures use a one-line margin.

`OutputFormat::Normal` retains the existing default value 0. `ExplicitNormal` represents the explicit normal flag 1, preserving newline counting when combined with verbosity. Exhaustive matches over `OutputFormat` need this additional variant.

## Alerts, lists and two-column details {#display-components}

These component types borrow the selected output and keep its formatter and stdout/stderr selection. `render` uses normal verbosity; `render_with` accepts `OutputOptions` or a verbosity threshold. `COLUMNS` takes precedence when determining terminal width.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle, OutputVerbosity,
    view::components::{Alert, BulletList, TwoColumnDetail}};
use openrust::support::facades::Artisan;

fn register_display_components() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:display", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            Alert::new(&mut style).render("Review [reports]")?;
            BulletList::new(&mut style).render(["CSV.", "JSON.", "HTML."])?;
            TwoColumnDetail::new(&mut style).render("Report [daily].", Some("Ready"))?;
            TwoColumnDetail::new(&mut style).render("Optional value.", None)?;
            Alert::new(&mut style).render_with("Verbose alert", OutputVerbosity::Verbose)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`Alert` centers uppercase text on a full-width background. Text longer than the available width follows styled-text truncation rules; an impossible width returns `ConsoleError`. `BulletList` highlights bracketed values, removes one final ASCII punctuation character and resolves relative paths for each item. Input items are collected once, then each mutation stage runs over all items before any output is written. An empty list still writes one newline.

`TwoColumnDetail` removes final punctuation from the first cell and retains it in the second. `None` and `Some("")` omit the second cell; other input keeps its cell position after text normalization. Dot padding uses a layout width capped at 150 columns; long cell content remains intact. Formatter changes through the original shared handle remain visible after component construction.

## Task result values {#task-results}

`console::view::TaskResult` defines `Success = 1`, `Failure = 2` and `Skipped = 3`. `value()` returns the integer backing; `cases()` retains declaration order. `TryFrom<i64>` rejects other values instead of treating them as success.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputOptions, OutputStyle,
    view::TaskResult};
use openrust::support::facades::Artisan;

fn register_task_results() -> Result<(), ConsoleError> {
    Artisan::command_with("tasks:states", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            for state in TaskResult::cases() {
                style.writeln(format!("{state:?}:{}", state.value()).as_str(), OutputOptions::default())?;
            }
            let failure = TaskResult::try_from(2)?;
            assert_eq!(failure, TaskResult::Failure);
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`TaskResult` serializes as its integer backing, not its Rust case name. JSON deserialization requires an integer and a known case. Request `enum::<TaskResult>` reads the same type through `BackedEnum` and retains the existing request scalar conversion and default behavior. For example, a query value of `2.0` resolves to `Failure`, while an unrecognized integer uses the request default. Keep JSON deserialization and request input conversion distinct.

## Tasks {#task-components}

`Task` borrows the selected output. `render` displays a completed task without a callback or duration. `render_task` runs a synchronous callback once and supplies a safe mutable borrow of that same output. The `_with` variants accept output options; suppressing the display does not skip the callback.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputStyle,
    view::{TaskResult, components::Task}};
use openrust::support::facades::Artisan;

fn register_task_components() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:tasks", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            let mut task = Task::new(&mut style);
            task.render("Ready")?;
            task.render_task("Build [report].", |selected| {
                selected.write("CSV ", false, openrust::console::OutputOptions::default())?;
                Ok(TaskResult::Success)
            })?;
            task.render_task("Optional [CSV].", |_| Ok(TaskResult::Skipped))?;
            task.render_task("Boolean [false].", |_| Ok(false))?;
            task.render_task("Failed status.", |_| Ok(TaskResult::Failure))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`TaskResult` converts to its integer backing for task callbacks. Only integer `2` displays FAIL and integer `3` displays SKIPPED; `false`, null (`()`), floats and strings display DONE. Callback return values use explicit `Into<serde_json::Value>` conversion, without implicit serialization of arbitrary objects. A displayed FAIL alone does not change the command exit status. Returning `Err(ConsoleError)` writes FAIL before propagating the error; Rust unwinding also finishes the display before resuming the panic.

Duration uses wall time. Up to and including one second it uses grouped milliseconds with two decimals and half-up rounding; longer durations use the reference default short units (`yr`, `mo`, `w`, `d`, `h`, `m`, `s`) and discard fractional seconds. A month is four weeks and a year twelve such months for this display. `run_time_for_humans(start, Some(end))` accepts explicit epoch seconds for formatting. `set_run_time_formatter(Some(Box::new(...)))` replaces the duration method through composition; `None` restores the default. The callback accepts the start and optional end and returns `Result<String, ConsoleError>`, allowing application-specific duration wording. This display API does not provide a general date interval or locale factory.

## Question helpers and temporary scopes {#question-helpers}

`QuestionHelper` renders component prompts: two leading spaces, bold text, final punctuation and the `❯` cursor. `DefaultQuestionHelper` renders the regular style prompt. Both expose `ask(input, output, question)` and `get_name()`. Direct helper calls use exactly the supplied input and selected output; raw console output selects stderr, while an existing style keeps its stream.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputOptions, OutputStyle,
    QuestionHelper};
use openrust::support::facades::Artisan;
use std::sync::Arc;

fn register_question_helpers() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:question-helpers", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            let first = {
                let mut scoped = style.using_question_helper(Arc::new(QuestionHelper::new()));
                scoped.ask_with("Name", Some("Guest")).await?
            };
            let second = style.ask_with("Next", Some("Guest")).await?;
            style.writeln(format!("Users:{}/{}", first.unwrap_or_default(), second.unwrap_or_default()).as_str(), OutputOptions::default())?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`using_question_helper` borrows the same style and restores the original helper instance when its scope ends, including errors, unwinding and cancellation. If no helper was initialized, the regular default helper is restored. `OutputStyle` and `ConsoleStyle` both support these scopes. `QuestionStyle` provides the same operations through a trait, and `QuestionHelperScope::new` accepts a dynamic style.

Implement `QuestionHelperBehavior` to customize punctuation, prompts or retry errors, then install it with `set_question_helper(Some(Arc::new(...)))` or a temporary scope. `write_prompt` writes the prompt and returns its formatted final cursor text for native line editing. `write_error` receives whether the original output is a style. `Question::get_kind()` provides a borrowed `QuestionKind` view for text, confirmation and choice questions, including original choice keys and values. A helper-set registry is not exposed by these helpers.

The existing native input engine preserves complete UTF-8 lines and uses native terminal APIs instead of shell commands. `disable_stty()` retains the no-external-stty guarantee; it does not disable native completion or hidden input. This differs from a shell-backed terminal implementation. Prompt hints continue to use the application translator.

## Question components {#question-components}

`Ask`, `AskWithCompletion`, `Choice`, `Confirm` and `Secret` borrow the current `QuestionStyle`; both `OutputStyle` and `ConsoleStyle` are supported. Each render temporarily selects the component helper and then restores the original helper. Constructor or validation errors and cancellation follow the same restoration path.

```rust
use openrust::console::{AsyncCommandCallback, CompletionCallback, ConsoleError, OutputOptions,
    OutputStyle, view::components::{Ask, AskWithCompletion, Choice, Confirm, Secret}};
use openrust::support::facades::Artisan;
use serde_json::json;

fn register_question_components() -> Result<(), ConsoleError> {
    Artisan::command_with("reports:question-components", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            let name = Ask::new(&mut style).render_with("Name", Some(json!("Guest")), false).await?;
            let color = AskWithCompletion::new(&mut style).render_with_callback(
                "Color", CompletionCallback::sync(|typed| {
                    Ok(["red", "green"].into_iter().filter(|value| value.starts_with(&typed)).map(str::to_owned).collect())
                }), Some(json!("red")),
            ).await?;
            let confirmed = Confirm::new(&mut style).render("Continue").await?;
            let format = Choice::new(&mut style).render_with(
                "Format", ["CSV", "JSON"], Some(json!(0)), None, false,
            ).await?;
            let secret = Secret::new(&mut style).render("Password").await?;
            style.writeln(format!("User:{name}; Color:{color}; Confirmed:{confirmed}; Format:{format}; Secret supplied:{}", !secret.is_null()).as_str(), OutputOptions::default())?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`Ask::render` has no default and reads one line; `render_with` accepts a scalar JSON default and a multiline flag. `AskWithCompletion::render` accepts candidate strings, `render_with` adds a default, and `render_with_callback` uses the existing asynchronous-capable completion callback. Candidate input is consumed once. These components return `serde_json::Value`; `Confirm` returns `bool` and defaults to false. `Secret::render_with(question, false)` disables visible fallback when native hidden input is unavailable. Do not print the returned secret.

`Choice::render` uses a list without a default or attempt limit. `render_with` adds the default, maximum attempts and multiple-selection flag; zero attempts returns an error. `render_pairs_with` preserves associative and sparse integer keys. A component treats every non-list key layout as associative: sparse numeric keys return string keys such as `"1"`. A proper list returns its selected value. Ordinary `ChoiceQuestion::from_pairs` retains its existing string-key classification.

`Choice::get_choice_question` and `get_choice_question_pairs` expose the prepared definition for composition. `is_assoc` examines normalized key/value entries from `ChoiceQuestion::get_choices`. `ChoiceQuestion::from_pairs_with_associative` accepts a `Send + Sync` key classifier over normalized entries; its boolean is captured when constructing or rebuilding the validator, not recomputed per answer. Completion candidates keep their construction snapshot. Cloning preserves that classification while retaining the existing independent trim setting.


### Component factories {#component-factories}

`CommandIo::components()` and `output_components()` return a borrowed `Factory`, not a raw output stream. Its typed methods reuse the component classes: `info`, `success`, `warn`, `error`, `line`, `alert`, `bullet_list`, `two_column_detail`, `task`, `ask`, `ask_with_completion`, `choice`, `confirm` and `secret`. Display methods return `Result<(), ConsoleError>`; question methods are asynchronous. Use `get_output()` or `AsOutput` when direct stream access is required.

```rust
use openrust::{console::{AsyncCommandCallback, ConsoleError}, support::facades::Artisan};
fn register_component_factories() -> Result<(), ConsoleError> {
    Artisan::command_with("components:save", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let name = io.components().ask_with("Name", Some("Guest".into()), false).await?;
            io.output_components().info(&format!("Saved {name}"))?;
            io.components().task_callback("Index", |_| Ok(true))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

The factory retains the command's original output style and its question input. `set_output` replaces the ordinary output only; repeated replacements do not move component output or question input. `set_input` changes command input access without replacing that original style. A standalone `Factory::new(&mut output)` supports display on `Output`, output references and sections. Questions require an `OutputStyle`, `ConsoleStyle`, or a custom `ComponentOutput::question_style` implementation; a plain stream returns a runtime error before printing a question. Task callbacks receive the same selected output reference and retain task failure and error propagation behavior.


### Dynamic component calls {#dynamic-component-calls}

Use `Factory::call(name, parameters).await` for a component name chosen at runtime. Names preserve the dynamic string contract: `askWithCompletion`, `bulletList` and `twoColumnDetail`; case is ignored, but underscore spellings are not aliases. Unknown names return `ConsoleError`. The ordinary Rust methods continue to use snake case.

```rust
use openrust::{
    console::{AsyncCommandCallback, CompletionCallback, ConsoleError, view::components::ComponentArgument},
    support::facades::Artisan,
};
use serde_json::json;
fn register_dynamic_components() -> Result<(), ConsoleError> {
    Artisan::command_with("components:dynamic", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let color = io.components().call("askWithCompletion", vec![
                "Color".into(), CompletionCallback::sync(|_| Ok(vec!["red".into(), "green".into()])).into(),
                json!("red").into(),
            ]).await?;
            io.components().call("info", vec!["Saved".into()]).await?;
            io.components().call("task", vec!["Index".into(), ComponentArgument::task(|_| Ok(true))]).await?;
            io.line(&format!("Choice:{color}"));
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`ComponentArgument::Value` carries JSON data. Display calls return JSON null, questions return their existing values, and confirmation returns a JSON boolean. `Completion` accepts the existing `CompletionCallback`; `ComponentArgument::task` owns a compiled `FnOnce` callback, including borrowed `Send` state for the duration of the call. It runs once and retains task finalization before error propagation. Strings are data, not executable function names. `Options` accepts `OutputOptions`. Integer options accept one verbosity and one format flag from the documented constants; conflicting masks and invalid arguments return errors. Existing ownership, question cancellation and temporary-helper restoration rules still apply.

Invalid text arrays are rejected before rendering. An error cannot leave a partially compiled HTML template in a process output buffer.


### Custom console components {#custom-console-components}

Register compiled constructors in your application's Provider. Each dynamic call constructs a new `RenderableComponent`, gives it the original output context, awaits `render` and then releases the instance. The constructor is shared within its application's `ComponentRegistry`; the mutable component instance is not shared. Register `BadgeProvider` in the normal Provider list and use `routing.commands(register_custom_components)` in the routing callback.

```rust
use openrust::{
    console::{AsOutput as _, AsyncCommandCallback, ConsoleError, ConsoleFuture, OutputFormat,
        view::components::{ComponentArgument, ComponentConstructor, ComponentContext, ComponentRegistry, RenderableComponent}},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    support::{ProviderResult, ServiceProvider, facades::Artisan},
};
use serde_json::{Value, json};
use std::sync::Arc;
struct Badge<'a>(ComponentContext<'a>);
struct BadgeConstructor;
impl ComponentConstructor for BadgeConstructor {
    fn make<'a>(&'a self, output: ComponentContext<'a>) -> Result<Box<dyn RenderableComponent + 'a>, ConsoleError> {
        Ok(Box::new(Badge(output)))
    }
}
impl RenderableComponent for Badge<'_> {
    fn render<'a>(&'a mut self, parameters: Vec<ComponentArgument<'a>>) -> ConsoleFuture<'a, Result<Value, ConsoleError>> {
        Box::pin(async move {
            let label = match parameters.first() {
                Some(ComponentArgument::Value(Value::String(label))) => label,
                _ => return Err(ConsoleError::new("需要文本标签")),
            };
            self.0.as_output().writeln(&format!("Badge:{label}"), OutputFormat::Raw)?;
            Ok(json!({"label": label}))
        })
    }
}
struct BadgeProvider;
impl ServiceProvider for BadgeProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> std::pin::Pin<Box<dyn std::future::Future<Output = ProviderResult> + Send + 'a>> {
        Box::pin(async move {
            app.container().make::<ComponentRegistry>()?.register("Badge", Arc::new(BadgeConstructor))?;
            Ok(())
        })
    }
}
fn register_custom_components() -> Result<(), ConsoleError> {
    Artisan::command_with("components:badge", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let result = io.components().call("Badge", vec!["Ready".into()]).await?;
            io.line(&result.to_string());
            Ok(0)
        })
    }))?;
    Ok(())
}
```

Names may contain namespace separators, for example `Widgets\Badge`. Registration is case insensitive and rejects duplicate names, invalid names and existing built-in component names. Constructors and their destructors run outside registry locks. Constructor and render errors propagate; cancellation releases the component and its output borrow.

`Factory::new` records the current application container for custom-component lookup. Entering another application's scope does not change that registration owner. Standalone consumers can use `Factory::with_registry(&mut output, registry)` with an explicit `Arc<ComponentRegistry>`. Data and callbacks still use `ComponentArgument`.

`ComponentContext` implements `AsOutput`. `question_style()` returns the original question style or a runtime error before a prompt is printed. Custom output adapters implement `ComponentOutput::component_context`: return `ComponentContext::Style` to retain question input, or `ComponentContext::Output` for an ordinary stream. The default `ComponentOutput::question_style` follows this context; existing explicit question-style overrides remain valid for built-in questions.


### Component data and question scopes {#component-data-scopes}

`Component` is a reusable composition base. Construct it with a borrowed `ComponentOutput`, or use `from_context` inside a registered component constructor. `get_output` and `AsOutput` borrow the original output; `question_style` exposes its existing question capability without replacing input.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError, OutputFormat, OutputStyle, Question,
        view::components::{Component, DefaultMutatorConstructor, mutators::EnsureNoPunctuation}},
    support::facades::Artisan,
};
use serde_json::json;
fn register_component_data() -> Result<(), ConsoleError> {
    Artisan::command_with("components:data", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut style = OutputStyle::new(input, output);
            let mut component = Component::new(&mut style);
            let mutator = DefaultMutatorConstructor::<EnsureNoPunctuation>::new();
            let data = component.mutate(json!({"message": "Created [report].", "active": true}), &[&mutator])?;
            let mut calls = 0;
            let name = component.using_question_helper(async |mut style| {
                calls += 1;
                let question = Question::new("Name", Some(json!("Guest")))?;
                style.ask_question(&question).await
            }).await?;
            component.get_output().writeln(
                format!("Data:{data}; Name:{name}; Calls:{calls}").as_str(), OutputFormat::Raw,
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`mutate` runs constructors in order, creating each mutator once per pass and applying it to each top-level value. Arrays retain their positions and objects retain their keys. An empty constructor list returns the original data. `DefaultMutatorConstructor<M>` uses `M::default`; a custom `MutatorConstructor` can create a stateful mutator or return a construction error. An error stops the remaining pipeline.

`Mutator::apply` remains the string interface. `apply_value` handles JSON values and can be overridden by custom mutators. Removing punctuation retains the original value when no change is needed; numbers, booleans and arrays are not silently converted to strings. Highlighting casts values to text. Relative-path replacement retains values when no application base path is bound; with a base path, an array subject keeps its keys and converts each immediate value, matching string replacement behavior.

`using_question_helper` accepts a lending async closure. It temporarily installs the component helper, then restores the exact previous helper on success, error, panic unwinding or cancellation. An uninitialized helper is restored to the ordinary default helper. Borrowed local state can be updated inside the closure. Plain outputs fail before the closure is called. Prefer `Result` for recoverable failures.

The callback receives a `QuestionStyleReference`, a short-lived view of the original style implementing `QuestionStyle` and `AsOutput`. Bind it as `async |mut style|`. This named reference makes the borrow lifetime explicit for `Send` command handlers; it does not allocate another style or copy input.


### Compiling component markup {#component-markup-compilation}

`Component::compile(view, data)` returns the component's HTML markup. It does not write terminal output. The built-in compiler reuses Blade and embeds four templates; the immutable compiled programs are shared, while data remains local to each call. It neither executes source files at runtime nor writes a compiled-view directory. Changes to embedded templates require rebuilding the binary.

| View | Required data keys |
| --- | --- |
| `alert` | `content` |
| `line` | `marginTop`, `bgColor`, `fgColor`, `title`, `content` |
| `bullet-list` | `elements` |
| `two-column-detail` | `first`, `second` |

These are template data keys, so their spelling remains unchanged. Content is HTML escaped; line style values and the title use the template's raw interpolation. `elements` accepts a list or keyed entries of scalar values. Missing variables, invalid types and unknown built-in views return `ConsoleError`.

```rust
use openrust::{
    console::{AsyncCommandCallback, ConsoleError, OutputFormat,
        view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}},
    support::facades::Artisan,
};
use serde_json::{Value, json};
struct HeadingCompiler;
impl ComponentViewCompiler for HeadingCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        if view == "heading" {
            let text = data["text"].as_str().ok_or_else(|| ConsoleError::new("需要标题文本"))?;
            return Ok(format!("<strong>{}</strong>", text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")));
        }
        BuiltinComponentViewCompiler::new().compile(view, data, output)
    }
}
fn register_component_compilation() -> Result<(), ConsoleError> {
    Artisan::command_with("components:compile", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            let html = component.compile("alert", json!({"content": "Compiled <report>"}))?;
            component.get_output().writeln(format!("Builtin:{html}").as_str(), OutputFormat::Raw)?;
            component.set_view_compiler(Some(Box::new(HeadingCompiler)));
            let html = component.compile("heading", json!({"text": "Ready"}))?;
            component.get_output().writeln(format!("Custom:{html}").as_str(), OutputFormat::Raw)?;
            component.set_view_compiler(None);
            Ok(0)
        })
    }))?;
    Ok(())
}
```

A `ComponentViewCompiler` is owned by its component and receives the original output context. It may retain instance state, return errors or delegate to `BuiltinComponentViewCompiler`. `set_view_compiler(None)` restores the default compiler. Compilation is synchronous; prepare asynchronous data before compiling markup.

The view selector is separate from template data. A data key named `view` cannot redirect compilation, and data cannot replace compiler-local variables. Custom view sources belong in a custom compiler rather than a path passed to the built-in catalog.

### Rendering component markup {#component-markup-rendering}

`render_view` compiles with the component's current compiler, then renders that HTML into its original output. `render_view_with` passes verbosity and formatting options to the same output. Data is already prepared at this level: this method does not run the concrete components' punctuation or highlighting mutators again.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputFormat, view::components::Component};
use openrust::support::facades::Artisan;
use serde_json::json;
fn register_component_rendering() -> Result<(), ConsoleError> {
    Artisan::command_with("components:render", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.render_view("line", json!({
                "marginTop": 1, "bgColor": "blue", "fgColor": "white",
                "title": "info", "content": "Rendered <report>"
            }))?;
            component.render_view_with("bullet-list", json!({"elements": ["First", "Second"]}), OutputFormat::Plain)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

The default renderer uses an HTML parser and the existing output formatter. It supports the four built-in templates, inline/block/flex layout, margins, padding, fixed/full/fractional width, minimum/maximum width, text alignment and case, preset colors and color variants, bold/italic/underline/strikethrough, links and repeated flex content. This is not a complete terminal HTML/CSS engine: table/code/pre/list renderers, custom style repositories remain unsupported. Unsupported styles return errors rather than silently dropping layout. Width and padding are bounded, and nesting is limited to 256 levels.

A `ComponentViewRenderer` receives the actual compiled HTML, `OutputOptions` and the original `ComponentContext`. Install an owned renderer with `set_view_renderer(Some(Box::new(renderer)))`; it may maintain per-instance state, delegate to `BuiltinComponentViewRenderer`, or return errors. `set_view_renderer(None)` restores the default. A custom compiler's markup follows this same path; it is not replaced by a lookup of the built-in view name. Rendering does not change a global terminal output. Compile failures do not invoke the renderer; rendering failures preserve writes already performed and propagate to the caller.

The backend parses HTML5. General malformed-markup recovery and HTML4-only compatibility have not been closed by the built-in template tests. Explicit `strong`, `italic`, `underline`, `line-through` and `invisible` styles emit terminal escape sequences, including with Raw output or decoration disabled; `font-bold` uses the output formatter instead.

### Component colors and breakpoints {#component-color-breakpoints}

The terminal renderer supports its preset palette, including `text-amber-200`, `bg-slate-900`, basic colors and bright names such as `text-brightgreen`. This palette has fixed names and shades; it does not accept every CSS color expression. Invalid colors return errors before writing the rendered layout. Raw mode below lets you inspect the generated formatter tags.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct PaletteCompiler;
impl ComponentViewCompiler for PaletteCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        if view == "palette" {
            return Ok("<span class='bg-slate-900 text-amber-200 px-1 sm:px-2'>Palette</span>".into());
        }
        BuiltinComponentViewCompiler::new().compile(view, data, output)
    }
}
fn register_component_colors() -> Result<(), ConsoleError> {
    Artisan::command_with("components:colors", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(PaletteCompiler)));
            component.render_view("palette", json!({}))?;
            component.render_view_with("palette", json!({}), OutputFormat::Raw)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

Responsive prefixes activate at terminal widths `sm:64`, `md:76`, `lg:102`, `xl:128` and `2xl:153`. Unprefixed classes apply first, followed by active prefixes in ascending breakpoint order. An inactive prefix does not resolve its style, so an inactive unknown style does not raise an error. Widths refer to terminal columns, not browser pixels.

Class separation respects whitespace inside square brackets, for example `content-repeat-[. ]`; a nonbreaking space is not a class separator. Original class names are retained: a prefixed `sm:flex-1` does not create the unprefixed `flex-1` marker used to determine flexible growth. Custom style repositories and the remaining layout features are still outside the supported subset.

### Component sizing and alignment {#component-sizes-and-alignment}

Use `w-1/2`, `w-2/3` or `w-full` for fractional widths, and numeric `min-w-10` / `max-w-30` for limits. Fractions use the inherited width and account for the element's original horizontal margins and padding. A zero denominator returns an error; it does not silently select the full terminal width.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct ColumnsCompiler;
impl ComponentViewCompiler for ColumnsCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        match view {
            "columns" => Ok("<div class='w-20 justify-between'><span>A</span><span>B</span></div>".into()),
            "half" => Ok("<span class='w-1/2'>Half</span>".into()),
            _ => BuiltinComponentViewCompiler::new().compile(view, data, output),
        }
    }
}
fn register_component_sizes() -> Result<(), ConsoleError> {
    Artisan::command_with("components:sizes", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(ColumnsCompiler)));
            component.render_view("columns", json!({}))?;
            component.render_view("half", json!({}))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

`justify-between`, `justify-evenly`, `justify-around` and `justify-center` distribute remaining space between children. The first example fixes the container at 20 columns and puts 18 spaces between A and B. These rules also apply to a non-flex container. If the remaining space is insufficient, child content is retained without adding distribution padding. Rounding uses the renderer's existing floating-point floor/ceil rules.

Width arguments retain their numeric or text representation. Mixed fraction/minimum-width expressions compare those representations before resolving columns: `w-full min-w-2` selects two columns. Prefer numeric limits and verify composed layouts rather than treating every combination as CSS computed-width arithmetic.

A flexible item first renders and caches its nested content; changing the item's width then reformats that cached content. Nested full-width children can therefore behave differently from assigning all flex widths before rendering descendants. Each call has its own tree and inherited-property snapshots. Invalid layout errors propagate through the same renderer and do not poison later requests. General style-method dispatch and the remaining specialized HTML renderers are still incomplete.

### Component text transformations {#component-text-transforms}

`snakecase` inserts underscores at camel-case boundaries while preserving existing whitespace. `prepend-[X]` and `append-[Y]` retain the brackets: the example prints `[X]mixed_words[Y]`. Repeating one transformation updates its argument without changing its original execution position. `truncate-4` uses a four-column limit including the default `…` suffix, producing `Mix…`; without a positive limit it uses the element width minus padding. Fractional widths are resolved before truncation.

Style method names use ASCII case-insensitive dispatch: `W-1/2` and `FONT-BOLD` work. The original class string remains significant for layout markers such as `flex-1`; changing its case or adding a responsive prefix does not create that exact marker. Numeric class arguments are converted to integers before checking the destination parameter type. Thus `prepend-1` returns an error rather than silently converting a number into text. `font-normal` explicitly disables inherited bold, while a `<b>` tag applies its own bold style after classes.

The built-in text path does not expose the renderer dependency's standalone style objects or custom style/color repository. Specialized table and code elements remain outside the implemented HTML subset.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct TextCompiler;
impl ComponentViewCompiler for TextCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        match view {
            "text" => Ok("<span class='snakecase prepend-[X] append-[Y]'>MixedWords</span>".into()),
            "short" => Ok("<span class='truncate-4'>MixedWords</span>".into()),
            _ => BuiltinComponentViewCompiler::new().compile(view, data, output),
        }
    }
}
fn register_component_text() -> Result<(), ConsoleError> {
    Artisan::command_with("components:text", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(TextCompiler)));
            component.render_view("text", json!({}))?;
            component.render_view("short", json!({}))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Lists, definitions and rules {#component-list-elements}

Use `ul` / `ol` with direct `li` children; text nodes are retained without taking a number. Unordered lists default to bullets and accept `list-square` / `list-none`. Ordered lists count only numbered entries, so the example renders `1. First` and `2. Second`; the skipped entry has no number. Marker checks use the original class names. A parent list appends styles during construction, reapplying the item's default block style; an item's pre-existing text transformations still keep their original execution order.

A `dl` accepts `dt` and `dd` elements, with bold terms and a four-column left margin for definitions by default. Invalid direct child elements return an error. `hr` applies its border after width processing: `w-12` produces twelve rule characters. A zero content width can still fill the inherited width at this later border stage. The numeric `border-t` argument does not set thickness. Table and code renderers and custom style/color repositories remain separate unfinished capabilities.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct ListCompiler;
impl ComponentViewCompiler for ListCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        match view {
            "list" => Ok("<div><ul><li>Alpha</li><li>Beta</li></ul><ol><li>First</li><li class='list-none'>Skipped</li><li>Second</li></ol><dl><dt>Term</dt><dd>Definition</dd></dl><hr class='w-12'></div>".into()),
            _ => BuiltinComponentViewCompiler::new().compile(view, data, output),
        }
    }
}
fn register_component_lists() -> Result<(), ConsoleError> {
    Artisan::command_with("components:lists", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(ListCompiler)));
            component.render_view("list", json!({}))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Preformatted output {#component-preformatted-output}

`pre` preserves line content instead of collapsing whitespace. It removes at most one empty first and last line, pads every remaining line to the maximum UTF-8 byte length plus three spaces, then renders each line through the normal div styles. Multibyte text therefore does not use terminal-column width for this initial padding step. The example emits a leading line break and `One   ` / `Two   `.

Inner tags remain literal markup rather than recursively registered components; output options still determine how the final formatter handles them. The preformatted result is opaque to parent styles, while layout can measure its rendered content. Empty and hidden results remain valid elements. Direct preformatted children are rejected by list child-type checks when they are not moved outside the list by HTML recovery. CRLF, comments, explicit empty attributes and minimized boolean attributes retain their established serialization distinctions. General malformed-HTML recovery remains a separate unfinished capability.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct PreCompiler;
impl ComponentViewCompiler for PreCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        match view {
            "pre" => Ok("<pre>One\nTwo</pre>".into()),
            _ => BuiltinComponentViewCompiler::new().compile(view, data, output),
        }
    }
}
fn register_component_pre() -> Result<(), ConsoleError> {
    Artisan::command_with("components:pre", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(PreCompiler)));
            component.render_view("pre", json!({}))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### HTML table output {#component-html-tables}

Use the built-in Table pipeline from component markup. `style` selects a named table style; `thead`, `tbody` and `tfoot` supply headers, rows, titles and footer separators. Cells support `align`, `rowspan`, `colspan` and the existing text/color classes. Header cells apply strong text, and `<br>` inside a cell becomes a line break. Invalid styles or alignment propagate errors.

The table first renders through its own decorated buffer before entering the component layout. Its ANSI output can therefore remain present even when the outer output is undecorated. HTML title styles use a per-render copy of the selected named style, preventing temporary colors from modifying later requests in a long-running application. Direct Table API shared-style behavior is unchanged. Custom style/color repositories and general malformed-HTML recovery remain unfinished.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct TableCompiler;
impl ComponentViewCompiler for TableCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        match view {
            "table" => Ok("<table style='box'><thead title='Report'><tr><th>Name</th><th>Value</th></tr></thead><tbody><tr><td>Alpha</td><td align='right'>12</td></tr></tbody></table>".into()),
            _ => BuiltinComponentViewCompiler::new().compile(view, data, output),
        }
    }
}
fn register_component_table() -> Result<(), ConsoleError> {
    Artisan::command_with("components:table", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(TableCompiler)));
            component.render_view("table", json!({}))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Code snippets {#component-code-snippets}

`code` renders numbered lines with a marker on the absolute line selected by `line`; `start-line` defaults to 1 and is clamped to at least 1. A nonzero marker outside the snippet still reserves marker space. Blank boundary lines are trimmed, CRLF is normalized, and an existing whitespace-only line determines the indentation prefix removed from matching lines. The code node's `class` does not set the token theme.

The fixed snippet contract uses PHP lexical categories, including short tags, strings and comments. Other text is rendered as inline text; this is not a dedicated Rust or general multi-language highlighter. Tokenization runs entirely in Rust, without a PHP executable or runtime. Token groups, line numbers and marks use the same component styles and output formatter; some strong/italic ANSI modifiers remain present in undecorated output. Extremely large line offsets preserve integer/float text rules, while an unrepresentable line-array key returns an error. Custom style/color repositories and the remaining standalone terminal extension interfaces are still unfinished.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError,
    view::components::{BuiltinComponentViewCompiler, Component, ComponentContext, ComponentViewCompiler}};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};
struct CodeCompiler;
impl ComponentViewCompiler for CodeCompiler {
    fn compile(&mut self, view: &str, data: Value, output: &mut ComponentContext<'_>) -> Result<String, ConsoleError> {
        match view {
            "code" => Ok("<code start-line='8' line='9'>first line\nsecond line</code>".into()),
            _ => BuiltinComponentViewCompiler::new().compile(view, data, output),
        }
    }
}
fn register_component_code() -> Result<(), ConsoleError> {
    Artisan::command_with("components:code", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(CodeCompiler)));
            component.render_view("code", json!({}))?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Time and delay helpers {#component-time-helpers}

`InteractsWithTime` supplies `seconds_until`, `available_at`, `parse_date_interval`, `current_time` and `run_time_for_humans`. Task also exposes its four inherited delay/date methods directly; its existing duration override remains effective through the trait. Implementers select an error type that accepts `DateError`, so existing command error handling is preserved.

`TimeDelay` accepts an `i64`, a `Date` or a `DateInterval`. Integer delays retain their sign; absolute dates produce a nonnegative remaining duration and retain their timestamp for availability. A calendar interval is resolved against the current date factory, preserving calendar months and local days across DST; it is not reduced to a fixed number of seconds. Year/month/day components normalize together before adding the fixed-duration component. Parsing returns a date or seconds without mutating the original value. Negative epoch timestamps use whole seconds rounded down.

Pass `0` explicitly for the default availability offset: Rust has no omitted positional arguments. `available_at` resolves relative seconds from the date factory, not an overridden `current_time`; only date-based `seconds_until` subtracts that hook. Frozen clocks follow the existing application/request/task scope, while elapsed-time display still uses wall time. Calendar intervals outside the existing native date range return checked errors. Integer availability timestamps retain signed 64-bit wraparound; the minimum integer follows the existing date-modification fallback. These helpers do not replace queue scheduling or claim the entire date library is complete.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, view::components::Task};
use openrust::support::{DateError, InteractsWithTime, facades::Artisan};
struct RetryClock;
impl InteractsWithTime for RetryClock { type Error = DateError; }
fn register_time_helpers() -> Result<(), ConsoleError> {
    Artisan::command_with("components:time", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let clock = RetryClock;
            assert_eq!(clock.seconds_until(-5)?, -5);
            let mut task = Task::new(output);
            let current = task.current_time()?;
            let available = task.available_at(60)?;
            assert!(available >= current + 60);
            let runtime = InteractsWithTime::run_time_for_humans(&mut task, 0.0, Some(0.1))?;
            drop(task);
            output.comment(&format!("delay=-5; runtime={runtime}"));
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Console helper tools {#console-helper-tools}

Use `Helper` for display width, grapheme count, and substring operations. `width` follows the fixed console width tables and counts each consecutive run of control characters once. `length` and `substr` use Unicode 17 grapheme clusters. A negative start counts from the end, a negative length trims from the end, and slices use NFC. The corresponding byte methods accept non-UTF-8 input and use byte counts and offsets for it.

`format_time` uses one unit of precision by default and `format_time_with` accepts an explicit precision. `format_memory` formats a signed byte count. `remove_decoration` uses the supplied formatter, strips SGR and terminal hyperlinks, and restores the previous decoration setting on success. A formatter error is returned with decoration disabled, matching the fixed helper lifecycle. The QuestionHelper types expose these inherited tools directly.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, Helper, OutputFormatter, QuestionHelper};
use openrust::support::facades::Artisan;

fn register_helper_tools() -> Result<(), ConsoleError> {
    Artisan::command_with("helpers:measure", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let text = Some("界e\u{301}");
            let width = Helper::width(text);
            let length = QuestionHelper::length(text);
            let last = Helper::substr(text, -1, None);
            let elapsed = Helper::format_time_with(61.001, 2)?;
            let formatter = OutputFormatter::new(true);
            let label = Helper::remove_decoration(&formatter, Some("<info>Ready</info>"))?;
            output.comment(&format!("{label} {width}/{length} {last} {elapsed}"));
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Console helper sets {#console-helper-sets}

A `HelperSet` registers each `HelperInterface` instance under its canonical name and, optionally, a case-sensitive alias. Replacing a name keeps the position of that name and preserves existing aliases that still point to the previous instance. `get_iterator` captures the registration order and helper references at the time of the call. Missing names produce a `HelperNotFound` error. Build a collection from several named or unnamed entries with `from_helpers`.

Use `Helper` to store the association in a custom helper. The set owns the registered instances and each helper holds a weak reference back to its last set. A manual association change leaves the registry entries in place. The default and component question helpers expose this association directly.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, DefaultQuestionHelper, HelperSet,
};
use openrust::support::facades::Artisan;
use std::sync::Arc;

fn register_helper_set() -> Result<(), ConsoleError> {
    Artisan::command_with("helpers:lookup", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let helpers = HelperSet::new();
            let question = Arc::new(DefaultQuestionHelper::new());
            helpers.set(question.clone(), Some("ask"));
            let resolved = helpers.get("ask").map_err(ConsoleError::from_source)?;
            assert!(question.get_helper_set().unwrap().same_set(&helpers));
            output.comment(&format!("{} has {} entries", resolved.get_name(), helpers.get_iterator().count()));
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Formatter and debug helpers {#console-formatter-helpers}

`FormatterHelper` builds styled markup for sections and blocks. Sections default to the `info` style. Blocks escape supplied text and pad their rows to the same width. Call `format_block_with` for the large variant, which adds blank rows above and below. `truncate_with` compares display width before slicing graphemes and appending the suffix.

`DebugFormatterHelper` uses a session ID to generate a start line, output and error prefixes, and a result line. Starting a session again resets its stream state and selects the next border color. The first line after a stream change receives a new prefix. Calls to unknown sessions return an error.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, DebugFormatterHelper, FormatterHelper};
use openrust::support::facades::Artisan;
use openrust::console::{AsOutput, OutputFormat};

fn register_formatter_helpers() -> Result<(), ConsoleError> {
    Artisan::command_with("helpers:format-example", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let formatter = FormatterHelper::new();
            output.as_output().writeln(&formatter.format_section("check", "Ready"), OutputFormat::Normal)?;
            let debug = DebugFormatterHelper::new();
            output.as_output().writeln(&debug.start("report", "Running"), OutputFormat::Normal)?;
            output.as_output().writeln(&debug.progress("report", "Processing", false)?, OutputFormat::Normal)?;
            output.as_output().writeln(&debug.stop("report", "Done", true)?, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Process helper {#console-process-helper}

Register `ProcessHelper` and `DebugFormatterHelper` in the same helper set. This example requires Git on the executable search path. Pass literal arguments or a configured `PendingProcess`.

`run` returns the completed result even when the process exits unsuccessfully. `must_run` preserves that result in the underlying process error. The default `VeryVerbose` threshold shows the command and its result, and `Debug` also shows live output. Terminal diagnostics use stderr. A selected output section or capture buffer retains its destination. Use `run_with` and `must_run_with` to set the threshold, supply a failure message or receive the original output bytes. To wrap a callback independently, start a session on the registered debug formatter, then pass its ID to `wrap_callback`. Processes configured without capture retain their original output settings.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, DebugFormatterHelper, HelperSet, ProcessHelper,
};
use openrust::support::facades::Artisan;
use std::sync::Arc;

fn register_process_helpers() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:git-version", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let helpers = HelperSet::new();
            let process = Arc::new(ProcessHelper::new());
            helpers.set(Arc::new(DebugFormatterHelper::new()), None);
            helpers.set(process.clone(), None);
            let result = process.must_run(output, ["git", "--version"]).await?;
            output.comment(String::from_utf8_lossy(result.output()).trim());
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Application and command helper sets {#command-helper-sets}

Each console application initializes its own helper set with `formatter`, `debug_formatter`, `process`, and `question`. In a running command, use `Input::get_helper` or `CommandIo::get_helper` to look up a helper by name. The example below requires Git on the executable search path.

During registration, `Artisan::get_helper_set` returns the current application set. `Artisan::set_helper_set` changes the set inherited by commands registered later. Existing commands retain their set. To replace one command’s set, use `Artisan::set_command_helper_set` with its name or alias. Mutating a shared set affects the commands that hold that set. An unknown helper returns an error.

```rust
use openrust::console::{AsyncCommandCallback, ConsoleError, ProcessHelper};
use openrust::support::facades::Artisan;
use std::{any::Any, sync::Arc};

fn register_default_helpers() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:helpers", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let helper: Arc<dyn Any + Send + Sync> = input.get_helper("process")?;
            let process = helper.downcast::<ProcessHelper>()
                .map_err(|_| ConsoleError::new("进程助手类型不匹配"))?;
            let result = process.must_run(output, ["git", "--version"]).await?;
            output.comment(String::from_utf8_lossy(result.output()).trim());
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Custom terminal styles and colors {#terminal-style-repository}

Create a `StyleRepository` and pass it to the built-in renderer. Clones share registrations. Independent repositories can use the same names with different behavior. Register a custom class with `create` or `create_with`. The callback receives the current style context, and each `apply` on the registered handle appends classes to run after the callback.

Colors use hexadecimal values such as `#a855f7` or `#a5f`. To use a color as `text-brand-500` or `bg-brand-500`, register the exact key `brand-500`. Custom names are case-sensitive. An exact registered class takes precedence over built-in processing, including responsive prefixes. Re-registering a name replaces its entry. Existing handles keep their original definitions. Nested custom styles return an error at the rendering depth limit so a cycle cannot terminate the application.

```rust
use openrust::console::{
    AsOutput, AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{
        BuiltinComponentViewRenderer, ComponentContext, ComponentViewRenderer, StyleRepository,
    },
};
use openrust::support::facades::Artisan;

fn register_style_repository() -> Result<(), ConsoleError> {
    let styles = StyleRepository::new();
    styles.create("brand-500").color("#a855f7")?;
    styles
        .create_with("status", |element, _| {
            element.uppercase();
            Ok(())
        })
        .apply("font-bold text-brand-500");

    Artisan::command_with("tools:status-style", AsyncCommandCallback::new(move |_, _, output| {
        let styles = styles.clone();
        Box::pin(async move {
            BuiltinComponentViewRenderer::with_styles(styles).render(
                "<span class='status'>Ready for work</span>",
                OutputFormat::Normal.into(),
                &mut ComponentContext::Output(output.as_output()),
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Typed terminal style methods {#typed-terminal-style-methods}

Inside a registered callback, `TerminalStyles` exposes typed methods for colors, spacing, sizing, text transformations, and layout. Integer and fractional widths use `StyleArgument::Integer` and `StyleArgument::Text`, respectively. The renderer applies these settings to the current element.

`set_style` records a class name for checks with `has_style`. Use `add_style` to resolve and apply a class string. A direct method such as `font_bold` changes the formatting without adding a class marker.

```rust
use openrust::console::{
    AsOutput, AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{
        BuiltinComponentViewRenderer, ComponentContext, ComponentViewRenderer, StyleArgument,
        StyleRepository,
    },
};
use openrust::support::facades::Artisan;

fn register_terminal_styles() -> Result<(), ConsoleError> {
    let styles = StyleRepository::new();
    styles.create_with("report-label", |style, _| {
        style.uppercase().font_bold();
        style.w(StyleArgument::Integer(24))?.px(1)?.text("cyan")?;
        Ok(())
    });

    Artisan::command_with("tools:report-label", AsyncCommandCallback::new(move |_, _, output| {
        let styles = styles.clone();
        Box::pin(async move {
            BuiltinComponentViewRenderer::with_styles(styles).render(
                "<span class='report-label'>Report ready</span>",
                OutputFormat::Normal.into(),
                &mut ComponentContext::Output(output.as_output()),
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Terminal elements {#typed-terminal-elements}

Use `TerminalElement::new` for a plain element or `from_styles` to resolve its default and supplied classes. Elements accept text or ordered children. Use `from_styles_with` to supply a custom style repository. `configure` exposes the typed methods on the current element’s style.

`set_content` constructs a new element that shares the same style settings and starts with its own content. Use `to_markup` to obtain the styled text, or `render` to write it through the selected output. Both return rendering errors to the caller.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{TerminalChild, TerminalElement, TerminalElementKind},
};
use openrust::support::facades::Artisan;

fn register_terminal_elements() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:terminal-element", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let prefix = TerminalElement::from_styles(TerminalElementKind::Span, "Status", "font-bold")?;
            let mut line = TerminalElement::from_styles(
                TerminalElementKind::Div,
                vec![TerminalChild::from(prefix), TerminalChild::from(" ready")],
                "text-cyan",
            )?;
            line.render(output, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Standalone terminal styles {#standalone-terminal-styles}

Construct standalone `TerminalStyles` to apply formatting to text without creating an element. `with_default_styles` stores the default class names. `add_style` applies them together with the supplied classes. `format` returns styled markup.

`get_length` measures display columns and ignores formatter markup. For a standalone style with no content, `get_inner_width` subtracts left and right margins from zero. `get_parent_width` accepts ancestor constraints from the outermost to the innermost element.

```rust
use openrust::console::{
    AsOutput, AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::TerminalStyles,
};
use openrust::support::facades::Artisan;

fn register_standalone_styles() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:standalone-style", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut styles = TerminalStyles::new().with_default_styles(["font-bold", "text-cyan"]);
            styles.add_style("ml-2")?;

            let message = "Available";
            let width = styles.get_length(Some(message));
            let formatted = styles.format(&format!("{message}: {width} columns"))?;

            output.as_output().writeln(&formatted, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Standalone style properties {#terminal-style-properties}

`get_properties` reads the current values of standalone styles. `with` recursively replaces supplied keys and array positions. Existing items remain when an update supplies an empty array. `set_properties` replaces the complete map and leaves text modifiers in place.

The map retains the formatting keys, including `isFirstChild`, `colors`, `options`, and `styles`. The default style includes `isFirstChild`. Supply this key when replacing the entire map if the result will be formatted.

```rust
use openrust::console::{
    AsOutput, AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::TerminalStyles,
};
use openrust::support::facades::Artisan;
use serde_json::{Map, json};

fn register_style_properties() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:style-properties", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut styles = TerminalStyles::new();
            styles.with(Map::from_iter([
                ("styles".into(), json!({ "ml": 2 })),
                ("colors".into(), json!({ "fg": "blue" })),
            ]))?;
            styles.with(Map::from_iter([
                ("colors".into(), json!({ "bg": "white" })),
            ]))?;

            output.as_output().writeln(&styles.format("Properties ready")?, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Element style attachment {#terminal-style-attachment}

Use `TerminalElement::with_styles` to attach a standalone style, including its properties and default class names. `get_properties`, `set_properties`, and `with` operate on the same style used by the element. Elements produced by `set_content` share that style.

`get_length(Some(text))` measures explicit text. `get_length(None)` and `get_inner_width` use the most recently attached live element. Rendering still uses the receiver’s own content. Once the latest element is dropped, the measurement uses the receiver’s content.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{TerminalElement, TerminalElementKind, TerminalStyles},
};
use openrust::support::facades::Artisan;

fn register_attached_styles() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:attached-style", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let style = TerminalStyles::new().with_default_styles(["text-cyan", "font-bold"]);
            let mut label = TerminalElement::with_styles(TerminalElementKind::Span, "Ready", style);
            label.configure(|styles| styles.add_style("ml-1").map(|_| ()))?;

            let mut next = label.set_content("Attached ready");
            let width = label.get_length(None)?;
            next.render(output, OutputFormat::Normal)?;
            output.comment(&format!("{width} columns"));
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Explicit style inheritance {#terminal-style-inheritance}

`inherit_from_styles` applies ancestor values to a standalone style or a terminal element. The child keeps its own assigned colors and bold setting. Missing values come from the parent.

Ancestor widths, margins, and padding are retained in order when computing fractional widths. Parent spacing applies to an element after the first child. The first child keeps its own margins.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{StyleArgument, TerminalElement, TerminalElementKind, TerminalStyles},
};
use openrust::support::facades::Artisan;

fn register_inherited_styles() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:inherited-style", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut parent = TerminalStyles::new();
            parent.text("cyan")?.w(StyleArgument::Integer(24))?.px(1)?;
            parent.font_bold();

            let mut element = TerminalElement::new(TerminalElementKind::Span, "Inherited ready");
            element.inherit_from_styles(&parent)?;
            element.render(output, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Custom text and style modifiers {#terminal-style-modifiers}

`TerminalStyleModifiers` stores two ordered groups of callbacks. Register text callbacks with `set_text`. They receive the current text, style properties, and ancestor properties before width calculation. Callbacks registered with `set_style` receive the adjusted text and style properties before markup is applied.

Attach the callbacks with `TerminalStyles::with_modifiers`. A callback with an existing name replaces it in that group without changing its position. Built-in transformations follow the custom callbacks at each stage. A callback error stops formatting and reaches the caller.

```rust
use openrust::console::{
    AsOutput, AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{TerminalStyleModifiers, TerminalStyles},
};
use openrust::support::facades::Artisan;

fn register_style_modifiers() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:style-modifiers", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut modifiers = TerminalStyleModifiers::new();
            modifiers.set_text("prefix", |value, _, _| Ok(format!("Result: {value}")));
            modifiers.set_style("punctuate", |value, _| Ok(format!("{value}!")));

            let mut style = TerminalStyles::new().with_modifiers(modifiers);
            style.text("green")?;
            let text = style.format("ready")?;
            output.as_output().writeln(&text, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Call an element method by name {#terminal-element-dispatch}

Use `TerminalElement::call` with a method name and JSON arguments. A query such as `get_length` returns `TerminalElementResult::Value`. A mutation or an unknown method returns a borrow of the same element, so later calls see the updated styles.

Invalid arguments and private method calls return `ConsoleError`. When supplying a Rust style object, use the typed `TerminalElement::with_styles` constructor.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError, OutputFormat,
    view::components::{TerminalElementKind, TerminalElementResult, TerminalStyles, TerminalElement},
};
use openrust::support::facades::Artisan;
use serde_json::json;

fn register_element_dispatch() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:element-dispatch", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut element = TerminalElement::with_styles(
                TerminalElementKind::Span, "ready", TerminalStyles::new(),
            );
            element.call("prepend", &[json!("Result: ")])?;
            if let TerminalElementResult::Value(length) = element.call("get_length", &[json!("ready")])? {
                assert_eq!(length, json!(5));
            }
            element.render(output, OutputFormat::Normal)?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Recover terminal HTML fragments {#terminal-html-recovery}

The built-in renderer follows HTML4 fragment recovery for terminal views. A self-closing styled span remains empty, and following text keeps its own style. The examples also cover mismatched tags and standard HTML4 entity references.

A fragment with markup must have a renderable first body child. If preparing the fragment fails, the renderer returns a `ConsoleError` to the command.

```rust
use openrust::console::{
    AsyncCommandCallback, ConsoleError,
    view::components::{Component, ComponentContext, ComponentViewCompiler},
};
use openrust::support::facades::Artisan;
use serde_json::{Value, json};

struct Markup;
impl ComponentViewCompiler for Markup {
    fn compile(
        &mut self, html: &str, _: Value, _: &mut ComponentContext<'_>,
    ) -> Result<String, ConsoleError> {
        Ok(html.to_owned())
    }
}

fn register_html_recovery() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:html-recovery", AsyncCommandCallback::new(|_, _, output| {
        Box::pin(async move {
            let mut component = Component::new(output);
            component.set_view_compiler(Some(Box::new(Markup)));
            component.render_view(
                r#"<div><span class="text-red"/>Result: ready</div>"#, json!({}),
            )?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```

### Bind a command component factory {#command-component-factory}

Bind `dyn CommandComponentFactory` in the application container, usually in a service provider. Artisan resolves the constructor for each execution and passes the parsed input and a borrow of the output stream. The returned `ComponentDispatch` is shared by the component handles obtained during that command.

Implement `handles_call` to intercept dynamic calls and `display_line` to customize the synchronous `info`, `success`, `warn` and `error` methods. The dispatch callback receives the component’s original output context even if the command later replaces its ordinary output. Constructor errors reach the caller before the command body runs.

```rust
use std::sync::Arc;
use openrust::console::{
    AsOutput, AsyncCommandCallback, ConsoleError, ConsoleFuture, Input, OutputOptions,
    OutputReference,
    view::components::{CommandComponentFactory, ComponentArgument, ComponentContext, ComponentDispatch},
};
use openrust::contracts::{container::Container, foundation::Application as _};
use openrust::foundation::Application;
use openrust::support::facades::Artisan;
use serde_json::{Value, json};

struct Labels;

impl CommandComponentFactory for Labels {
    fn make(
        &self, _: &Input, _: OutputReference<'_>,
    ) -> Result<Arc<dyn ComponentDispatch>, ConsoleError> {
        Ok(Arc::new(Self))
    }
}

impl ComponentDispatch for Labels {
    fn handles_call(&self, name: &str) -> bool {
        name == "label"
    }
    fn call<'a>(
        &'a self, _: &'a str, _: Vec<ComponentArgument<'a>>, _: ComponentContext<'a>,
    ) -> ConsoleFuture<'a, Result<Value, ConsoleError>> {
        Box::pin(async { Ok(json!("ready")) })
    }
    fn display_line(
        &self, name: &str, text: &str, options: OutputOptions, mut output: ComponentContext<'_>,
    ) -> Option<Result<(), ConsoleError>> {
        (name == "info").then(|| output.as_output().writeln(&format!("Result: {text}"), options))
    }
}

fn bind_component_factory(app: &Application) -> Result<(), ConsoleError> {
    app.container().instance::<dyn CommandComponentFactory>(Arc::new(Labels))
        .map_err(ConsoleError::from_source)?;
    Ok(())
}

fn register_component_factory() -> Result<(), ConsoleError> {
    Artisan::command_with("tools:component-factory", AsyncCommandCallback::new(|_, input, output| {
        Box::pin(async move {
            let mut io = input.io(output);
            let label = io.components().call("label", vec![]).await?;
            io.output_components().info(label.as_str().unwrap_or_default())?;
            Ok(0)
        })
    }))?;
    Ok(())
}
```
