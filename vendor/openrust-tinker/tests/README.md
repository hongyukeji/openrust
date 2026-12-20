# Tinker 验收

用启用了 `tinker` 的应用二进制和 Evcxr 0.21.1，从项目根目录运行默认工作区的 Eloquent 验收。脚本需要 Python 3.11 及 Rust 工具链，并会在隔离应用源码快照中写入库目标、适配层和预载文件。每轮使用与应用二进制对应的新快照，放在项目的 `target/tmp/` 下。将命令中的各路径参数替换为实际路径。

```sh
python3 -B tests/tooling/build_guard.py --workflow tinker-model -- python3 -B vendor/openrust-tinker/tests/model_acceptance.py ARTISAN_PATH ENGINE_PATH APP_SNAPSHOT target/tmp/tinker-model/evidence
```

原生 Windows 使用 `py -3 -B tests/tooling/build_guard.py` 调用构建守卫。脚本通过真实 Artisan 入口运行多次独立输入，并从只读 SQLite 连接核对事务结果与触发器记录。标准输出、标准错误和数据库保存在验收目录。
