# LR-01 P1 macOS 容器公开契约

以 OpenRust `ff2c6b520`、Laravel Rust 框架 `7837d40d8508957fd0e48a25d0087c851095fcc9` 为核对起点。环境为 macOS ARM64、Rust 和 Cargo 1.95.0。三种解析入口分别核对，避免以直接容器调用替代作用域入口。

| 固定上游入口 | 本地入口及语义 | 状态与证据 |
| --- | --- | --- |
| 根 `resolve::<T>()` | `openrust::resolve::<T>()` 及 `container::resolve::<T>()`，在等待时取当前应用容器，返回 `Result<Inject<T>, BindingResolutionError>`。没有作用域时 panic 并附调用位置。 | 真实 TCP、Artisan、两个独立应用的显式作用域，以及无作用域和未绑定反例通过。 |
| `Container::resolve::<T>()` | 原有具体容器上的异步方法，调用同一 `make_async` 解析链，返回 `Result<Arc<T>, BindingResolutionError>`。被借用的具体容器由应用持有，既有工厂继续接收借用。 | Artisan 命令和应用作用域直接调用通过。私有解析栈入口改名，保持循环检测与回调机制。 |
| `Inject<T>` | 既有共享依赖，解引用至服务并支持与 `Arc<T>` 双向转换。 | HTTP 响应解引用、Artisan 转回 Arc。派生和发现覆盖见 [服务发现](lr-01-service-discovery.md)。 |
| `Application::resolve::<T>()`、`Application::scope` | `app.resolve::<T>()` 按需启动并返回 `Inject<T>`，启动或解析失败时 panic。已有 `scope(Future)` 继续只建立任务作用域，以保留显式控制启动的调用。 | 惰性解析、取消一个等待者后继续启动、并发首次启动和失败回归通过。 |
| `ApplicationBuilder::with_services`、`Registrar` | 构建器新增正式回调。实例、瞬态、单例及三个 `_as` 入口使用同一应用容器。Provider 可在原注册钩子中调用 `app.register_services`。 | 通过两套应用的 HTTP、Artisan、绑定覆盖及工厂生命周期验收。跨子系统发现与挂载见下文。 |
| `Registrar::config()`、`Container::config()` | 注册器借用已加载仓库。容器从当前应用取回同一配置绑定并保留绑定错误。两者支持 `section::<T>()` 读取类型化快照。 | Provider 之后的配置条件、直接容器读取及已发现的配置派生均回归通过。 |

