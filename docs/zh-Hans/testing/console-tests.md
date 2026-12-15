# 控制台测试

## 运行命令

用 `TestApp::artisan` 运行 Artisan，传入 `artisan` 程序名之后的参数。它走正常的控制台内核，返回退出码、标准输出和标准错误。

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

## 编排交互命令测试

从 `openrust::testing::prelude` 导入 `MakesConsoleRequests`，在应用上调用 `command` 或 `command_args`，并在等待命令执行前声明预期问题。

```rust,ignore
app.command("make:member")
    .expects_question("Name?", "Taylor")
    .expects_confirmation("Continue?", true)
    .await
    .assert_successful()
    .assert_asked("Name?");
```

`expects_choice` 和 `expects_multiselect` 接收菜单中的选项值，`expects_password` 用于隐藏输入。测试按顺序核对预期问题。没有应答脚本时，命令使用可用的默认答案，缺少必填应答会执行失败。用 `sends_signal(Signal::Interrupt)` 安排测试信号，命令注册处理器并让出执行权后接收信号。信号仅在本次命令调用内生效。

## 检查命令输出

使用 `assert_successful` 验证退出码 0，使用 `assert_exit_code` 验证指定退出码，使用 `expects_output` 检查标准输出中的完整一行。需要检查命令直接写入进程的输出时，通过子进程运行。

`exit_code()` 返回进程退出码，`assert_exit_code` 的参数由 `i32` 改为 `u8`。与 Artisan 一致，超出 0 至 255 的状态映射为 1，原始 `i32` 仍保存在 `status` 字段。断言失败时会显示退出状态、标准输出和标准错误。

参数解析错误的退出码由 1 改为 2，即使在静默模式下也会写入标准错误。`-q` 和 `-v` 不能同时使用，分别放在命令名前后也会报错。静默模式会隐藏帮助输出。

等待 `console.ask("Name?").required(true)` 返回字符串，原可选返回值改用 `ask_optional`。非交互时，`ask`、`password` 和 `confirm` 需要显式默认值。测试中分别用 `expects_question`、`expects_password` 和 `expects_confirmation` 提供应答。`multiline()` 与 `autocomplete()` 不可同时使用。

捕获命令输出时，`console.is_interactive()` 返回 `false`，类型化提示使用脚本应答或默认值，不读取键盘。进程交互要求标准输入和标准错误均连接终端。`verbose`、`very_verbose`、`debug` 分别从 `-v`、`-vv`、`-vvv` 开始向标准错误写入纯文本行，可用 `error_output()` 检查。

`line()` 原样输出文本，样式标记请用 `markup()`。空一行用 `new_line()`，多行用 `new_lines(count)?`。`ensure_written()?` 取出首个待处理的写入错误，同一条流后续写入会被跳过，另一条流仍可使用。

`console.markup("<fg=sky-400>Ready</>")` 向标准输出写入带样式的一行。捕获输出时会移除有效标签，保留无效标签。插入外部文本前请调用 `openrust::console::escape_markup`。可用 `console.ensure_written()` 检查标记文本写入错误。

`Console::info`、`step`、`success`、`warn`、`note` 和 `error` 写入标准错误，返回 `()`。静默模式 `-q` 仅保留 `error`，打印错误不改变退出码。捕获的消息不含终端标记。需要带样式的标准输出时，请用 `info_with`、`warn_with` 或 `error_with` 并指定输出级别。

类型化提示返回 `openrust::console::PromptError`。缺少输入时匹配 `NonInteractive`，配置冲突为 `InvalidConfiguration`，菜单选项无效为 `InvalidChoice`，校验失败为 `InvalidAnswer`，终端读写失败为 `Io`。通过 `ConsoleError` 传播 `Cancelled` 时退出码为 130，其他提示错误为 1。

使用 `--no-interaction`（`-n`）时，提示会记录问题并使用默认值，不消耗脚本应答。未使用的预期应答会使测试失败。单独使用静默模式 `-q` 仍可接受脚本应答。

将 `openrust::console::Choice::new(value, label)` 传给 `Console::choice` 或 `multiselect`。测试中用 `expects_choice` 或 `expects_multiselect` 提供选项值而非标签，枚举无需转换为 JSON。多选结果按菜单顺序返回。旧 JSON 接口改用 `choice_json`。
