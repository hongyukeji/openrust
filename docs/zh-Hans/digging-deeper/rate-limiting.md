# 限流

## 逐次恢复额度

`Limit::per(max, span)` 在创建限流规则时，按应用时钟的 UTC 时间将日历跨度换算为毫秒。次数须为正数，周期至少为一毫秒。并发写入冲突时会随机延迟后重试。连续 100 次冲突返回缓存错误，不代表额度已耗尽。

`openrust::rate_limit::Limit::per_minute(60)` 允许连续使用 60 次，之后每秒恢复一次。`rate_limit::attempt(key, limit).await??` 在允许时计数。`check` 只检查，`hit` 强制计数，`clear` 重置该键。默认缓存需支持带有效期的原子操作 `compare_and_swap`，可使用数组、数据库或 Redis 存储。

`openrust::http::middleware::Throttle::per_second(2).and(Limit::per_minute(30))` 要求两个周期均有额度。默认按用户模型和 ID 或访客 IP 计数。用 `bucket` 区分路由，`by` 指定自定义键，`global` 让所有客户端共享额度。拒绝时返回 429 和 `Retry-After`，重试不会延长等待时间。

## 基本用法

用 `RateLimiter::attempt` 检查计数键、运行异步操作并记录成功结果。`Attempt::Throttled` 表示回调未执行。最后一个参数是窗口秒数。

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Attempt},
    support::facades::RateLimiter,
};

async fn send_message(key: &str) -> CacheResult<Attempt<&'static str>> {
    RateLimiter::attempt(key, 5, async { Ok("sent") }, 60).await
}
```

用 `hit` 直接消耗一次额度，`attempts` 和 `remaining` 查询额度，`available_in` 查询重置时间，`clear` 清除计数。限流器使用 `cache.limiter` 指定的缓存存储，未指定时使用默认存储。所选存储需要支持原子锁。

`retries_left` 与 `remaining` 返回相同的剩余额度。`reset_attempts` 重置计数并保留当前窗口，`clear` 清除整个窗口。`clean_rate_limiter_key` 返回原始手动限流键对应的稳定 ASCII 缓存键。
