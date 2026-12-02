# LR-02 类型化验证

## 独立验证

固定框架为 v0.1.3／`7837d40d8508957fd0e48a25d0087c851095fcc9`。核对 `docs/validation.md` 的独立验证示例、`crates/http/src/validation/{mod,rules,text}.rs`、`macros/validation/src/lib.rs`。旧 `v0.x` 的 `validation::Validate` 可复用跨命令和 HTTP 共用规则的职责，以及构造 DTO 后读取字段的方式。旧规则执行器与当前工厂、异常和本地化机制不同，本批使用现有 `Factory`、`RuleSet` 和 `ValidationException`。

| 固定契约 | 当前实现与边界 |
| --- | --- |
| `#[derive(Validate)]` 和 `value.validate().await` | 具名字段结构体及泛型可直接验证。字段规则顺序和应用扩展进入既有工厂。独立调用使用内置工厂。 |
| `required`、`min_length`、`max_length` | 缺失的 `Option::None` 保留缺失语义。长度以 Unicode 字符计数，拒绝非文本值。消息使用现有本地化文本长度键。 |
| `declared_rules()`、`form()` | 规则集构造保留路径、重复声明和规则数量的错误传播，故 `declared_rules()` 返回 `ValidationResult<RuleSet>`。`form` 走既有具名错误袋。 |
| 构造值的字段访问 | 此批使用声明字段的序列化投影，字段需要 `Serialize`，结构体无需派生它。按 Rust 字段名投影，Serde 重命名、递归字段模式和嵌套规则另行核对。 |
| 补充规则 | `rule(表达式)` 可把原生规则和扩展交给同一验证器。固定上游的完整声明语法、授权标注和字段转换尚未闭合。 |

在 macOS ARM64、Rust 1.95.0 上，以独立快照和仓内守卫运行 `cargo test --offline --locked -p openrust-framework --test declared_validation`。通过直接构造 DTO、泛型可选字段、非文本拒绝和多字节字符边界。真实 TCP 返回成功 200、验证失败 422 及标题字段错误。实际 Artisan `import:check posts` 退出 0，`import:check secrets` 使用应用注册的规则退出 3 并输出扩展消息。三语站点正文与构建通过，已核对新增锚点并通过 12 项浏览器检查。

基线快照 `aa5ed4f5b` 的三个既有 TCP 测试复现缺少 `app.locale` 导致的 500，本批只补相关测试配置。

最终隔离组合的独立验证、邮件规则、链式规则、生命周期及三语 Blade 教程共 14 项通过。`rustfmt --check`、宏 crate 严格 Clippy 和框架范围 Clippy 通过。框架 Clippy 暂保留既有基线的 `nonminimal_bool`、`type_complexity` 和 `too_many_arguments` 排除，全部工作区严格检查另行收口。

下一批核对读取正文的 `Json<T>`、`Valid<T>` 和 `ValidRequest<T>` 以及授权先于解析。字段解码、多个错误汇总、查询和转换、声明式嵌套、数据库字段符号与模型填充分别验收。当前 `Request::validate(rules)` 已有公开消费者，类型化调用的兼容入口仍待裁决。

原始证据保存在 `target/tmp/lr02-declared-validation/`。
