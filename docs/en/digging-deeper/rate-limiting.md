# Rate Limiting

## Gradual refill

`Limit::per(max, span)` converts calendar spans to milliseconds using the application clock in UTC when the limit is created. The maximum must be positive and the span must be at least one millisecond. Concurrent writers retry with randomized delays. If all 100 attempts conflict, the operation fails with a cache error, not a quota rejection.

`openrust::rate_limit::Limit::per_minute(60)` allows an initial burst of 60 and restores one attempt each second. Use `rate_limit::attempt(key, limit).await??` to count an allowed attempt. `check` only checks, `hit` always charges, and `clear` resets the key. The default cache store must support atomic `compare_and_swap` with expiration. The array, database and Redis stores implement it.

`openrust::http::middleware::Throttle::per_second(2).and(Limit::per_minute(30))` requires both limits to allow the request. The default key uses the user model and ID or the guest IP. Use `bucket` to separate routes, `by` for a custom key or `global` to share across clients. Rejected requests return 429 with `Retry-After` and do not extend the wait.

## Basic Usage

Use `RateLimiter::attempt` to check a key, run the asynchronous operation and count a successful result. `Attempt::Throttled` means the callback did not run. The final argument is the decay period in seconds.

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Attempt},
    support::facades::RateLimiter,
};

async fn send_message(key: &str) -> CacheResult<Attempt<&'static str>> {
    RateLimiter::attempt(key, 5, async { Ok("sent") }, 60).await
}
```

Use `hit` to consume an attempt directly, `attempts` and `remaining` to inspect the budget, `available_in` to get the reset delay, and `clear` to remove the counter. The limiter uses the cache store selected by `cache.limiter`, or the default store. Select a store with atomic locks.

`retries_left` reports the same remaining budget as `remaining`. `reset_attempts` resets the count and preserves the current window. `clear` removes the whole window. `clean_rate_limiter_key` returns the stable ASCII cache key for a raw manual limiter key.
