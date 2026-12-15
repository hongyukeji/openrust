# Console Tests

## Running commands

Run an Artisan command with `TestApp::artisan`, passing arguments after the `artisan` program name. It runs the normal console kernel and returns its exit code, stdout, and stderr.

```rust
use openrust::testing::TestApp;

#[tokio::test]
async fn reports_command_success_and_failure() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| builder)?;
    let help = test.artisan(["help", "env"]).await;
    help.assert_successful();
    assert!(help.stdout.contains("env"));
    assert!(help.stderr.is_empty());

    let missing = test.artisan(["example:missing"]).await;
    missing.assert_exit_code(1);
    assert!(missing.stdout.is_empty());
    assert!(missing.stderr.contains("example:missing"));
    Ok(())
}
```

## Scripting an interactive command

Import `MakesConsoleRequests` from `openrust::testing::prelude`. Call `command` or `command_args` on the application and declare its expected prompts before awaiting the command.

```rust,ignore
app.command("make:member")
    .expects_question("Name?", "Taylor")
    .expects_confirmation("Continue?", true)
    .await
    .assert_successful()
    .assert_asked("Name?");
```

Use `expects_choice` and `expects_multiselect` with the values provided by the menu, or `expects_password` for hidden input. The test requires scripted prompts in order. Without a prompt script, the command uses available defaults and fails when a required answer is missing. Use `sends_signal(Signal::Interrupt)` to deliver a test signal after the command registers its handler and yields. Signals are scoped to the command invocation.

## Inspecting command output

Use `assert_successful` for exit code zero, `assert_exit_code` for a specific code, and `expects_output` for an exact stdout line. Use a subprocess to inspect output written directly to the process streams by a command.

`exit_code()` returns the process exit code as `u8`. Pass a `u8` to `assert_exit_code` instead of an `i32`. Raw values outside 0 through 255 map to 1, just as in Artisan. The `status` field retains the original `i32`. Failed assertions show the status, stdout and stderr.

Argument parsing errors exit with code 2 and write to stderr even in quiet mode. Do not combine `-q` with `-v`, including when the flags appear on opposite sides of the command name. Quiet mode suppresses help output.

Await `console.ask("Name?").required(true)` for a string, or use `ask_optional` for the earlier optional result. Without interaction, set an explicit default on `ask`, `password` and `confirm`. Script these with `expects_question`, `expects_password` and `expects_confirmation`. Do not combine `multiline()` with `autocomplete()`.

Captured commands report `console.is_interactive() == false`. Typed prompts use scripted answers or defaults instead of reading the keyboard. In a process, interactive prompts require terminal stdin and stderr. The `verbose`, `very_verbose` and `debug` methods write plain lines to stderr at `-v`, `-vv` and `-vvv` respectively. Assert these with `error_output()`.

`line()` writes literal text. Use `markup()` for styled text, `new_line()` for one blank line and `new_lines(count)?` for multiple lines. `ensure_written()?` takes the first pending write error. Further writes to that stream are skipped, but the other stream remains available.

`console.markup("<fg=sky-400>Ready</>")` writes a styled line to stdout. Captured output drops recognized tags and preserves invalid ones. Use `openrust::console::escape_markup` on interpolated text. `console.ensure_written()` reports a failed markup write.

`Console::info`, `step`, `success`, `warn`, `note` and `error` write to stderr and return `()`. Quiet mode keeps only `error`, which does not change the exit code. Captured messages omit terminal markers. For styled stdout, use `info_with`, `warn_with` or `error_with` with an explicit verbosity.

Typed prompts return `openrust::console::PromptError`. Match `NonInteractive` for missing input, `InvalidConfiguration` for conflicting options, `InvalidChoice` for invalid menu values, `InvalidAnswer` for validation failures and `Io` for terminal errors. Propagating `Cancelled` through `ConsoleError` exits with 130; other prompt errors exit with 1.

With `--no-interaction` (`-n`), prompts record the question and use the default without consuming scripted answers. Unused expectations fail the test. Quiet mode (`-q`) alone still accepts scripted answers.

Use `openrust::console::Choice::new(value, label)` with `Console::choice` or `multiselect`. Script option values, not labels, with `expects_choice` or `expects_multiselect`. Enum values need no JSON conversion. Multiple selections follow menu order. Use `choice_json` for the previous JSON interface.