固定源码可核对 [作用域解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/container/mod.rs#L234)、[直接容器](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/container/services.rs#L477)、[应用启动和解析](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/mod.rs#L145)和 [Registrar](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/container/registrar.rs#L147)。

## 作用域与直接容器解析

`cargo test --locked --offline -p openrust --test container_lifecycle` 七项通过。现有真实 TCP 夹具新增两个独立容器的 `GET /resolve`，Artisan 新增 `resolve-probe`，验证直接容器解析与当前作用域解析。缺失绑定保持原错误变体，作用域外验证 panic。初次编译失败为私有解析栈方法重名，已调整为 `enter_resolution` 并完成重跑。

服务发现两项、发现冲突一项、应用构建器两项额外通过。完整 `alignment_services` 组另有一项既有翻译夹具缺少 `app.locale`，在未改动的 `ff2c6b520` 隔离源码复现同一 `FactoryFailed / InvalidLocale`。Redis 专属条目未运行，本批没有改动驱动。

三语容器指南在隔离站点构建，保留原章节路径。三语内容、两种站点挂载路径的桌面和移动浏览器检查及全部导航页访问通过。范围 Rust 格式和 Git 空白校验通过。全仓格式检查报告的 34 个 AI 扩展文件逐个与基线字节一致。全仓严格 Clippy 首先报告框架的七条既有诊断，框架干净基线重现相同诊断。限定 `container_lifecycle`，通过命令行排除这三个已确认的既有 lint 类别（`nonminimal_bool`、`type_complexity`、`too_many_arguments`）后通过 Clippy，源码未加豁免。

验收证据位于 `target/tmp/lr01-p1-container/`，干净基线对照日志位于 `target/tmp/lr01-p1-application/baseline-*.log`。

## 应用惰性解析

`app.resolve::<T>()` 与显式启动共享原有装配流程。并发调用等待同一应用的启动锁，Provider 和 `booted` 回调只执行一次。启动回调内继续允许通过 `openrust::resolve::<T>()` 访问已经注册的绑定。若 `booted` 回调失败，随后尝试解析也会失败。需要自己处理错误时，显式调用 `boot` 和 `make`。

固定上游保存可继续轮询的 [共享启动 Future](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/foundation/boot.rs)。首批应用解析仍随首个调用取消，已由下文补齐。直接调用 `boot()` 仍保留原来可处理的启动失败及 `PreviousBootFailed` 契约。应用作用域仍接受 Future 并保持启动由调用者控制。

- 新 `application_resolve` 三项和 `container_lifecycle` 七项通过，覆盖首次解析、并发等待及单例身份、缺失绑定和晚期启动回调失败。
- 实际源码和独立制品通过 GET／HEAD `/up`、Artisan 列表、帮助、路由、未知命令及配置退出，SIGINT／SIGTERM 均正常关闭。入口行为与 P0 一致。
- 完整 `console` 与 `startup` 各有一项和两项失败，均在干净旧提交复现。分别为未提供语言配置的视图、旧的 Provider 报错显示断言和未配置语言的 HTML 404 夹具。基线与候选均保留日志。定向 Clippy 沿用上节三个临时命令行排除项后通过。

证据位于 `target/tmp/lr01-p1-application/` 的 `test.log`、`startup.log`、`process.log`、`commands.log`、`baseline-console.log`、`baseline-startup.log`、`clippy.log` 和 `docs.log`。

## 类型化注册

`with_services` 与现有 `registered` 按声明顺序执行，均在 Provider 与服务发现之后、Provider 启动之前。普通实例和异步工厂复用容器的实例覆盖、瞬态与单例策略。Trait 对象从 `Arc<dyn Trait>` 注册，不需要自行管理实现缓存。容器和 Registrar 的 `config` 读同一仓库，类型化配置段与已注册 `Section<T>` 工厂共用解码及错误传播。

上游配置对象为装配阶段稳定的类型区段，工厂收到可克隆的弱容器。本地工厂使用既有借用 `&Container` 和 boxed Future，沿用应用持有的真实容器并保留 `BindingResolutionError`。Provider 原 trait 接收 `&Application`，新增 `Application::register_services` 接入同一个 Registrar，原有 Provider 接口继续可用。

固定上游 `Registrar::discover` 同时接入服务、监听器、命令和调度。当前服务发现仍用 `ApplicationBuilder::discover_services`，事件使用独立编译清单，命令和调度沿用各自注册入口。上游 Registrar 的子系统配置访问器、跨子系统发现入口尚未统一，按后续对应领域核对。已有消费者记录见 [应用服务注册](lr-01-container-registration.md)、[服务发现](lr-01-service-discovery.md) 和 [套件发现](lr-01-package-discovery.md)。

`container_registrar` 两项从独立集成测试 crate 运行。实际 HTTP Kernel 和 Artisan 命令均调用 Registrar 注册的服务。另验证同一应用的共享单例、瞬态工厂、trait 对象、两应用配置隔离及未绑定依赖错误。应用解析三项、容器生命周期七项、服务发现和冲突三项额外通过。定向 Clippy 沿用前三个基线排除，范围格式和三语浏览器检查通过。证据为 `target/tmp/lr01-p1-registrar/test-v3.log` 与 `docs.log`。

## Worker 实际作用域

在 `e42f580af` 的独立应用快照运行 `TEST_CONTAINER_SCOPE_ONLY=1 cargo test --offline --locked -p openrust --test queue_hard_timeout`。测试 Provider 通过 Registrar 注册当前应用根目录。实际 HTTP Bus 消费者、SQLite 上的 `queue:work` 和硬隔离作业执行器都用 `openrust::resolve::<WorkerRoot>()` 读取注册结果，并与该处理器所属的应用根目录逐次比对。两个 Worker 模式正常结束，已执行作业的进程标记存在。定向 Clippy 与范围格式检查通过。

完整 Worker 用例在本批候选及未修改的 `e42f580af` 均停在同一个失败记录旧断言。实际记录为 `queue job execution failed: original probe error`，旧断言期望无源错误的文本。该队列诊断差异不计为 Worker 套件通过，另依队列批次复核；本批明确验证容器与作用域。原始证据为 `target/tmp/lr01-p1-worker/{worker.log,worker-scope.log,baseline-full.log}`。

## 取消等待后的惰性启动

应用外首次惰性解析在当前 Tokio runtime 中启动应用。已正常启动的应用直接解析服务。单个等待者取消后，正在运行的 runtime 仍推进启动。并发等待者复用原启动锁，启动钩子只执行一次。Provider 的内层调用沿用原来的任务上下文，避免把递归启动交给另一个任务等待自身。应用显式 `boot()` 保留原调用语义。运行时本身被关闭时，无法继续在该运行时执行启动任务。这与上游将 Future 保留到下一次轮询的时机不同。

在 `0fa6235c6` 归档上运行 `application_resolve` 四项、HTTP 与 Artisan 容器生命周期七项、Registrar 两项、HTTP 与 Artisan 路由共用一项。取消测试在 Provider 已进入异步启动后取消首个解析任务，恢复 Provider 后第二个解析实际取得单例。三语指南同步。证据为 `target/tmp/lr01-p1-cancel/{test.log,docs.log}`。
