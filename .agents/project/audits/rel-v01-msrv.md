# REL-V01 最低工具链

Laravel Rust v0.3.0 框架 e67594d1f2f941b69cd873c1f20aee96cce907c7、骨架 fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2：最低 Rust 1.99。原 1.95 记录保留，不计本轮验收。

Windows x86_64-pc-windows-msvc，master 907cb3f65e5e0307b9be1c1fa65fbd1ac6b18018，Cargo.lock SHA-256 BADC4F9F8547FC9AF31AB7EFF59BD9B1337E1F17FD5F30E230AED5A4FFE32F61。切换前用 tests/build_guard.py --workflow rel-p0 执行 cargo +1.95.0 check --locked --message-format short，默认功能，框架 92 错误、2 警告，日志 target/tmp/rel-p0-first.log。涉及路由参数、公开可见性、查询构造器、InsertInput 和 Send 约束等。三库原生驱动与 SQLx 仍同时存在。

最低版本声明调整后，守卫下 cargo +stable metadata --locked --format-version 1 --no-deps 确认 33 个工作区包均声明 1.99。python -B -X utf8 tests/build_guard_test.py：14 通过、9 跳过。尚需 1.99.0 实编、各平台及功能组合实测。
