# 扩展包开发

## 安装与服务提供者

将扩展包添加为 Cargo 依赖。OpenRust 按当前目标和特性发现已声明的包。需要显式装配时，将 Provider 加入 `bootstrap/providers.rs`。

在同步 `config(&self, config, env)` 中提供启动默认配置，在异步 `register` 中绑定服务。`merge_startup_config(config, defaults, key)` 保留应用的同名顶层键，`replace_startup_config_recursively(config, defaults, key)` 同时保留嵌套键和数组索引。默认值须为 JSON 对象或数组。命中配置缓存时跳过同步配置钩子。 服务由延迟 Provider 提供时，把启动默认值交给常规 Provider。

## 管理官方扩展 {#managing-official-extensions}

在应用源码目录运行 `./artisan install:list`，对照 Cargo 默认特性与当前执行的二进制。清单修改在重新编译并重启常驻进程后生效。

```sh
./artisan install:sms --dry-run
./artisan install:sms --no-interaction
./artisan uninstall:sms --dry-run
./artisan uninstall:sms --offline --no-interaction
```

执行停用前，先停止所有应用副本、调度器、任务生产者和 Worker，再用 `--offline` 确认。业务任务也可能间接调用渲染或编解码扩展。应用还使用过其他队列连接时，用可重复的 `--queue-connection=<名称>` 补齐，包括业务代码或 Horizon Supervisor 显式选用的连接。检查覆盖数据库队列表和单节点 Redis 的队列键。有剩余任务、可重试的失败记录或无法核对的后端时，命令会拒绝停用。先用原构建处理任务，再重试。选入核对范围的 Redis 集群和其他未支持的后端会被拒绝。重新编译并核对运行配置后再恢复部署。

部署停机前还需核对外部服务上的任务。例如在网关运行时等待上游 AI 批任务完成并取回结果。本地队列检查无法确认这类外部任务的状态。

安装器在隔离源码中预检 Cargo 改动。依赖冲突或编译失败时保留原清单。停用后会保留配置、业务代码、已发布资源、迁移记录和数据。用同一个安装命令即可原位重装。重编后仍可按扩展文档运行其配置命令。预览不修改源码。命令不提供清除数据的选项。

## 包自动发现 {#package-discovery}

扩展包通过 Cargo 清单声明发现信息，并导出 `package_providers() -> Vec<Box<dyn openrust::support::ServiceProvider>>`。下例也导出了一个类型化 Rust 别名。

可选依赖在启用对应 feature 时进入编译清单。核对两种构建时，分别运行 `package:discover` 和 `vendor:publish --tag=<tag>`。两个命令都使用当前可执行文件链接的包 Provider。

```toml
[package.metadata.openrust.discovery]
version = 1
providers = true
aliases = { ExampleFacade = "facades::Example" }
```

OpenRust 应用在 `build.rs` 调用 `openrust_package_discovery::generate()`，通过 `with_packages` 装配生成的清单。Provider 工厂和别名都经过编译。部署后的可执行文件可以直接使用已链接的清单启动。

`bootstrap/packages.rs` 通过 `manifest()` 提供编译后的包清单，应用入口调用 `.with_packages(super::packages::manifest())`。应用自身的 Provider 仍在 `bootstrap/providers.rs` 登记；无需编辑生成文件或手动列出自动发现的包。 编译后的 Rust 别名通过 `crate::bootstrap::packages::package_aliases` 访问，可用项随启用的 feature 和包发现排除规则变化。

在应用的 `[package.metadata.openrust.discovery]` 下设置 `version = 1` 和 `dont-discover = ["example-package"]`。`["*"]` 禁用全部自动发现。包也可声明需要排除的包名。排除清单中的包仍可显式注册 Provider。

