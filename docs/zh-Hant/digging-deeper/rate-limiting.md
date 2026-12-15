# 限流

## 逐次恢復額度

`Limit::per(max, span)` 在建立限流規則時，依應用程式時鐘的 UTC 時間將日曆跨度換算為毫秒。次數須為正數，週期至少為一毫秒。並行寫入衝突時會隨機延遲後重試。連續 100 次衝突回傳快取錯誤，不代表額度已耗盡。

`openrust::rate_limit::Limit::per_minute(60)` 允許連續使用 60 次，之後每秒恢復一次。`rate_limit::attempt(key, limit).await??` 在允許時計數。`check` 只檢查，`hit` 強制計數，`clear` 重設該鍵。預設快取需支援帶有效期的原子操作 `compare_and_swap`，可使用陣列、資料庫或 Redis 儲存。

`openrust::http::middleware::Throttle::per_second(2).and(Limit::per_minute(30))` 要求兩個週期均有額度。預設按使用者模型和 ID 或訪客 IP 計數。用 `bucket` 區分路由，`by` 指定自訂鍵，`global` 讓所有用戶端共用額度。拒絕時回傳 429 和 `Retry-After`，重試不會延長等待時間。

## 基本用法

用 `RateLimiter::attempt` 檢查計數鍵、執行非同步操作並記錄成功結果。`Attempt::Throttled` 表示回呼未執行。最後一個參數是視窗秒數。

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Attempt},
    support::facades::RateLimiter,
};

async fn send_message(key: &str) -> CacheResult<Attempt<&'static str>> {
    RateLimiter::attempt(key, 5, async { Ok("sent") }, 60).await
}
```

用 `hit` 直接消耗一次額度，`attempts` 和 `remaining` 查詢額度，`available_in` 查詢重設時間，`clear` 清除計數。限流器使用 `cache.limiter` 指定的快取儲存區，未指定時使用預設儲存區。所選儲存區須支援原子鎖。

`retries_left` 與 `remaining` 傳回相同的剩餘額度。`reset_attempts` 重設計數並保留目前的時間視窗，`clear` 清除整個視窗。`clean_rate_limiter_key` 傳回原始手動限流鍵對應的穩定 ASCII 快取鍵。
