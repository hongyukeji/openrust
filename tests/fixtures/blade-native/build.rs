fn main() -> std::io::Result<()> {
    // 独立消费者沿用应用骨架在 Windows MSVC 上的主线程栈配置。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo::rustc-link-arg-bin=blade-native-consumer=/STACK:16777216");
    }
    openrust_package_discovery::generate()
}
