# 文件

[概覽](index.md)

OpenRust 提供應用骨架和框架原始碼，兩者均優先對齊官方 Laravel Rust。Laravel PHP 用於補充 Rust 上游未涵蓋或未明確定義的部分。 [Laravel Rust](https://laravel.com/rust/docs) · [Laravel PHP](https://laravel.com/docs)

<!-- Laravel Rust v0.1.3 navigation baseline 7837d40d8508957fd0e48a25d0087c851095fcc9 -->

## 入門指南

- [安裝](getting-started/installation.md)
- [設定](getting-started/configuration.md)
- [目錄結構](getting-started/structure.md)
- [常用匯入](getting-started/prelude.md)
- [部署](getting-started/deployment.md)
- [AI 代理輔助開發](getting-started/ai.md)
- [入門套件](getting-started/starter-kits.md)

## 核心架構

- [請求生命週期](architecture-concepts/lifecycle.md)
- [服務容器](architecture-concepts/container.md)
- [上下文](digging-deeper/context.md)
- [服務提供者](architecture-concepts/providers.md)
- [門面（Facades）](architecture-concepts/facades.md)

## 基礎功能

- [路由](the-basics/routing.md)
- [控制器](the-basics/controllers.md)
- [中介軟體](the-basics/middleware.md)
- [請求](the-basics/requests.md)
- [資料驗證](the-basics/validation.md)
- [回應](the-basics/responses.md)
- [URL 產生](the-basics/urls.md)
- [工作階段](the-basics/session.md)
- [CSRF 防護](the-basics/csrf.md)
- [錯誤處理](the-basics/errors.md)
- [日誌](the-basics/logging.md)

## 前端

- [前端](getting-started/frontend.md)
- [視圖](the-basics/views.md)
- [範本（Blade）](the-basics/blade.md)
- [頁面中繼資料](packages/head.md)
- [資源打包](the-basics/vite.md)

## 進階功能

- [事件廣播](digging-deeper/broadcasting.md)
- [快取系統](digging-deeper/cache.md)
- [並行與工作](digging-deeper/concurrency.md)
- [Artisan 命令列](digging-deeper/artisan.md)
- [事件系統](digging-deeper/events.md)
- [功能旗標（Pennant）](packages/pennant.md)
- [檔案儲存](digging-deeper/filesystem.md)
- [HTTP 用戶端](digging-deeper/http-client.md)
- [擴充套件開發](digging-deeper/packages.md)
- [行程管理](digging-deeper/processes.md)
- [佇列](digging-deeper/queues.md)
- [請求速率限制](digging-deeper/rate-limiting.md)
- [工作排程](digging-deeper/scheduling.md)
- [WebSocket（Reverb）](packages/reverb.md)
- [契約](digging-deeper/contracts.md)
- [影像](digging-deeper/images.md)
- [在地化](digging-deeper/localization.md)
- [gRPC 服務（擴充）](digging-deeper/grpc.md)

## 資料庫

- [資料庫入門](database/getting-started.md)
- [查詢建構器](database/queries.md)
- [分頁](database/pagination.md)
- [資料庫遷移](database/migrations.md)
- [資料填充](database/seeding.md)
- [Redis 連線](database/redis.md)
- [MongoDB 整合](database/mongodb.md)

## 模型

- [Eloquent 快速入門](eloquent/getting-started.md)
- [模型關聯](eloquent/relationships.md)
- [模型工廠](eloquent/factories.md)
- [全文搜尋](digging-deeper/search.md)
- [Eloquent 集合](eloquent/collections.md)
- [屬性修改器與型別轉換](eloquent/mutators.md)
- [API 資源](eloquent/resources.md)
- [序列化](eloquent/serialization.md)

## 安全

- [使用者身分驗證](security/authentication.md)
- [使用者授權](security/authorization.md)
- [電子郵件驗證](security/verification.md)
- [加密](security/encryption.md)
- [雜湊](security/hashing.md)
- [密碼重設](security/passwords.md)
- [社群登入（Socialite）](packages/socialite.md)

## 通訊

- [傳送郵件](digging-deeper/mail.md)
- [訊息通知](digging-deeper/notifications.md)
- [簡訊](digging-deeper/sms.md)

## 工具函式

- [輔助函式](digging-deeper/helpers.md)
- [字串操作](digging-deeper/strings.md)
- [集合](digging-deeper/collections.md)

## 測試

- [測試入門](testing/getting-started.md)
- [HTTP 測試](testing/http-tests.md)
- [命令列測試](testing/console-tests.md)
- [瀏覽器測試](packages/dusk.md)
- [資料庫測試](testing/database-testing.md)
- [測試替身](testing/mocking.md)

## AI

- [AI 軟體開發套件（SDK）](ai/ai-sdk.md)
- [模型上下文協定（MCP）](ai/mcp.md)
- [Boost 代理開發工具](ai/boost.md)

## 套件與擴充

- [Cashier（Stripe）](packages/billing.md)
- [Cashier（Paddle）](packages/cashier-paddle.md)
- [Dusk 瀏覽器自動化測試](packages/dusk.md)
- [Envoy 遠端工作執行](packages/envoy.md)
- [Fortify 身分驗證](packages/fortify.md)
- [Folio 檔案式頁面路由](packages/folio.md)
- [Homestead 虛擬機開發環境](packages/homestead.md)
- [Horizon Redis 佇列監控](packages/horizon.md)
- [Mix 前端資源打包](packages/mix.md)
- [Octane 應用程式效能加速](packages/octane.md)
- [Passport OAuth 2.0 授權](packages/passport.md)
- [Pint 程式碼格式化](packages/pint.md)
- [Precognition 即時表單驗證](packages/precognition.md)
- [Prompts 互動式輸入](packages/prompts.md)
- [Pulse 應用程式效能監控](packages/pulse.md)
- [Sail Docker 開發環境](packages/sail.md)
- [Sanctum API 身分驗證](packages/sanctum.md)
- [Scout 全文搜尋](packages/scout.md)
- [OpenID Connect（擴充）](packages/oidc.md)
- [資料庫設定（擴充）](packages/settings.md)
- [文字機器翻譯（擴充）](packages/translate.md)
- [內容審核（擴充）](packages/content-moderation.md)
- [New Relic APM（擴充）](packages/new-relic.md)
- [支付（擴充）](packages/pay.md)
- [Web3（擴充）](packages/web3.md)
- [錢包靚號生成](packages/evm-wallet-vanity.md)
- [Webhook 接收（擴展）](packages/webhook-client.md)
- [Webhook 發送（擴展）](packages/webhook-server.md)
- [Telescope 應用程式除錯](packages/telescope.md)
- [Valet macOS 本機開發環境](packages/valet.md)
- [操作稽核（擴充）](packages/activitylog.md)

## 前言

- [發行說明](prologue/releases.md)
- [升級指南](prologue/upgrade.md)
- [貢獻指南](prologue/contributions.md)
