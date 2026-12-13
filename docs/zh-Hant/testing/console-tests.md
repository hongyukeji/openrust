# 主控台測試

## 執行命令

使用 `TestApp::artisan` 執行 Artisan，傳入 `artisan` 程式名稱之後的引數。它使用一般主控台核心，回傳結束代碼、標準輸出與標準錯誤。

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

## 編排互動命令測試

從 `openrust::testing::prelude` 匯入 `MakesConsoleRequests`，在應用程式上呼叫 `command` 或 `command_args`，並在等待命令執行前宣告預期問題。

```rust,ignore
app.command("make:member")
    .expects_question("Name?", "Taylor")
    .expects_confirmation("Continue?", true)
    .await
    .assert_successful()
    .assert_asked("Name?");
```

`expects_choice` 和 `expects_multiselect` 接收選單中的選項值，`expects_password` 用於隱藏輸入。測試依序核對預期問題。沒有應答腳本時，命令使用可用的預設答案，缺少必填應答會執行失敗。使用 `sends_signal(Signal::Interrupt)` 安排測試訊號，命令註冊處理常式並讓出執行權後接收訊號。訊號僅在本次命令呼叫內生效。

## 檢查命令輸出

使用 `assert_successful` 驗證結束代碼 0，使用 `assert_exit_code` 驗證指定代碼，使用 `expects_output` 檢查標準輸出中的完整一列。需要檢查命令直接寫入程序的輸出時，透過子程序執行。
