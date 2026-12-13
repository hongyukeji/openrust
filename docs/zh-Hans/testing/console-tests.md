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
