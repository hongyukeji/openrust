# 哈希

`hash::valid_rounds` 接受 4 至 31 的 bcrypt 轮数。`hashing.bcrypt.rounds` 超出范围时，启动返回 `StartupError::Hashing`。运行时的执行预算可以限制更低的轮数上限。

## 简介

`Hash` 门面生成和校验密码哈希，支持 bcrypt、Argon2i 和 Argon2id。密码输入为字节字符串。bcrypt 沿用 PHP 的 72 字节行为。设置 `BCRYPT_LIMIT=72` 可在生成新哈希时拒绝更长的输入。

## 配置

用 `HASH_DRIVER` 选择 `bcrypt`、`argon` 或 `argon2id`，默认为 bcrypt。在 `config/hashing.rs` 配置 `BCRYPT_ROUNDS` 或 Argon 的 `ARGON_MEMORY`（KiB）、`ARGON_TIME` 和 `ARGON_THREADS`。可调用 `Hash::driver(Some("argon2id"))` 选择具名驱动。

### 自定义驱动 {#custom-hash-drivers}

在服务提供者启动时或 `booted` 回调中用 `Hash::extend` 或 `HashManager::extend` 注册应用自己的驱动。应用在启动完成时校验默认驱动名，首次使用时调用工厂。通过 `HASH_DRIVER` 选为默认驱动，也可以把名称传给 `driver`。工厂收到管理器并返回 `Arc<dyn Hasher>`，可通过 `get_container()` 读取应用绑定。

```rust
use std::sync::Arc;

use openrust::hashing::HashManager;

pub fn register(manager: &HashManager) {
    manager.extend("project", |manager| {
        Ok(Arc::new(manager.create_argon2id_driver()?))
    });
}
```

管理器在首次使用时创建驱动并按名称缓存。重新注册后，现有实例继续使用，直到调用 `forget_drivers()`。工厂失败后可在下次查找时重试。递归或并发创建正在构造的同名驱动会返回 `DriverBusy`。通过管理器创建的内置驱动共享应用哈希限制。

## 基本用法

调用 `Hash::make` 生成哈希，调用 `Hash::check` 校验密码。`HashOptions::new()` 使用配置中的成本。单次 bcrypt 操作可指定 `rounds`，Argon 可指定 `memory`、`time` 和 `threads`。密码校验成功后，用 `needs_rehash` 判断是否保存替换哈希。

```rust
use openrust::{
    hashing::{HashOptions, HashResult},
    support::facades::Hash,
};

pub async fn refresh_password(password: &[u8], stored: &str) -> HashResult<Option<String>> {
    let options = HashOptions::new();
    if Hash::check(password, stored, &options).await? && Hash::needs_rehash(stored, &options)? {
        return Hash::make(password, &options).await.map(Some);
    }
    Ok(None)
}
```

## 哈希算法校验

应用默认启用 `HASH_VERIFY`。已存哈希采用其他算法时返回 `HashError::AlgorithmMismatch`。迁移期间可用 `HASH_VERIFY=false` 校验其他受支持算法的旧哈希。生成新哈希时仍使用当前驱动。

OpenRust 在阻塞线程上运行密码操作。每个应用默认允许两个并发操作，容量耗尽时返回 `CapacityExhausted`。已存哈希或操作参数超出预算时返回 `ExecutionLimit`。默认上限为 bcrypt 成本 16，Argon 内存 256 MiB、迭代成本 10 和 4 个并行通道。可用 `hashing.max_concurrent_operations` 和 `hashing.execution_limits` 配置。


## 类型化密码哈希 {#typed-password-hashes}

使用 `hash::make` 按配置的驱动创建 `PasswordHash`，超过 72 UTF-8 字节的密码会被拒绝。调试输出会隐藏哈希内容，读取原文需要显式操作。该类型可以绑定到数据库查询及填充类型化模型列。使用 `PasswordHash::try_from(value)` 从文本列读取。

```rust
use openrust::{hash::{self, Password, PasswordHash}, http::HttpError};

pub async fn refresh_hash(
    password: Password,
    stored: PasswordHash,
) -> Result<Option<PasswordHash>, HttpError> {
    if hash::check(&password, &stored).await && hash::needs_rehash(&stored) {
        return Ok(Some(hash::make(password).await?));
    }
    Ok(None)
}
```

需要为单次操作指定选项，或区分验证故障与密码不匹配时，使用 `Hash` 门面。

## 修改实例默认参数

在可变的具体哈希实例上调用 `BcryptHasher::set_rounds(rounds)`，或 `ArgonHasher` / `Argon2IdHasher` 的 `set_memory(kib)`、`set_time(iterations)`、`set_threads(threads)`。这些方法支持链式调用，只修改当前实例的默认参数。单次操作传入的选项优先，资源上限仍在实际执行时检查。
