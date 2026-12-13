# 貢獻指南

## 回報問題

提供原始碼提交、作業系統、Rust 版本與最小重現方式。HTTP 或 Artisan 問題請附實際請求或命令、觀察結果及預期結果。涉及資料庫或驅動時註明使用的環境。

## 提交變更

應用程式接線放在根應用程式，框架原始碼放在 `vendor/openrust-framework/`。遵循固定的框架基準及專案的 Rust 約定。公開行為有變更時同步英文、簡體中文與繁體中文文件。

Git 預設以 LF 簽出文字，以 CRLF 簽出 `.bat` 和 `.cmd` 指令碼。儲存庫忽略本機環境檔案、編輯器設定和檔案工作階段。共用的環境設定預設值放在 `.env.example`。

從儲存庫根目錄執行檢查：

```sh
cargo +1.95.0 fmt --all --check
cargo +1.95.0 test --workspace --locked
cargo +1.95.0 clippy --workspace --all-targets --locked -- -D warnings
```

涉及 HTTP、Artisan 或後端驅動的行為時，使用對應的實際入口驗收，並在提交說明中記錄環境與結果。文件變更見[文件網站指南](https://github.com/hongyukeji/openrust/tree/master/docs)。

## API 參考 {#api-reference}

從原始碼快照產生 Rustdoc 並接入文件站，請參閱 [API 參考](../reference/api.md)。