HTTP 和 Artisan 启动时直接使用已链接的清单。要检查当前构建包含哪些包，运行 `./artisan package:discover` 列出包名，并将清单导出到 `bootstrap/cache/packages.json`。用 `APP_PACKAGES_CACHE` 指定其他导出路径。运行 `./artisan clear-compiled` 可清除导出文件。依赖、特性或排除规则变化后需重新编译应用。

应用解析环境后，`get_cached_packages_path()` 返回导出路径。延迟服务提供者的目录随二进制链接。

## 资源

在 Provider 的 `boot` 中向应用注册资源。

| 方法 | 资源 |
| --- | --- |
| `load_routes_from` | 使用 `Route` 声明路由的编译型函数。应用先注册自己的路由，再注册包路由。 |
| `load_views_from` | 视图目录和命名空间。使用默认视图根目录时，`probe::welcome` 优先读取应用的 `resources/views/vendor/probe/welcome.html`，缺失时读取包视图。 |
| `load_translations_from` | 翻译目录和命名空间。`lang/vendor/probe/en/messages.json` 可覆盖 `probe::messages.title` 的英文文本，其余键继续回退到包内翻译。 |
| `load_json_translations_from` | 匿名 JSON 翻译目录。应用对应语言的 JSON 可覆盖包内同名翻译。 |
| `load_view_components_as` | 为编译型组件登记前缀与别名。例如前缀 `probe` 和别名 `badge` 渲染为 `<x-probe-badge />`。包的 `views/components` 中的匿名组件可通过 `<x-probe::badge />` 使用。 |
| `load_migrations_from` | 静态的编译型 `MigrationEntry` 切片。Artisan 使用应用的迁移记录执行和回滚包迁移。 |
| `commands` | 使用 `Artisan` 注册命令的编译型函数，由控制台内核启动时调用。 |

通过启动时加载的 Provider 注册包 HTTP 路由，确保路由装配时能够读取。部署时随应用分发视图和翻译文件，并将发布后的目录传给 Provider。可运行的宿主与 Provider 见[独立 crate 示例](https://github.com/hongyukeji/openrust/tree/master/vendor/openrust-framework/tests/fixtures/package)。

### 编译嵌入的包资源 {#compiled-package-assets}

在装配应用路由时注册静态资源目录。宏从该 crate 的 Cargo 清单所在目录解析相对路径。

```rust
use openrust::foundation::configuration::Routing;

let routing = Routing::default().assets("theme", openrust::embed!("resources/assets"));
```

文件通过 GET 和 HEAD 在 `/vendor/theme/<path>` 提供。显式应用路由优先；未匹配路由时，`public/vendor/theme/<path>` 下的同名文件可以覆盖包文件。再次注册同一命名空间会替换其目录。

嵌入资源响应包含 ETag。[资源 URL](../the-basics/urls.md#package-asset-urls) 的版本匹配后启用 immutable 缓存。启用 `APP_DEBUG=true` 时，只要原目录存在，修改即可生效。运行时找不到原目录的产物使用编译嵌入的文件。

## 发布资源

嵌入文件使用 `publishes`，目标路径相对于应用根目录。本地文件或目录使用 `publishes_paths`，目标支持应用内相对路径及明确配置的绝对路径，例如 `app.lang_path("vendor/package")`。运行 `./artisan vendor:publish` 后，键入文字即可筛选 Provider、标签或全部资源。用 ↑ 和 ↓ 移动，回车确认，Esc 取消。也可用 `--provider`、`--tag` 或 `--all` 直接选择。发布目录时保留文件的相对路径。默认保留已有文件，`--force` 覆盖已有文件，`--existing` 只更新已存在的文件。

可组合 `--provider` 与一个或多个 `--tag`，按源路径筛选资源。`--all` 跨 Provider 和标签发布。`--existing` 和 `--force` 同用时也只更新已存在的文件。相对源路径从应用根目录解析，安装在其他位置的包可显式提供绝对源路径。应用内的源路径和目标路径均拒绝符号链接，迁移文件名查找也遵守此规则。
