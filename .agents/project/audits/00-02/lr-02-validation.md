# LR-02 类型化验证

## Windows 已缓冲输入与原生 JSON {#rel-v01-windows-buffered-json}

2027-01-01，Windows x64、Rust 1.99.0、默认框架，基线 `1375e96de`。对照[固定版请求读取](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/request.rs#L34)。本仓 `src/http/json.rs` 的 `Request::json<T: FromInput>(&self) -> Result<T, HttpError>` 读取已缓冲的原始正文，保留 `json_as` 和动态字段入口。之前关于 `DeserializeOwned` 的描述仅对应当时快照。

守卫 `rel-v01-api` 以 `cargo test --locked --offline -p openrust-framework --test typed_json --test request_input` 复验，分别 2 项、48 项通过，无忽略或过滤，见 `target/tmp/lr06-view/third-input.log`。真实 HTTP 覆盖原始正文、根数组及标量、修改输入后重新读取、DTO 转换、精确数值、Password 与显式敏感字符串、确认字段、容器索引和自定义 Serde 中间值。验证多字节密码按 72 字节计，错误响应不泄露敏感值。另验无效 JSON、multipart、未预读及目标类型不匹配的 400、500、422 路径，独立 Axum 提取器也通过。macOS 和最终制品按目标组合复验。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 2027-01-01 类型化 ULID 的原始输入 {#typed-ulid-submitted-text}

从 `c358c2613` 接续。三语验证指南的设备示例复现，`str::Ulid` 先经 Serde 解码并重新序列化，超出 128 位的提交文本已被归一化，自动格式规则因此漏报。与 UUID 的原值校验做法一致，ULID 标量规则现在优先使用投影所保存的提交文本，无原值时仍检查当前值。固定 Laravel Rust 说明类型化标识符与对应格式规则使用相同的格式要求。 [固定验证契约](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/validation.md#formats)

Windows x64、Rust 1.99.0，在已有的实际 TCP 用例中用 JSON 和表单测试合法最大值以 `7` 开头，以及以 `8` 和 `9` 开头的溢出值。合法值按原类型返回，溢出值报告 `key` 的标准 ULID 错误。构建守卫先用 Cargo `--list` 验证目标发现，再执行七个目标，50 项零失败、零忽略。完整命令和输出为 `target/tmp/lr06-view/typed-ulid-fixed.log`。 [三语目录验收](../laravel-rust-navigation.md#lr06-validation-rule-catalog)

最终隔离源码核对 5,137 份 Rust 文件、Rust 模板、清单及锁文件与工作区内容相符。守卫全仓格式检查核对 879 个 Cargo 目标，工作区全目标严格 Clippy 退出 0。首次检查触及磁盘硬停线，守卫持锁释放 37,048,459,264 字节后沿用原工作流复跑。最终记录为 `target/tmp/lr06-view/typed-ulid-final-retry.log`。

## 2026-12-31 集合成员的稀疏列表路径 {#rel-v01-sparse-set-members}

在 `56c2b6223` 的原生 Windows x64 和 Rust 1.99.0 上复现，表单中集合的某个列表成员从稀疏的 `arrays[7][3]` 解码并转换为集合内的实际成员后，错误路径变成 `arrays.7.0`。框架先按提交项匹配去重后的成员，再递归恢复已确认有序的列表的原始数字键，规则继续读取该成员的解码和转换值。保留 JSON 普通下标、表单映射的原始键及已有不透明解码器的投影边界。固定 Laravel Rust 同样将提交项传入成员投影，并以实际提交顺序关联有序列表。 [固定集合和列表投影](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/decoded.rs#L1283-L1346)

新增真实 HTTP 内核回归用正常 JSON 比较大小写归一化、去重及映射键拼写，并用表单核对两个等价成员内的各自稀疏位置。原用例期待的四个错误路径全部通过。九个 Cargo 目标的 39 项回归与六项补充 HTTP 消费者均通过，未忽略。工作区 879 个 Cargo 目标通过格式检查及全目标严格 Clippy，三语正文检查通过。日志为 `target/tmp/lr06-contracts/typed-remaining-{fourth,fixed}.log`、`target/tmp/lr06-contracts/validation-terms-docs-final.log` 和 `target/tmp/lr06-view/typed-sparse-{fixed,final-checks}.log`。

## 2026-12-31 嵌套比较与原始错误键 {#rel-v01-nested-comparison}

Windows x64、Rust 1.99.0。在 `56c2b6223` 的同锁框架上补验五项真实 HTTP 消费者。嵌套 JSON 容许对象键换序，数组换序、成员类型和对象字段修改均失败。金额可和等值数字比较，与普通字符串保留严格类型区分，集合换序通过，列表换序被拒。确认值、集合去重及候选值覆盖相同金额的小数位差异、独立 Serde 类型的成员查询和别名。等值 Decimal 条件在 JSON 和表单触发，普通字符串仍按字面比较。

嵌套映射内的 SignedDuration、ExactDuration、ULID 通过，覆盖匹配、非法 ULID、精确时长调试文本不参与条件，以及缺失输入与带别名的显式空值分别报告的路径。UUID、ULID、IPv6 键按类型规范化，报告保留原提交拼写，等值键碰撞和列表／映射的零值由 NonZero 类型拒绝。原有 TCP 套件继续覆盖严格字符串成员、原始 JSON、相邻解码错误、密码和确认字段脱敏、外层 Vec 和内层 IndexSet 的重复成员与稀疏位置。

证据为 `target/tmp/lr06-contracts/{typed-remaining-third,lr02-regression-lean,lr02-focused-regression}.log` 和 `target/tmp/lr06-view/maintenance-fixed-contracts.log` 的类型化 Cargo 目标。 [初次冻结回归](#rel-v01-lr02-validation-consumers)

## 2026-12-31 冻结候选验证消费者 {#rel-v01-lr02-validation-consumers}

Windows x64、Rust 1.99.0、冻结 `968058847`。八个已登记测试目标通过 30 项，涉及类型化条件、集合和映射、JSON 与查询抽取、投影、转换、密码确认脱敏及默认和具名表单错误袋。另执行五个标量、精确数字、类型化凭据、处理器 URL 和请求签名目标，41 项通过。三语的集合键、别名及精确数字等 51 项覆盖成功和拒绝。 [本批日志与范围](../laravel-rust-navigation.md#lr06-cache-and-validation)

旧开发段落保留当时状态。类型化 Date／Timestamp、f32 与按瞬间比较在本批通过实际请求。其余时间类型、映射键组合和畸形输入按各自证据关闭。

## 2026-12-18 映射错误路径与表单回跳

macOS、Rust 1.100.0 默认功能，使用 `tests/build_guard.py` 执行 `cargo test --locked -p openrust-framework`，以下测试名通过 `--test` 传入。工作区格式和严格 Clippy 通过。

- `0d1579458` 的 `typed_choices` 通过 TCP 验证跨时区时间等值与排除、正负浮点溢出、包装 JSON 布尔值及枚举匹配。
- `3d68fc2c1`、`59420c7c8` 的 `typed_map_keys` 5 项、`typed_query` 2 项通过。JSON 与表单保留嵌套别名，整数键拒绝非规范拼写，字符串键保留前导零。布尔别名冲突返回 422，时间键投影为 UTC，字段错误保留原时区。自定义枚举键解码值失败原先只报父字段，现按失败游标恢复 `departments.0.channels.backup`。查询的非法键单独出现和与规范键并存均报 `rows.07`。
- 同组覆盖选择性预验证、可空成员、1001 个非法键最多返回 1000 个错误。5000 个合法项后的三个错误由 `request.parse()` 全部定位，`Valid<T>` 超出 1024 个字段返回 413。`8899303f2` 的 `typed_request_validation` 7 项、`typed_nested_validation` 11 项通过。仅在长表单夹具将两个字段限额设为 6000，倒序提交尾部错误仍保留下标 10003 和 10007。
- `ebbdfce7a` 的 `native_custom_validation` 和 `typed_json` 共 4 项通过。字面点号、嵌套上传、数组下标和对象迭代保留文件与数字原文，当前值及提交快照均可读取 `2.50e1` 和 `1e400`，字符串对照返回 422。
- `precognition_http` 经 `tests/mysql_acceptance.py` 在 MySQL 8.4.13 通过 8 项。使用锁定的前端夹具和 `tests/precognition_browser.mjs` 单独执行 `official_frontend_helper_works_in_chromium -- --ignored`，客户端 2.0.0、Chrome 160 验证 204、422、正式提交和文件上传。
- `ab720de82` 的 `typed_form_errors` 和 `request_body_timeout` 共 6 项通过。显式错误袋免读正文，同名后写覆盖并保留其他表单与普通闪存。内核传输入口超时和超限分别返回 408、413，带原 Cookie 回读无部分闪存。

## 2026-12-17 连续提交与视图旧输入

`c1e7a393a` 的 `package_assets` 默认 10 项、MiniJinja 13 项通过。POST 闪存后携带 Cookie 访问模板。传统 `get_old_input` 和 Blade 优先返回带点的同名扁平键，类型化 `Session::old` 与 MiniJinja 按点分段，只有扁平键时返回缺省值。两种模板均能读取数组第二项。

`4013b11f0` 的 `typed_form_errors` 在默认与 MiniJinja 各 2 项通过。传统验证器合并具名错误袋，类型化表单替换上一轮错误，两种提交顺序均核对下一轮过期。`fa4452bdd` 的 `package_assets` 默认 8 项、MiniJinja 11 项通过。直接构造的 JSON 请求在加载前捕获空快照，再加载仍可读取密码。通过 HTTP 内核的 POST 在加载后保留正文优先的普通字段和查询参数，排除嵌套密码及 `users.*.pin`。数据库与会话组合见 [HTTP 复验](lr-02-http-testing.md#2026-12-17-macos-http-与会话复验)。

对照 7837d40d8 view/mod.rs 的 request_data：自定义 Engine 在请求层从 errors.default 迁移到 errors，全部错误袋从 form_errors 读取。显式请求层 form_errors 阻止会话注入，视图层仍优先，Blade 原有数据不变。package_assets 待运行。前批 1a15a8369 已推送 master。

对照 7837d40d8 view/jinja.rs 的 ErrorBag、FormErrors：缺失表单或字段可直接遍历，空值不进入实际键集合。package_assets 已补无会话与具名表单用例，未运行。前批 e6960951a 已推送 master。

对照 7837d40d8 errors/input.rs 的 scrub_input：本地 Request::flash、flash_only、flash_except 扩展入口统一遵循密码与 dont_flash 排除规则，显式选择不再绕过排除。native_errors_registration 待运行。前批 e66c4aab9 已推送 master。

对照 7837d40d8 http/input.rs 的 get、session/mod.rs 的 old 与 view/jinja.rs：类型化 Session 和 MiniJinja 的 old 按点分段。扁平带点键需迁为嵌套对象，传统 Store::get_old_input 不变。package_assets 待运行。前批 c003e8407 已推送 master。

对照 7837d40d8 errors/input.rs：View::with_input(map) 迁移为 with_input_map(map)，已定位 package_assets 三处消费者；新 View 和 Redirect 的 with_input(&Request) 使用已解析输入快照，未加载正文时须先 load_input。旧 RedirectResponse 异步入口保留。前批 77d8d8d64 已推送 master。

对照 7837d40d8 validation/invalid_input.rs：类型化自动重定向与显式 Redirect 一致，不再续存旧表单。Valid 解码、规则和 InvalidInput 路径标识来源，传统验证异常仍调用 flash_errors。typed_form_errors 增加同会话旧错误前置请求，未运行。前批 22a64d4ed 已推送 master。

对照 7837d40d8 validation/responses.rs：Redirect::with_errors 不再从会话读取并续存前次表单错误。需保留的各表单在同一响应显式传入。旧 RedirectResponse 不变。typed_form_errors 已补连续 HTTP 请求，未运行。

公开接口影响：对照 7837d40d8 crates/http/src/http/input.rs::InputValue，为借用型 InputValue 增加字面键 get、数组下标 at 和类型化迭代 array、object。含上传或精确数值子项的对象与数组共用 Container 分支，保留 Copy 和 as_array、as_object 的 JSON 视图；外部穷举匹配需补 Container 分支或改用访问器。native_custom_validation.rs 的 AttachmentLayout 补充上传对象和数组检查，待真实 HTTP 验证嵌套文件、数字原文、字面点号键和提交前快照。

承接 7837d40d8 validation/typed.rs 映射逐项诊断：probe_children 生成 CheckMap 调用，保留键类型和自定义键回退；NestedInput 新增带默认实现的 inspect_member，供集合别名复查标量成员，Option 跳过显式 null。大映射从首次失败键继续。待 HTTP 实测 BTreeMap、HashMap、IndexMap 直接声明及别名混合非法键、越界值和大映射尾部错误，未编译未验。

对照 7837d40d8 validation/typed.rs::next_key_seed：键解码错误从父映射定位到原始键，JSON 和表单分别记录剩余条目数；InputProbe 按映射键类型继续收集非法键，复用路径筛选、字段数和字节预算。待 HTTP 核对 counts.01、多个越界键、嵌套别名、未知字段与字符串键对照，未编译未验。

对照 7837d40d8 的 validation/typed.rs::is_canonical_integer_key 和 decoded.rs::project_map：JSON、表单映射键通过 KeySeed 检查整数拼写。行为收紧：整数键不再接受前导零、正号和负零，需要原始拼写的消费者改用 String。保留本仓表单布尔键扩展，冲突检测复用布尔解析；嵌套映射新增 Timestamp、civil 日期与时间和 SignedDuration 键。未编译，待 HTTP 核对规范键、非规范键、字符串对照、布尔别名碰撞与时间键错误路径。

对照 7837d40d8 crates/http/src/validation/decoded.rs 的 matches_choice：派生 one_of/not_one_of 优先用字段解析器比较时间、IP、UUID、ULID 和有限浮点；ExactDuration 不接受调试文本，包装 JSON 沿用原始标量比较。保留 Serde 枚举回退与编程式 Rule 原值比较。待 typed_choices 真实 HTTP 覆盖等价时区、浮点越界、包装布尔值与排除规则，未编译未验。

对照 7837d40d8 crates/http/src/validation/typed.rs 的重复读取预算。InputProbe 对稀疏列表从首次失败的提交键继续探查，避免重新检查成功前缀。typed_nested_validation 增补 HTTP 乱序 31/2/10 嵌套字段失败场景，尚未编译运行，长前缀预算待验。

对照 7837d40d8 crates/http/src/validation/responses.rs 的多表单错误袋。Redirect 在首次写入会话前统一解析隐式 _form，所有错误袋都已显式指定则跳过，不再吞掉正文解析错误。未编译，待 HTTP 消费者核对 408、413、普通闪存与错误袋共存、同名替换和显式表单。

## 嵌套原始 JSON（开发中）

固定框架 7837d40d8 的 decoded.rs 为 Value 与 Map<String, Value> 实现 Project，raw_strict_eq 区分数组顺序但忽略对象键顺序。已接入 NestedInput、原始 JSON 路径、跨字段比较和对象成员验证。固定版未见定长数组 Project，本批不扩大其契约。尚未编译，待以 HTTP Valid<T> 验证嵌套对象换序、数组换序、键与值、数字与文本、null 及混合类型。

## 跨字段比较（开发中）

对照 7837d40d8 的 validation/text.rs::same_as_other 和 decoded.rs::eq。派生宏按规范路径登记 Decimal 与集合比较方式，作用域切换时保留相对路径。相对 same / different 对金额与数字按值比较，金额与普通字符串分开；两侧有规范化策略时在副本上处理集合顺序。旧字符串规则沿用 strict_same。未编译，待以 Valid<T> 验证 JSON、表单、嵌套别名、缺失与 null、金额与普通文本、乱序集合和旧规则。

## 确认和去重比较（开发中）

对照 7837d40d8 的 decoded.rs::ProjectConfirm、Decoded::eq 与 collections.rs::distinct。类型化 confirmed 在解码确认值后递归规范化 Decimal 和嵌套集合；distinct 对列表及映射的比较副本应用同一投影，保留集合提交计数检查。未编译；待通过 HTTP Valid<T> 验证等值不同小数位、原值精度、嵌套集合乱序、列表换序、字段别名和密码隐藏。

## 集合成员比较（开发中）

依据 7837d40d8 的 validation/collections.rs::holds 与 decoded.rs::matches_member，派生宏通过 MemberField 按元素选择比较器。字符串、原始 JSON 严格区分类型，其余已声明 ConditionOperand 的成员按条件比较；自定义 Serde 成员保留原有候选解码。错误消息保留声明的候选值。未编译，待以 Valid<T> 覆盖列表、集合、映射值、each、可空成员和正反向条件。

## Decimal 条件和候选值（开发中）

固定框架 7837d40d8 的 decoded.rs 对 Decimal 使用 RuleDecimal 比较。原先文本条件和序列化后的候选会受小数位数影响。现由 typed_condition.rs 和 typed_values.rs 复用 numeric_rule::number，声明宏通过 accepts_child_decimal(&[]) 识别字段，程序化规则保持原义。未编译；待通过 Valid<T> 覆盖 JSON、表单、Option、等值不同小数位、大数、无效候选与 String 对照。

## 嵌套时间值和条件比较（开发中）

对照框架 7837d40d8 的 `crates/http/src/validation/decoded.rs` 中 Project、matches_choice 和 matches_condition，补齐 nested_input.rs 的 DateTime、Time、Zoned、SignedDuration 和 ExactDuration 投影。typed_condition.rs 为非零整数复用整数比较，为 UUID、ULID、IP 和 SignedDuration 增加解析比较，ExactDuration 不以调试文本匹配条件。原先依赖字面拼写差异的条件可能改变结果。

未编译、未验收。待通过 HTTP Valid<T> 验证嵌套列表和映射、等价 IPv6 与时长、非法 ULID、非零整数零值拒绝及 ExactDuration 文本不匹配。

对照 7837d40d8 validation/decoded.rs 的 project_map 和非零整数投影：成功解码后，映射键按类型化文本进入规则，原始拼写经 InputAliases 回填错误路径。重号在改名之前识别。新增 ULID、IP、char、bool 键及 NonZero 整数嵌套值。未编译、未验收。

对照 7837d40d8 project_set 对原始键的处理，Vec 下嵌套集合按表单数字键排序还原提交位置。typed_nested_validation 新增外层 9、内层 2 和 5 的重复联系人 HTTP 用例。未编译、未验收。

对照 7837d40d8 validation/decoded.rs 的 transform_input_value 和 project_set，集合查找前对数组和映射值递归应用字段文本转换，映射键保持原样。未编译，待 JSON 与稀疏表单实测。

### 嵌套浮点错误恢复

基点 `e9fa30124`，沿用浮点字段有限值的 WSL2 Linux x86_64、Rust 1.95.0 守卫命令，typed_conditional_rules 和 typed_json 四项通过。Valid 和 Json 两个 TCP 入口各校验正常列表 200、混合错误列表 422。别名 rows 下 0 和 2 两项的 wire、wide 四个字段错误均返回，包含 f32 溢出、正负 f64 溢出和布尔值类型错误，正常中间项未误报。

### 超范围浮点数字

基点 `198a4a048`。固定框架 `tests/requests.rs` 保留 1e400，`crates/http/src/validation/typed.rs` 在目标浮点解码阶段检查可表示性。行为变更：声明式浮点字段保留数字原文，超范围输入从 400 改为按提交字段返回 422，客户端应读取字段错误。语法错误仍为 400。

沿用下节守卫和 Rust 1.95.0 组合，四项通过。真实 TCP 的 Valid 别名 wide 正负 1e309、Json 的 above 1e400 均定位字段，1e+ 返回 400，超大数字被同名后项覆盖后返回 200 和最终值。未计入最终平台组合。

### 浮点字段有限值

基点 `4e23c7a24`。固定框架 `crates/http/src/validation/typed.rs` 在目标类型转换后检查有限值。实测表单 1e39 进入 f32 处理器返回 200，修复表单与 JSON 解码后按别名返回 422。WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test typed_conditional_rules --test typed_json --no-fail-fast` 四项通过。12 个浮点 TCP 请求覆盖正常值、正负溢出及表单 NaN、inf。普通 JSON 裸数字 ±1e309 在正文解析阶段返回 400，沿用既有 1e400 回归，尚未确认与上游该阶段等价。

### 有符号整数条件边界

基点 `ce6938d77`，沿用下节 WSL2 和最低工具链组合，`typed_conditional_rules` 两项通过。真实 JSON 和表单各增加六个请求：i64 上下界分别只触发对应依赖字段，范围内相邻值均返回 200，越界仅按提交别名 wire 返回 422。连同 u64 共 20 个整数边界请求。没有改变公开接口。

### 无符号整数条件边界

基点 `d09955ad8`，对照固定框架 `crates/http/src/validation/typed.rs` 的整数范围检查。WSL2 Linux x86_64 Rust 1.95.0 守卫隔离运行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test typed_conditional_rules`，两项通过。JSON 原文及表单各四个 TCP 请求：u64 最大值减一返回 200，最大值仅报 note，最大值加一及负一仅报别名 wire，均为 422。未扩展至其他整数或浮点类型。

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

## 类型化 JSON 正文

同一固定框架对照 `crates/http/src/http/json.rs`、`crates/http/src/validation/request.rs`、`tests/http.rs` 和 `tests/validation_transforms.rs`。应用可用 `Json<T>` 读取正文或生成响应，并将正文参数放在 `Params<T>`、`Inject<T>` 等部件之后。该参数复用路由底座、实际请求、正文上限和错误处理。独立 Axum 可通过 `FromRequest` 与 `IntoResponse` 使用相同类型。

- `Request::json_as<T>()` 异步读取正文。已发布的 `Request::json(key)` 签名和对象／数组输入语义继续可用。共享的解析缓存额外保存标量与明确的 null，空正文在类型化入口仍报 400。
- 类型化参数接受 `application/json` 与结构化 `+json` 后缀。可复用已处理的正文，查询参数不参与反序列化。根标量保持原值。集合继续经过现有应用的输入中间件，固定版 JSON 数组变换细节随 `FromInput` 和字段转换核对。
- 普通处理器从合并的输入袋读取标量 JSON 时仍报 400。全局输入清理可以读取完整 JSON 语法，因此忽略正文的处理器可以自行决定是否接受标量。
- 解码失败使用 422 和字段路径。浏览器请求直接渲染 422，既有表单验证重定向保持原样。当前普通 Serde 消费者报告首个解码错误，固定版 `FromInput` 继续追踪字段转换、错误汇总和类型化密码字段。

实际 TCP 验证了对象、中间件归一化、数组、数字、字符串和 null，组合路由参数及注入服务，验证语法错误 400、正文超限 413、媒体类型 415、类型或缺失字段 422、序列化失败 500。独立 Axum 消费者及实际 Artisan `route:list --json` 同时通过。最终请求、正文上限、请求门面、服务发现及验证回归共 61 项通过。

未改 JSON 的父提交 `d0117177a` 复现 25 项相同的请求测试失败。通用请求夹具补上应用语言，并用无组路由验证请求／响应行为，仅给模型查找路由明确加绑定中间件。类型化 JSON 单独验收了带会话的 Web 422。三语正文、站点构建、新锚点和 12 项浏览器检查通过。`rustfmt --check` 和范围 Clippy 通过，沿用独立验证批次记录的三个既有框架 lint 排除。

原始证据保存在 `target/tmp/lr02-typed-json/`。

## 请求授权和类型化验证

核对固定 `docs/validation.md` 的请求处理及授权章节，`crates/http/src/validation/{mod,request,typed}.rs` 的 `ValidatesRequest` 和 `Valid<T>`，以及 `macros/validation/src/lib.rs` 的授权标注。按目标类型读取表单文本的适配器来自 `v0.x:vendor/openrust/framework/src/http/request/deserialize.rs`，复用现有请求合并、文件输入保留与验证服务。

- `#[validate(anyone)]`、`#[validate(authenticated)]` 和手写 `ValidatesRequest` 显式声明提交授权。授权先于类型解码。认证使用当前应用 Guard，访客沿用未认证响应。规则钩子只在解码成功时取得已构造值，可用 `RuleSet::append_field` 追加约束。现有 `RuleSet::field` 的重复声明检查继续生效。
- `Valid<T>` 作为最后一个参数，与 `Params<T>` 等部件同用。借用请求的处理器可用 `Request::validate_input<T>()`，既有 `Request::validate(rules)` 保留。授权钩子借用 `&mut Request`，便于使用现有异步 Guard。
- URL 编码表单按目标类型读取数值和布尔值，文本保持文本。验证器使用已解码且已提交的字段以及确认字段等辅助原始输入，保留缺失字段和旧输入语义。
- 解码失败合并已声明规则的错误与第一个字段解码错误。具名错误袋进入既有异常管线。带选择字段的可信 Precognition 直接执行选中规则并提前响应，无需完整 DTO。

真实 TCP 验证了 JSON 和 URL 编码表单、注入路径参数、未声明字段不进入 DTO、实测 Guard 访客 401 与登录成功、授权拒绝 403、规则叠加、类型及规则错误合并，以及部分验证成功 204 和失败 422。实际 Artisan `route:list --json` 核对注册结果。最终 15 项相关测试通过，含旧请求验证及三语 Blade 示例。三语文档正文、站点构建、新锚点和 12 项浏览器检查通过。

后续核对 `ValidRequest<T>`、Axum 原生验证提取、形状错误的完整汇总、嵌套规则、字段级 serde 命名／转换、提交表单名和后续业务错误归袋、类型化上传及模型填充。策略参数注解先由手写授权覆盖实际业务，专用注解仍待实现。

原始证据保存在 `target/tmp/lr02-valid-request/`。

## 已验证输入与原请求同用

对照固定验证教程的 “Reading the request with the input” 和框架 `crates/http/src/validation/mod.rs` 的 `ValidRequest<T>`。应用可用 `ValidRequest<'_, T>` 取得已验证字段及原请求，支持 `request()`、`request_mut()`、`into_parts()` 和字段借用。该参数复用 `Request::validate_input`，与路由参数和服务抽取可组合，失败和 Precognition 都不会进入动作。

本仓内核由中间件持有请求并在动作完成后继续用同一请求准备响应，故以 `&mut Request` 传递请求本体，通过 `HttpFuture` 绑定借用生命周期。固定框架由原生提取器移交拥有的 `Request`。本批验证动作对输入袋的修改可在响应准备阶段读取，保留会话及中间件状态。应用 Request 门面新增 `validate_input<T>()` 和 `json_as<T>()`，均委托当前请求实例。

最终 22 项通过，覆盖真实 TCP 的路由参数、注入认证服务、借用和拆分请求、响应读取修改后的输入、验证失败 422、部分验证 204，以及 Request 门面依次读取已验证输入与 JSON。实际 Artisan 路由列表、请求门面、旧验证及类型化 JSON 回归通过。范围格式校验与 Clippy 通过，框架沿用已经记录的三个排除。三语构建、正文、新锚点和 12 项浏览器检查通过。

原始证据保存在 `target/tmp/lr02-valid-request-context/`。

## 输入声明与类型化解析

核对固定验证教程的 “Defining the input”、`crates/http/src/validation/{mod,request}.rs` 和 `macros/http/src/lib.rs`。无参 `#[openrust::input]` 派生 `Deserialize` 和 `Validate`。使用现有 Serde、投影和规则引擎，可显式附加 `Serialize` 供响应使用。为请求输入提供 `FromInput`，当前由 `DeserializeOwned + Validate` 满足。

`Request::parse<T>()` 和 Request 门面读取非文件输入并解码，按目标类型处理表单字符串，使用已存在的请求输入优先级及归一化。解码失败直接渲染 422。授权与规则仍由 `Valid<T>` 或 `Request::validate_input<T>()` 执行。原上下文解析继续复用旧版表单适配器。

声明规则和构造值投影使用 Serde 的反序列化名称，覆盖字段改名、分方向改名、结构体大小写风格及字面点号路径。字段别名对规则的映射、递归模式、`#[transform]`、模型 `fills` 和固定版完整投影本批尚未闭合。

实际 TCP 验收了宏生成输入在 `Valid<T>` 中的提交、构造普通 JSON 响应、直接解析未通过声明规则的资料、门面表单解码、默认字段，以及大小写和字面点号错误路径。实际 Artisan 路由列表通过。12 项相关回归通过，含独立验证、类型化 JSON、旧验证和三语 Blade 示例。三语站点正文、构建和 12 项浏览器检查通过。

原始证据保存在 `target/tmp/lr02-input-macro/`。

## 业务验证错误与命名表单

对照固定验证教程的 “Scoping handler errors” 和 “Adding errors after validation”，核对 `crates/http/src/validation/invalid_input.rs` 的 `invalid!`、提交表单名和请求作用域。应用可从 Prelude 或 `validation` 使用 `invalid!`。字段名、路径文字、表达式、列表及重复字段通过原 `MessageBag` 收集并保序。

类型化请求选择非空 `_form`，缺少时使用 `#[validate(form = "...")]`。同一个表单实例用于声明规则错误和成功验证之后的业务错误。成功作用域绑定请求扩展，其他并行请求和后续请求独立。显式 `ValidationException::for_form` 仍可选袋，旧的 `_error_bag` 保持既有最高优先级。复用原重定向、会话闪存、敏感字段移除和 API 错误格式。

真实 TCP 验证规则失败和业务失败均重定向至原页面、命名错误袋和旧输入正确回读、密码不闪存。覆盖提交实例名、显式错误袋、旧覆盖键和普通请求默认袋。API 返回 422，保留同字段多条消息的顺序及嵌套键。实际 Artisan 路由列表通过。最终验证入口、旧请求验证和三语 Blade 示例共 9 项通过。三语站点正文、构建、新锚点和 12 项浏览器检查通过。

独立 `InvalidInput` 类型及其全部 API 后续继续核对。本地的前述响应由既有 `ValidationException` 提供。

原始证据保存在 `target/tmp/lr02-typed-form-errors/`。

## 输入字段大小写转换

核对固定文档 “Transforming input fields”、`crates/http/src/validation/decoded.rs`、`macros/validation/src/validation/mod.rs` 与 `tests/validation_transforms.rs`。具体 `#[openrust::input]` 类型可为字段声明 `lowercase` 或 `uppercase`。按 Unicode 处理字符串，集合元素及映射值可递归转换，映射键不变。支持使用 `TransformText` 为应用的新类型定义转换。

固定源码转换已构造字段。本仓通过 Serde 远程定义复用全部解码选项，在得到结构体后立即转换，且只改变类型化输入。这样 `Valid`、`ValidRequest`、`Request::parse` 和 `Json` 可共享同一反序列化，既有请求输入与表单闪存保留原值。泛型标注、独立派生值投影的转换、`Sometimes` 和 `Query` 的转换仍待核对。

实际 TCP 与 SQLite 二进制排序规则验证 `Used@EXAMPLE.test` 经转换后命中已存小写地址，唯一规则返回 422。验证成功时处理器得到小写地址、转换后的默认值、Unicode 大写、集合去重和保持映射键。直接解析 URL 编码表单与 JSON 批量正文也通过。Web 会话回归确认失败仍闪存原始小写输入。实际 Artisan 路由列表通过。7 项回归及三语文档正文、构建和 12 项浏览器检查通过。

原始证据保存在 `target/tmp/lr02-input-transforms/`。

## 类型化查询参数

核对固定请求文档 “Query string input”、验证教程 “Filters that ignore bad values”、`crates/http/src/validation/{query,request}.rs`。应用可用 `#[openrust::query]`、`QueryInput` 和 `Query<T>` 声明并抽取查询参数。它只读取现有 URL 查询输入及其中间件处理结果。应用的请求实例和门面提供 `query_as`，旧的 `query(key)` 保留。原生 Axum `FromRequestParts` 复用相同解码及校验。

`Option<T>`、`#[default]`、具体结构体的 `#[default = 表达式]`、字段或结构体的 Serde 默认值可提供回退。空白、解码失败或规则失败时放弃对应可选参数。必填参数错误直接渲染 400。可选字段解码重试要求每轮有实际删减，最多 32 轮。泛型的表达式默认值可用 Serde 默认函数。原生 Axum 外部调用读取 URI，自身没有应用的输入中间件。

真实 TCP 验证了默认、空白、无效布尔和数值、规则回退、必填参数 400、字段名及大小写、实例和门面入口，以及同一处理器组合 `Params`、`Query`、`Json`。正文不能代替缺少的查询参数。实际 Artisan 路由列表、原生 Axum 提取与相关请求／正文／服务发现共 11 项通过。三语请求文档正文、构建、新锚点和 12 项浏览器检查通过。

`Sometimes<T>`、Serde 别名在宽松字段中的映射、与直接借用请求参数的多参数调用，以及完整结构形状错误收集继续核对。正文读取的默认与既有查询 API 不变。

原始证据保存在 `target/tmp/lr02-typed-query/`。

## 三态字段与可空输入

核对固定教程 “Optional fields” 和 “Fields a request may leave out”，以及 `crates/core/src/validation/sometimes.rs`。公开 `Sometimes<T>` 提供 `Missing`、`Present(T)`、`present()`、`is_missing()` 与 `Sometimes<Option<T>>::is_null()`。基础输入和查询宏自动给三态字段补 Serde 缺省值。手写 Serde 反序列化时仍需给该字段声明 `#[serde(default)]`，与当前常规 Serde 解析共享同一机制。

省略的三态字段不进入投影，规则复用已有 `sometimes` 调度。显式 null 和提交值保留。类型上的 `Option` 与 `Sometimes<Option<_>>` 复用现有 nullable 语义，隐式 `required` 仍可拒绝空值。三态字段可参与大小写转换，查询无效值可回退到 `Missing`。

真实 HTTP PATCH 验证了省略、显式 null、空字符串、无效邮箱、合法值和转换，确认可空资料能清空而省略保留缺失语义。静态构造验证、查询回退、SQLite 转换、Web 错误回归及 Artisan 注册共 8 项测试通过。三语站点、相同锚点、12 项浏览器检查、范围格式与 Clippy 通过。未接通的模型填充跳过列语义继续在对应批次验收。

原始证据保存在 `target/tmp/lr02-sometimes/`。

## 可累积字段错误与显式重定向

核对固定验证教程的手动收集示例，以及 `crates/http/src/validation/invalid_input.rs` 的 `InvalidInput`。公开类型提供 `new`、`add`、`with`、`errors`、`is_empty`、`for_form`、`form` 及可序列化字段错误。保留消息顺序与显式重复项。序列化只写字段和消息。转换为现有验证异常及 HTTP 错误，复用第一条消息、剩余数量、JSON 422、会话重定向及旧输入。不改变既有 `ValidationError::Invalid` 持有的异常类型。

`InvalidInput` 与 `invalid!` 支持提交的 `_form`，可在成功验证、普通 Web 动作或显式重定向上使用。显式 `for_form` 优先于提交实例名，既有验证重定向的 `_error_bag` 继续兼容。`Redirect::with_errors` 复用现有会话闪存及原有重定向响应。

实际 TCP 验证业务返回 422、自动和显式重定向、独立请求表单、错误袋优先级、原始输入保留以及同字段重复消息。序列化往返、Artisan 注册、签名链接与重定向以及三语 Blade 示例共 12 项通过。三语站点、12 项浏览器回归、范围格式及 Clippy 通过。

原始证据保存在 `target/tmp/lr02-invalid-input/`。

## 嵌套输入与子字段规则

核对固定教程 “Nested objects” 和 “Validating lists”。带 `#[openrust::input]` 的具体子类型自动提供子字段规则，支持可选和装箱子对象、列表及字符串键映射；泛型子字段可用 `#[validate]` 声明。派生投影保留子字段的输入名、现有转换以及未声明的确认字段，缺失和 null 子对象不展开。复用 `Rule::for_each` 的路径编译。

实际 TCP 验证 JSON 和括号编码表单、嵌套大小写转换和确认字段，以及对象、数组、映射和可选字段的 422 路径；实际 Artisan 路由列表一起验证。15 项定向及旧入口回归通过，三语正文、构建、对应锚点和 12 项浏览器检查通过。标量集合的 `each(...)`、集合边界、子规则短路和键限制另行核验。

原始证据保存在 `target/tmp/lr02-nested-validation/`。

## 集合的逐项规则与数量限制

对照固定教程 “Database records”、“Nested objects” 和 “Validating lists”，以及框架 `crates/http/src/validation/{mod,collections}.rs`。输入声明支持 `each(...)`、`min_items`、`max_items`、`list`、`allowed_keys` 和 `required_keys`。错误继续走现有验证字典，数量和键规则分别复用数组大小及数组键译文。类型化 `bail` 在父规则失败时跳过逐项规则，原有手写 `Rule::bail()` 继续按单字段执行。必需键可以提交 null。

用实际 SQLite 和 HTTP 验证超限时目标表尚未创建仍返回 422；创建表后确认逐项查询、合法及不存在的 ID、映射缺键及非法键、null、括号表单和错误路径。新增深层反例先失败，修复后正确验证第三层对象与其中的集合，既有 ForEach 回调语义由原回归覆盖。11 项消费者通过，含实际 Artisan 路由列表。三语正文、构建、对应锚点和 12 项浏览器检查通过。

集合成员比较、逐项消息和标签、形状错误合并及稀疏数字表单索引另行核验。

原始证据保存在 `target/tmp/lr02-collection-validation/`。

## 类型化集合成员比较

对照固定教程 “Contains and distinct” 及 `crates/http/src/validation/{collections,decoded}.rs`。输入声明支持 `contains(...)`、`doesnt_contain(...)` 和 `distinct`。比较参数经过集合成员的 Serde 反序列化和现有表单标量转换。列表元素和映射值按类型比较，文本区分大小写，原始 JSON 保留值类型。兼容既有用于动态验证的同名规则及单项 `Rule::distinct()`。

实际 HTTP 验证字符串前导零、大小写、数值和布尔参数、原始 JSON、嵌套映射中的逐项成员规则，以及表单值解码后的重复项。Artisan 路由注册与既有 ForEach 等 12 项消费者通过。三语正文、构建和 12 项浏览器检查通过。集合类型在反序列化阶段去重后的原始计数、完整输入形状恢复及赋值入口仍需单独核对。

原始证据保存在 `target/tmp/lr02-collection-members/`。

## 声明式规则消息与字段标签

核对固定教程 “Custom messages and labels”。支持字段的 `label = "..."`、逐项 `each(...).label(...)` 以及单条规则的 `.message(...)`，复用既有消息参数、比较字段名称和数组位置替换。错误键仍为原路径，只声明标签的字段不会进入 `validated()`。既有动态消息字典和回调接口保持兼容。

实际 HTTP 确认集合上限、引用字段和逐项数据库规则的自定义文案，嵌套字段保留错误键。直接从三语正文提取并运行示例，核对三种语言渲染。24 项消费者通过，含现有 ForEach、DataAware、ValidatorAware、邮件模式及本机 DNS。父提交的邮件 HTTP 测试已复现缺少应用语言配置，修复限于测试夹具。三语正文、构建、12 项浏览器检查及锚点通过。32 GB 停线触发一次，守卫清理后复跑成功。

ForEach 的数据库用例以独占 MySQL 8.4.13 运行，复验实际通配字段查询、写连接选择及容器回收。隔离根骨架执行 `./artisan route:list --json` 退出 0，读取 6 条路由。范围格式、框架目标 Clippy（保留已知基线例外）和宏全目标严格 Clippy 通过。

类型不匹配的 `invalid` 消息、输入路径恢复和多个解码错误的收集仍待验收。

原始证据保存在 `target/tmp/lr02-validation-messages/`。

## 类型不匹配的消息

核对固定教程中字段 `invalid = "..."` 和 `each(...).invalid(...)`。类型化请求、显式 `Request::parse` 及 `Query<T>` 共用派生的只读提示，支持标签、位置、嵌套列表和映射。显式解析只查提示，不执行授权或规则；类型不匹配才使用自定义错误，缺失字段和正常规则消息保留。集合 `bail` 已阻止子规则及其解码错误进入失败结果，路径比较保留键的实际分段。

19 项测试通过，覆盖真实 TCP 的 422 和 400、括号表单、嵌套路径、可选查询回退和超限且成员无效的 SQLite 请求。其中三项从三语正文提取示例，并通过实际 HTTP 内核验证文案。另用独占 MySQL 8.4.13 复验 ForEach 数据库分支并回收容器。隔离根骨架 `./artisan route:list --json` 退出 0 并列出 6 条路由。范围格式、框架目标 Clippy（既有基线例外）、宏全目标严格 Clippy、三语正文、构建、锚点和 12 项浏览器检查通过。

目前 Serde 仍只报告第一个解码错误。多字段恢复、Serde 别名的路径映射及完整字段类型规则继续核对。通用 `Json<T>` 仍接受任意 `DeserializeOwned`，保留自己的正文解码入口。

原始证据保存在 `target/tmp/lr02-input-shape-messages/`。

## 枚举和类型化 ID

对照固定教程 “Enum and ID fields” 和 `macros/database/src/binding.rs`。根入口及 Prelude 导出 `Enum` 和 `Newtype`。无字段枚举使用 Serde 序列化名称投影，接入 `one_of` 和集合去重；单字段包装使用内部值投影，支持 `min_value`、`max_value`、文本转换和现有路由参数。类型化比较复用现有数值解析及消息字典。

真实 TCP 验证枚举别名、无效名称、值不在候选项、别名解码后重复、上下界、元组 ID 框架抽取和实际链接。括号表单验证 Unicode 文本转换。12 项测试通过，其中一项直接编译并执行与三语正文一致的代码。隔离根骨架 `./artisan route:list --json` 退出 0。范围格式、目标 Clippy（既有基线例外）、宏全目标严格 Clippy、三语正文、构建、同名锚点和 12 项浏览器检查通过。

本批覆盖已解码值的精确选择。类型化数字及日期的字符串选项解析、浮点区间构造和代码生成的数据库读写适配继续分别在完整规则及 LR-03 验收。

原始证据保存在 `target/tmp/lr02-validation-scalar-types/`。

## 同级字段的多个解码错误

核对固定框架 `crates/http/src/validation/typed.rs` 的失败路径和教程的类型错误示例。正常解码继续走现有 Serde。首次失败后，宏为可独立读取的字段提供检查入口，复用 JSON 和表单解码。结果保留实际提交的别名、字段提示、默认值和普通规则的同路径优先级。查询中可回退的选用值会被丢弃，集合短路仍会抑制后代错误。诊断上限为 32 个路径。

19 项回归通过。真实 HTTP 覆盖 JSON、括号表单、接受的别名和自定义反序列化字段，以及 `Valid<T>`、`Request::parse` 的 422 和 `Query<T>` 的 400。ForEach 的数据库分支再以独占 MySQL 8.4.13 验收，容器已回收。实际根骨架 Artisan 路由列表、三语站点及 12 项浏览器检查、范围格式、目标 Clippy（既有基线例外）和宏全目标严格 Clippy 通过。

本批覆盖可独立读取的声明字段。单个子对象或集合内部的多项错误收集、`flatten` 和自定义反序列化继续逐项核对。既有手写 `Validate` 实现保留原解码入口。

原始证据保存在 `target/tmp/lr02-input-sibling-errors/`。

## 去重集合的原始数量

对照固定 `crates/http/src/validation/collections.rs`。`max_items` 在集合去重后仍按提交数量检查，`min_items` 按解码后的数量检查。集合的 `distinct` 比较两种数量以识别在解码或文本转换中合并的重复项。仅保留发生数量变化的路径，新数据与字段替换清理相应计数，子验证器继承对应作用域。显式数值上下界也复用现有指数上限。

24 项回归通过。真实 HTTP 验证嵌套 `BTreeSet` 的 JSON 和表单、大小写转换后重复、原始上限与解码下限。已有输入投影、文件、动态错误和验证器上下文回归通过。隔离根骨架 `./artisan route:list --json` 退出 0。范围格式、目标 Clippy（既有基线例外）、宏全目标严格 Clippy、三语文档构建和 12 项浏览器检查通过。

独占 MySQL 8.4.13 的 ForEach 数据库用例通过，临时容器已回收。

原始证据保存在 `target/tmp/lr02-collection-submitted-counts/`。

## 嵌套对象与集合的多个解码错误

对照固定输入解码器的嵌套失败路径及错误上限。声明的对象、列表、定长数组和映射可继续读取其他成员，保留原始分段、别名和索引。直接发生形状错误的节点只报告该节点。诊断复用现有 Serde，限制到 32 个解码错误、64 层和 4096 次检查；成功请求沿用一次正常解码。

21 项测试通过。真实 HTTP 验证 JSON 与括号表单的相同六个错误、映射字面点、可选子对象、列表位置及别名，40 个错误的输入按上限输出 32 项；同时覆盖 `Valid<T>` 和显式解析。三语构建、锚点、12 项浏览器检查、范围格式、目标 Clippy（既有基线例外）、宏全目标严格 Clippy 以及隔离根骨架 Artisan 通过。

使用独占 MySQL 8.4.13 复验已有 ForEach 数据库消费者，临时容器已回收。最终表单断言单独复验本组 8 项。

定制反序列化、扁平字段、成功提交时规则对别名的解析，以及分别汇总多个普通规则和缺失类型的次序仍需核对。

原始证据保存在 `target/tmp/lr02-input-nested-errors/`。

## 别名提交的规则、错误键与上传

核对固定输入规则的声明名和提交路径映射。类型化请求与查询在规则运行前使用 Serde 声明名，错误键映射回实际提交键，包括嵌套父键、映射键及上传字段。Serde 仍处理重复字段和类型错误。查询回退使用提交时的键，字段规则及相关字段引用使用声明名。文件索引和文件形状与字段一起迁移。

30 项测试通过，真实 HTTP 覆盖必填字段仅用别名时返回 200、嵌套错误使用两级别名、重复提交报 422、查询别名的 400 和宽松回退、Multipart 上传正常及超限；补充了文件、验证器动态修改和其他既有消费者回归。独立根骨架 Artisan 路由列表退出 0。范围格式、目标 Clippy（既有基线例外）和宏全目标严格 Clippy 通过。

ForEach 的独占 MySQL 8.4.13 用例通过并清理容器。三语正文、站点构建和 12 项浏览器检查通过。

扁平字段和自定义容器解码的类型诊断仍列为后续对账。

原始证据保存在 `target/tmp/lr02-input-aliases/`。

## 表单的类型化策略授权

固定 Laravel Rust v0.1.3 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 Validation「Authorizing with a policy」、`auth/policy.rs` 和输入宏 `validation/settings.rs`。接通 `#[validate(authorize(PostPolicy::update, route("post")))]`、`Request::can/authorize`、`Authorizable` 和 `Access`。保留原动态 Gate 和授权响应，策略可同步或异步、接收登录用户或可选用户，以及零到三个路由参数。

真实 TCP 经 Guard 和 SQLite 模型绑定验证以下行为。未登录和策略拒绝在输入解码前返回 403，公开原因保留。策略可隐藏记录并返回 404，绑定时找不到记录也返回 404。通过授权后才执行验证并返回 422 或进入处理器。策略与动作读取同一模型实例。另行覆盖允许访客的异步策略和多模型同步策略。

15 项定向测试通过，独占 MySQL 8.4.13 与 SQLite 绑定消费者各复验通过，临时容器已回收。隔离根应用 `./artisan route:list --json` 退出 0。已检查范围格式、目标 Clippy 及宏包全目标严格 Clippy。目标 Clippy 沿用既有三个框架 lint 例外。三语文档内容、构建、策略小节锚点和 12 项浏览器检查通过。

本批策略路由参数使用已显式注册的模型绑定，复用原实例且允许无 Clone 的 Eloquent 模型。固定基线的隐式 `Request::model`／`Bound`、策略声明宏以及依赖隐式模型的动态请求规则仍待对账。证据保存在 `target/tmp/lr02-form-policies/`。

## 依赖路由模型的动态规则

固定教程「Adding rules from the request」中的库存限制已通过真实 HTTP。授权通过后解码订单，`ValidatesRequest::rules` 查找 `RouteModel` 并追加数量上限。测试覆盖超限返回 422、合法数量返回 200、商品缺失 404，以及拒绝授权时不解码正文也不查询记录。动作再次读模型复用同一查询。三语示例直接提取，通过已配置认证 Guard 在内核运行真实处理器。

验证中复现了直接重复调用 `RuleSet::field` 时的 500。当前教程及消费者用既有 `append_field`，此前的 `field` 重复拒绝行为保持兼容。固定 `Rules::field` 的流式追加调用和隐式策略模型仍单列待办。证据和路由消费者见[按需路由模型](lr-02-routing.md#按需路由模型)。

## 声明式文本、位数与字段关系

对照固定 Laravel Rust v0.1.3 的 Validation「Text and choices」与 `validation/{rules,text,decoded}.rs`。新增 `Rule` 构造器及 `#[validate(...)]` 入口，覆盖 Unicode 字符组、ASCII 与大小写、四种前后缀、四种位数边界、`same`、`different` 和 `not_one_of`。与原规则共用错误格式、占位符、集合展开及验证时机。预定义 Unicode 正则复用已编译规则。数组参数保留字面逗号，调用路径无需组装规则字符串。新字段关系相对当前对象解析，原字符串规则继续使用既有绝对路径和通配符。

真实 TCP 上的 JSON、URL 编码表单、Unicode 组合标记、ASCII 位数、前导零、嵌套同名字段、失败路径及自定义消息通过。程序化构造同时核对字面逗号、原有严格候选值类型和新 ASCII 对控制字符的支持。共 62 项回归通过，含先从三语文档提取再运行的 3 个示例。MySQL 8.4.13 复验真实 HTTP 数据库验证及写连接，容器已回收。夹具和隔离根应用的 Artisan 路由列表、三语正文及站点、3 个锚点和 12 项浏览器检查通过。范围格式、目标 Clippy（既有基线例外）及宏包全目标严格 Clippy 通过。

原字符串 `ascii` 保留 PHP 兼容字节集，类型化 `ascii` 接受全部 ASCII 字符。候选值沿用本仓 `one_of` 的类型严格比较，本次新增 `not_one_of` 与之对称。固定 Rust 版对数字、布尔、UUID 等会按字段类型解析文本候选，此差异仍登记。证据保存在 `target/tmp/lr02-text-rules/`。

## 类型化数值范围、字段比较和小数位

对照固定 Laravel Rust v0.1.3 Validation「Numbers」及 `validation/{rules,numeric,decoded}.rs`。接通程序化 `Number`、数值上下界、`between`、`gt/gte/lt/lte`、`decimal`、`decimal_between`、`multiple_of` 及对应声明。浮点阈值通过其十进制表示比较，非有限阈值和零除数正常失败。范围和字段比较保留原有十进制指数防护。原 `Into<BigDecimal>` 上下界调用、消息键和 PHP 规则字符串继续使用既有契约。

真实 TCP 验证 JSON 和 URL 编码表单、`u64::MAX`、精确倍数、尾零、嵌套对象及 422 消息。38 项相关回归通过。直接提取运行三语教程示例 3 项通过。独占 MySQL 8.4.13 的数据库验证写连接通过并回收容器。隔离根应用及测试夹具的 Artisan 路由列表、范围格式、目标 Clippy（既有基线例外）、宏包全目标严格 Clippy、三语站点及 12 项浏览器检查通过。

保留实际反例。将 `0.9999999999999999` 作为 JSON 数字提交时，当前 JSON 解码得到 `1.0`，相同表单字符串解码仍小于 1。初轮相邻值用例失败，最终回归比较了保持可区分的输入。下一批验证 JSON 浮点往返精度及旧格式兼容。固定教程的精确 Decimal 类型及数据库消费另行对账。证据和诊断日志保存在 `target/tmp/lr02-numeric-rules/`。

## JSON 浮点值的往返精度

使用固定 Laravel Rust v0.1.3 的请求数值解码作为对照。框架使用现有 Serde JSON 的 `float_roundtrip`，使 JSON 进入 `Value` 后保留最近的 `f64`。真实 HTTP 验证 `1.0` 两侧的相邻值、`u64::MAX` 的完整正文往返、超范围指数的 400，以及类型化 Validation 中 JSON 与表单对同一个相邻值的比较。序列化形状、请求正文上限和现有媒体类型规则保持。

120 项 HTTP、请求、验证、JSON Schema 和 TestResponse 回归通过。排除已在父提交复现且已登记的异常响应优先级用例，该项另行验收。实际 MySQL 8.4.13 数据库验证写连接通过并回收容器。隔离根应用 Artisan 路由列表通过。实际二进制启动后 GET `/up` 返回 200 和 JSON 状态，HEAD 返回 200 和空正文，SIGINT 退出 0。目标 Clippy（既有基线例外）、范围格式、三语文档构建和 12 项浏览器检查通过。

此处保留现有 JSON 数字数据模型与 Cargo.lock。固定上游的任意精度 JSON 表示及数据库 Decimal 类型仍分别核对。日志位于 `target/tmp/lr02-json-float-roundtrip/`。

## 日期、时间戳与原提交格式

对照固定 Laravel Rust v0.1.3 Validation「Dates and times」及 `validation/dates.rs`。类型化声明提供日历日期、RFC 3339 时间戳、strftime、IANA 时区、五种相对字段比较和四种当天边界。当天使用应用时钟的 UTC 日期，同对象引用保持类型化输入路径。PHP 兼容的 `Rule::date`、`Rule::timezone` 及动态规则字符串继续沿用既有解释，原生程序化构造用 `Rule::calendar_date` 和 `Rule::iana_timezone` 区分。

复现了 `jiff::Timestamp` 解码将闰秒归整并被原规则放行的问题。类型化投影现在保留拼写已改变的原提交字符串供格式敏感规则读取，使用别名规范后的路径，在子验证器中同步作用域。字段替换、排除和重置都会清理对应投影记录。真实 TCP 验证闰年、偏移换算、纳秒、非法闰秒、时区、严格本地格式、原始别名和嵌套数组。冻结应用时钟实测 UTC 跨日。76 项回归全部通过，含直接提取编译运行的三语示例、原 PHP 规则、目录消息和变更验证器消费者。新增消息提供三种维护语言，其他语言使用现有回退机制。

MySQL 8.4.13 真实 HTTP 写连接复验通过，容器已回收。隔离根应用和夹具的 Artisan、范围格式、目标 Clippy（既有基线例外）、宏包全目标严格 Clippy、三语构建和 12 项浏览器检查通过。本入口需显式日期规则，固定上游时间值类型的自动格式检查及集合重排中的格式检查仍待对账。日志位于 `target/tmp/lr02-temporal-rules/`。

## 声明式地址、标识符与正则格式

对照固定 Laravel Rust v0.1.3 Validation「Formats」「Regular expressions」及 `validation/{addresses,text,rules}.rs`。声明支持默认 HTTP/HTTPS 与自定义 URL 方案、带连字符 UUID 及版本、ULID、各 IP 家族、MAC、颜色、JSON、Base64 和 Rust 正则。URL 与 UUID 使用原提交文本，经类型化解析归整后仍检查原始格式。原生正则编译期校验字面量并复用已编译规则。启用既有 URL 与 UUID 依赖的 Serde 支持，宏使用已锁定版本的 regex。

真实 TCP 核对 JSON、表单、绝对 URL、非法方案和修复候选、UUID 直接解码及别名、非法地址、正反正则和自定义消息。62 项相关回归通过，包括三语示例 3 项、既有 PCRE 和邮件模式。独立 rustdoc 编译失败示例通过，实际 Cargo 负例在对应字面量报告不支持环视。实际 MySQL 8.4.13 写连接复验通过并回收容器。Artisan、范围格式、目标 Clippy（既有基线例外）、宏包全目标严格 Clippy、三语构建和 12 项浏览器检查通过。

程序化的 `url_schemes`、`uuid_version`、`rust_regex` 与 `rust_not_regex` 保留原有 `Rule::url()`、`Rule::uuid()` 及 PCRE builder 的调用方式。省略显式规则时，固定原生 UUID、ULID、IP 等类型的自动错误语义仍待核对。本批验证已有邮件扩展模式，固定 Rust 的邮件默认选择单独核对。证据保存在 `target/tmp/lr02-format-rules/`。

## 字段存在与接受确认

对照固定 Laravel Rust v0.1.3 Validation「Presence and acceptance」与规则调度。补齐 `#[validate(filled, missing, prohibited, accepted, declined)]` 的声明入口，复用已验证的内置构造器和存在规则调度。`required`、`present` 沿用原入口。真实 HTTP 覆盖未提交、显式 null、空字符串、必填 0／false、选中与未选中复选框。隐式失败阻止同字段后继规则，`prohibited` 与后继格式失败分别报告。JSON 仍按声明的 Serde 类型解码，标量接受规则本身沿用现有语义。

57 项相关回归通过，含三语示例直接编译运行 3 项、原固定 PHP 调度与旧 HTTP 消费者。实际 MySQL 8.4.13 数据库验证写连接通过并回收容器。隔离 Artisan 路由列表、范围格式、目标 Clippy（既有基线例外）、宏包严格 Clippy、三语正文、站点构建和 12 项浏览器检查通过。依赖字段的条件及按 Rust 字段名解析序列化路径继续核对。证据位于 `target/tmp/lr02-presence-rules/`。

## 类型化规则字段引用

对照固定 Laravel Rust v0.1.3 Validation「Conditional rules」的同对象字段引用及宏的 `FieldNav`。关系、数值和时间比较规则可直接引用 Rust 字段。宏生成类型化导航，检查路径每一段，并按 Serde 输入名构造路径，对点、星号和反斜杠转义。导航支持 `Option`、`Box` 和 `Sometimes`。动态规则及声明中显式传入的字符串仍采用序列化字段路径。类型导航生成方法带有内部前缀，规避与 Rust 关键字冲突，编译器诊断仍指向出错的路径段。条件规则所用的入口另行核对。

真实 TCP 请求验证 JSON、表单、别名、驼峰、包含字面点号的 Serde 名、`Option<Box<Address>>`、列表对象内独立引用及准确的 422 字段。独立 Cargo 负例在 `address.contry` 的路径段报 E0599，拒绝拼错字段。最终快照 35 项测试通过，其中三语示例 3 项直接提取编译运行。实际 MySQL 8.4.13 写连接验证通过，测试容器已回收。日志位于 `target/tmp/lr02-field-references/final/`，三语站点和浏览器检查日志位于同批上一级目录。

隔离根应用及夹具 Artisan 路由列表、目标 Clippy（沿用既有基线例外）、宏包全目标严格 Clippy、范围格式和差异检查通过。三语正文、站点构建、三个教程锚点与 12 项浏览器检查通过。

## 声明式条件规则

对照固定 Laravel Rust v0.1.3 的「Conditional rules」与 `validation/presence.rs`。接通 23 个条件声明，包括条件必填、禁止、接受、拒绝、存在、缺失，以及 `prohibits`。沿用现有调度、错误和旧版字符串规则，声明式路径按当前结构体解析 Serde 输入键。实际 TCP 的 JSON 和表单覆盖大小写敏感文本、布尔复选框词、等价十进制值、同一列表中各对象独立判定、按别名查找可选的嵌套同级字段，以及有值和显式 null 的区别。覆盖所有 23 个声明和 24 个并存的错误键。

旧版分支的校验实现未找到可复用的类型化宏。保留现有 `Rule::required_if(bool_or_callback)`、`required_unless`、`prohibited_if` 及 PHP 字符串的条件解释。固定 Rust 的同名双参数程序化构造器和已解码字段的专用比较（如 f32 及日期）继续按公开契约核对。

59 项测试通过，含独立提取并运行的三语示例，以及 ForEach、DataAware／ValidatorAware、邮件扩展模式和动态条件现有消费者。旧 HTTP 条件文案夹具缺少语言配置，复验时为该夹具显式配置英语。用实际 MySQL 8.4.13 复验写连接和 ForEach 通配列，容器已回收。实际根应用 Artisan 路由列表、范围格式、目标 Clippy（沿用既有基线例外）、宏包全目标严格 Clippy、三语构建和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-declared-conditions/`。

## 类型化候选值

对照固定 Laravel Rust v0.1.3 Validation「Text and choices」与 `Decoded::matches_choice`。现有程序化 `Rule::one_of` 与 `Rule::not_one_of` 保留 JSON 类型和值的严格比较。声明中的文本候选使用输入类型的 Serde 解码，复用集合成员的已有表单解码。整数等价十进制和 f32 舍入纳入比较，字符串逐字保留。原始 JSON 标量按固定规则转换为显示文本，保留整数精度。不能进行拥有式解码的类型沿用严格比较。旧版分支未提供可直接复用的类型化候选实现。

父提交的真实 HTTP 对合法整数、布尔、UUID 和 f32 候选返回 422。修复后，带前导零的整数候选、布尔词、f32、UUID 大小写、枚举的 Serde 名、字符串前导零和原始标量都按实际 JSON／表单测试通过，并核对拒绝候选的 422 键。42 项测试通过，含三语示例 3 项和原有程序化严格比较消费者。独占 MySQL 8.4.13 验证写连接通过，容器已回收。隔离根应用及夹具 Artisan、范围格式、目标 Clippy（沿用既有基线例外）、宏包全目标严格 Clippy、三语站点构建和 12 项浏览器检查通过。

程序化入口仍与固定 Rust 的通用文本候选契约有差异。其他序列化成文本的精确数值类型和自定义解码类型随各编解码器逐项核对。证据位于 `target/tmp/lr02-typed-choices/`。

## 基础流式规则和请求钩子

对照固定 Laravel Rust v0.1.3 的 `Rules`、`IntoRules`、`ValidatesRequest` 和「Adding rules from the request」。公开 `Rules::new/field/label/nullable/sometimes/validate`，重复字段按序追加，支持数组、迭代器及 2 至 12 项混合元组。复用 `RuleSet`、已接线验证工厂、字段显示名和有界路径处理。声明式验证与独立流式入口共用当前应用工厂，应用外使用已有默认工厂。旧分支没有可复用的同名流式接口。

活跃的 `ValidatesRequest::rules` 使用 `&mut Request` 和 `RuleSet`。新增 `fluent_rules` 允许使用同请求和 `Rules`，默认调用已实现的旧钩子，避免破坏已实现的 trait。正式教程区分两种入口。固定 Rust 的 `rules(&Request, Rules)` 同名契约有签名差异，后续继续对账。集合、别名及动态解码文案入口未计入本批。

真实 HTTP 和实际 Artisan 验证追加规则保留声明下限，动态上限随路由调整，支持表单和 JSON，核对授权先于解码及规则构建、动态查询错误的 404、两种钩子和原有按需模型消费者。48 项测试通过，含三语示例直接提取编译执行及独立验证的重复标签、规则元组、空值、缺失和非法转义路径。实际 MySQL 8.4.13 写连接验收通过并回收容器。范围格式、目标 Clippy（沿用既有基线例外）、根应用 Artisan 路由列表、三语正文、站点构建、页面锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-fluent-rules/`。

## 流式嵌套和集合

对照固定 Laravel Rust v0.1.3 的 `Rules::nested/each/each_value/keyed/nullable_items/item_label` 和子结构调度，复用既有 ForEach 展开和 `Validate` 字段规则。列表接受数组或以规范索引为键的对象，保留稀疏索引。映射检查对象键。配置的逐项规则可先于类型规则执行；切换对象与集合策略按构造顺序替换。可空项的普通规则跳过而显式必填继续执行。父字段 bail 失败时不执行其子规则，错误聚合和形状错误共用现有校验器。旧分支未提供可直接复用的流式集合入口。

真实 HTTP 覆盖 JSON 和括号表单、列表索引、映射键、输入类型规则失败、项目标签和附加规则。48 项回归通过，含三语文档示例直接提取编译执行、形状错误、可空项、规则替换及 ForEach 兼容。独占 MySQL 8.4.13 实测通配列和写连接，容器已回收。根应用和夹具 Artisan、范围格式、目标 Clippy（沿用既有基线例外）、三语正文、站点锚点及 12 项浏览器检查通过。

本批支持已配置的原始集合和子字段规则，运行期别名、自定义形状错误文案和固定上游的解码站位值另行核对。证据位于 `target/tmp/lr02-fluent-collections/`。

## 流式规则的运行期别名

按固定 Laravel Rust v0.1.3 的 `Rules::alias` 和 Definition 的提交键优先顺序办。规范键优先，缺失时使用最早声明且已提交的别名。使用现有输入别名映射与验证器编译，错误回到实际键，文件上传继续持有同一个文件句柄。独立 `Rules::validate`、请求流式规则、转换后的根 `RuleSet`、验证器 `set_data` 均使用同一入口。显式嵌套路径与具体列表索引已验证。

真实 TCP 验证 JSON 主键覆盖、多个别名、含点的字面别名、括号表单及 multipart 上传，反馈准确的 422 键。53 项测试通过，含三语示例提取编译执行、ForEach、验证器规则及数据重置、已有 Serde 别名。实际 MySQL 8.4.13 写连接复验通过并回收容器。根应用及夹具 Artisan、范围格式、目标 Clippy（沿用既有基线例外）、三语正文、站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-fluent-aliases/`。

运行期配置影响验证输入。请求模型已经按 Serde 解码，创建模型字段的别名仍在模型声明设置。动态子结构复用其类型别名以及由 ForEach 回调返回的别名定义继续对账。

## 流式形状错误文案

对照固定 Laravel Rust v0.1.3 的 `Rules::invalid/item_invalid` 及 `Schema::validate_raw`。流式声明可为对象、列表、映射和对象项的形状错误指定文案，复用显示名、位置占位符及现有错误袋。字段已经有显式规则错误时跳过隐式形状错误。非空形状错误用配置文案，禁止为 null 时仍保留必填消息。已有 `#[validate(invalid = "...")]` 负责解码失败的字段文案。

当前 `fluent_rules` 在完整解码后执行。固定版在解码出现错误时还能用站位值收集动态呈现配置，仍待单列验证。三语说明写明形状和 Serde 解码文案各自的入口。

新旧真实 HTTP 测试验证集合和对象项形状错误、自定义消息、精确 422 键、位置占位符、显式规则优先和可空字段。旧位置回归夹具补显式英语配置并复验。49 项测试通过，含三语示例直接提取编译运行。实际 MySQL 8.4.13 写连接和 ForEach 通配查询均通过，容器已回收。范围格式、目标 Clippy（沿用既有基线例外）、实际根应用及夹具 Artisan、三语正文、站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-fluent-invalid/`。

## 类型化邮箱语法

对照固定 Laravel Rust v0.1.3 对外的 `validation::valid_email`、声明式 `email` 与 `addresses.rs`。公开相同纯语法函数，声明与 `Rule::email_address()` 复用该函数。校验控制字符、国际化域名、无引号的注释、引号允许的本地部分及长度上界。使用固定上游也已锁定的 `email_address` 0.2.9，和现存的 `idna`，只增加已有包的直接依赖关系。旧分支的通用第三方校验器入口与固定 IDNA 和本地语法处理不同。

固定 Rust 的 `Rule::email()` 同名入口在本仓已有 RFC 默认值和链式消费者。本批兼容旧构造器、字符串规则、RFC 宽松／严格模式和 DNS、spoof、native filter 等显式选项。三语文档说明固定 Rust 的默认声明及程序化入口区别。

将固定源码的独立 `valid_email` 对照现有语料 9,359 个字符串，结果全一致。真实 TCP 与三语示例验证国际化地址、域名尾点、注释、引号及错误键。42 项回归通过，含 RFC 字符串和程序化构造、全部既有扩展模式以及隔离的本地真实 DNS。实际 MySQL 8.4.13 写连接复验通过，容器已回收。实际根应用和夹具 Artisan、范围格式、目标 Clippy（既有基线例外）、宏包全目标严格 Clippy、三语站点锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-rust-email/`。

## 声明式数据库表和列

对照固定 Laravel Rust v0.1.3「Database records」及 Validation 宏的存在性和唯一性声明。字面表和列走默认数据库连接，限定名中的前缀作为 Schema 或数据库名称。省略列时用实际 Rust 字段名，保留 Serde 请求键及错误路径。复用 `Exists`、`Unique`、查询构造器 `Conditions`、绑定参数和写连接。原程序化和 PHP 字符串入口继续支持旧连接前缀解析。旧分支未找到可复用的数据库类型化声明。静态表名与列名在宏编译时检查，实际负例在非法表名处失败。

真实 TCP 的同一用例分别使用独立 SQLite 文件、PostgreSQL 18.7、MySQL 8.4.13。核对 JSON、括号表单、别名与默认列名、有效和归档行、重复值、逐项查找和错误键。SQLite 另验 `main` 限定表。独占数据库容器均已回收。41 项回归通过，含从三语正文提取并经实际 HTTP 运行的 3 项。隔离根应用 Artisan、范围格式、目标 Clippy（沿用既有基线例外）、宏包全目标严格 Clippy、三语站点锚点和 12 项浏览器检查通过。

本批 `filter` 接收现有查询构造器的 `Conditions`。固定类型化模型列、依赖请求的过滤、忽略用户和路由模型、`DatabaseRules` 泛型构造与上游列组合表达式仍待对账。证据位于 `target/tmp/lr02-db-literals/`。

## 类型化密码策略声明

对照固定 Laravel Rust v0.1.3 Validation「Passwords」「Current password」及 `PasswordRule`、`Rule::password()`、宏内 `password(...)` 与 `current_password`。新增可复制的类型化策略，经 `with_services` 注册到当前应用。在执行规则时解析策略，独立验证使用八字符默认。字段选项独立，包括字面零的最大长度。重复选项会在实际宏编译中拒绝。复用既有复杂度、错误提示、命名守卫与验证器；原有密码策略回调优先级和扩展能力保留。旧分支没有可直接复用的类型化策略声明。

真实 TCP 的两个应用同时使用不同默认策略，验证单字段覆盖、长度、符号、确认和空成功响应。真实登录身份的命名请求守卫及 bcrypt 覆盖当前密码正确、错误和访客。17 项通过，含三语示例 3 项、原密码验证、泄漏服务本地回环、Artisan 密码策略及有效的应用语言夹具。实际根 Artisan、GET/HEAD `/up` 与 SIGINT 退出 0、范围格式、目标 Clippy（沿用既有例外）、宏包全目标严格 Clippy、三语锚点和 12 项浏览器检查均通过。证据位于 `target/tmp/lr02-password-policy/`。明文敏感类型、字节限制与按字段去除旧输入单列接续。

## 密码输入类型、字节限制和旧输入

对照固定 Laravel Rust v0.1.3 的 `hash::Password`、`MAX_PASSWORD_BYTES`、类型化密码校验和旧输入路径。新增只接受字符串并脱敏 Debug 的类型，持有可清零的缓冲，能直接传给已有哈希门面。编译反例确认它没有 `Serialize`。类型化字段和新的原生密码策略验证 UTF-8 字节数，限制 72 字节。原来的 `rules::Password` 仍沿用其既有策略和哈希配置。独立验证也有可读的字节限制消息，内置 18 语及英文发布模板均已核对两个变量。

已声明的密码字段、密码确认、实际别名和集合位置在类型化验证或解析时记录。失败重定向、显式重定向的旧输入和 `Request::flash*` 共用移除逻辑，保留非敏感字段及列表位置。覆盖字面点号键、重复提交的别名、JSON 与括号表单、嵌套对象和映射。未声明类型和由程序化规则动态选定的自定义字段另行核对。主动读取或手动记录原始请求与明确的哈希输入仍由应用控制。

真实 TCP 验证 72／74 字节边界、实际 bcrypt 哈希及复验、局部别名和确认去除、CSRF、同一 Cookie 的旧输入回访、错误重定向及正常流转。18 项回归通过，含三语实际示例、密码策略、现有当前密码、流式规则和实际 Artisan 密码消费者。独立根应用 Artisan、GET/HEAD `/up`、SIGINT 退出 0、范围格式、目标 Clippy（沿用既有例外）、宏包全目标严格 Clippy、三语锚点与 12 项浏览器检查通过。证据位于 `target/tmp/lr02-password-input/`。

## 程序化密码规则的旧输入

对照固定 Laravel Rust v0.1.3 的 `Rules::password_paths` 和旧输入处理。请求验证器在执行字段前登记已编译的密码和当前密码规则路径，覆盖停止在更早字段的情况。根据提交数据展开集合路径，并使用已声明别名与已有输入映射。去除真正提交的密码和确认字段；匹配及旧输入清理复用声明字段使用的路径逻辑。独立验证没有请求，照常返回结果。应用主动持有或手动记录原始数据的行为保持。

13 项回归通过，另以最终验收源复验密码公开消费者。真实 TCP 和实际 CSRF、Cookie、旧输入回访验证程序化规则成功、早停失败、根别名和父路径别名并存、字面点号别名、通配集合及普通路径保留。正反重定向通过处理器输出分别核对。三语示例、范围格式、目标 Clippy（沿用既有例外）、实际 Artisan、GET/HEAD `/up` 和 SIGINT 退出 0、三语锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-password-rule-secrets/`。

## 类型化 multipart 文件

对照固定 Laravel Rust v0.1.3 的 `validation.md#files`、类型化解码器和 `UploadedFile`。`Valid<T>` 和 `Request::parse` 复用原有 multipart 解析及请求文件缓存。单个文件、可选文件和列表成员从实际文件分段解码，保留字段别名、表单类型转换和后续存储能力。实际文件引用通过同步 Serde 新类型入口传入，普通表单标量或 JSON 无法构造上传句柄。派生输入标记可接收文件的字段，保证旧 `Option<String>` 文件规则仍投影为 `None`。解析保留原有非 multipart 输入行为，并且不执行验证规则。

真实 TCP 覆盖文件、缺省和已提交的可选别名、列表、独立读解码、磁盘存储、大小边界、提交其他无效字段时保留准确的错误键、表单及 JSON 文件伪造反例。原有嵌套别名、文件规则和存储消费者通过。原生文件规则构造和从手动构造的已类型化值运行独立验证仍需单列核对。38 项回归通过，含三语文档的实际示例。范围格式、框架目标 Clippy（沿用既有基线例外）、宏全目标严格 Clippy、独立根应用 Artisan 路由列表、GET/HEAD `/up`、SIGINT 退出 0、三语站点及 12 项浏览器检查均通过。本批证据位于 `target/tmp/lr02-typed-upload/`。

## 原生上传规则

对照固定 Laravel Rust v0.1.3 的 Files 教程、规则入口和内容签名实现。类型化声明提供 `file`、`image`、`mimes`、`extensions`、`min_kilobytes`、`max_kilobytes`。规则读取共享的上传句柄，非空列表及有键集合的每项都必须通过。内容只用识别到的签名，图片规则限定 JPEG、PNG、GIF、BMP、WebP，SVG 不通过。扩展名独立检查客户端文件名，大小用 1,024 字节计量。原有字符串规则及 `Rule::file() -> File` 保留其既有行为。程序化的原生检查写作 `Rule::uploaded_file()`，以区分已有的可配置 `File` 构造器。大小规则以原生规则名查找自定义消息，并复用已有文件大小译文作为默认。

真实 TCP 复验声明、别名、可选、列表、匹配混合格式的有键集合、每成员的大小限制、1023／1024／1025 字节边界、重命名文本、SVG、扩展名大小写、空和混合字段、按规则名替换大小消息。42 项回归通过，包括三语实际示例、旧文件规则、翻译和存储消费者。框架目标 Clippy（既有基线例外）、宏包全目标严格 Clippy、范围格式、三语站点和 12 项浏览器检查通过。独立根应用 Artisan、GET/HEAD /up 和 SIGINT 退出 0。已构造结构体的独立文件投影另行接续。证据位于 `target/tmp/lr02-native-file-rules/`。

## 已构造输入的文件验证

对照固定 Laravel Rust v0.1.3 的 `Validate::validate` 与 `UploadedFile` 的文件投影。派生输入可以把构造后持有的文件送入原验证器，沿用文件分段的形状和既有规则。列表保留实际位置，支持嵌套、含点映射键、可选及 Box 字段。独立验证没有 HTTP 授权阶段，正常的请求验证仍读取实际提交的上传。

原实现已复现两个反例。有效文件构造值无法通过独立验证，真实 multipart 经 `Request::parse` 后调用独立验证返回 422。修复后两者通过，并能指出名称错误与内容错误的实际位置。37 项回归通过，包括三语示例、实际 TCP、请求及构造值正反例。框架目标 Clippy（沿用既有例外）、宏包全目标严格 Clippy、范围格式、根应用 Artisan、GET/HEAD /up、SIGINT 退出 0、三语站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-standalone-uploads/`。

## 类型化模型列的数据库规则

对照固定 Laravel Rust v0.1.3 的 Database records 教程、`DatabaseRules`、派生宏及数据库验证用例。Eloquent 模型可声明 `Column<Model, T>`，用 `exists(Model::COLUMN)` 和 `unique(Model::COLUMN)` 对应同一模型的表和连接。类型约束覆盖兼容数值、可选字段及列表成员。保留原有字符串构造器的双参数签名，原生程序化模型入口为 `Rule::exists_column` 与 `Rule::unique_column`，另提供默认连接上的 `exists_in::<T>`、`unique_in::<T>`。当前列声明提供验证元数据，模型宏生成和完整查询表达式按 LR-03 接续。已存在的 Conditions 过滤可直接用于模型列，依赖请求用户或绑定模型的排除与过滤分批接续。

真实 TCP 验证默认连接的诱饵表不会影响命名连接、列表成员、别名、可选字段、普通过滤和 PHP 风格声明兼容。错误的输入类型在查询前拒绝，固定测试确认两个规则均如此。PostgreSQL 不可绑定的无符号边界和 NUL 文本、SQLite 整数边界也通过。默认验收 40 项通过，含 SQLite 3.54.1、三语教程消费者和既有规则。MySQL 8.4.13 与 PostgreSQL 18.7 各 2 项独占验收通过，临时容器均已移除。字段与模型列类型不匹配的反例确认编译失败。框架目标 Clippy（既有例外）、宏包全目标严格 Clippy、范围格式、根应用 Artisan、GET/HEAD /up、SIGINT 退出 0、三语锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-typed-model-columns/`。

从 `e97df50a5364eda068aca4c4b6f31f9286298057` 接续，对齐固定上游 `src/validation/database.rs` 的 `DatabaseRules` trait 及 Prelude 导入。将类型化构造器迁移为 `Rule::exists(column)`、`Rule::unique(column)`、`Rule::exists_in::<T>` 和 `Rule::unique_in::<T>`。动态双参数构造器更名为 `exists_named`、`unique_named`。现有输入正规化依赖 `DeserializeOwned + Serialize`，与上游数据库值转换约束的差异继续随原生数据库值契约核对。此轮采用现有数据库规则实现。

Rust 1.95.0／WSL2 的八个测试目标共 56 项通过，覆盖模型命名连接、默认连接、当前用户及路由过滤、动态规则、类型错误和真实 HTTP。三语验证与 Prelude 文档、站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr02-db-rules-trait/`。

## 唯一性规则排除请求对应的行

从 `0492bcf94159ae731643ff47930a6e23c933edfa` 接续，按固定上游 `Unique::ignore(id)` 与 `ignore_column` 公开签名迁移。`ignore` 默认匹配 `id`，列可在调用前后显式设置。空标识不排除记录，字符串 `NULL` 仍作为实际标识，输入转换失败通过正常验证异常管线返回。原生数据库值使用现有 `TryInto<Value>`，字符串声明继续使用既有解析规则。`Exists` 和 `Unique` 同时从 `validation` 公开导出。

Rust 1.95.0／WSL2 的 `validation_database_exclusion`、`typed_database_rules` 和 `validation_http` 共 28 项通过，实际 HTTP 覆盖两种链式顺序、空值、文本标识及转换失败 500。三语文档构建及六项浏览器检查通过，验收脚本 `target/tmp/rel-v01-wsl/lr02-unique-ignore/`。其他数据库及平台组合随最终验收复验。

对照固定 Laravel Rust v0.1.3 的 Ignoring a row、`Unique` 和数据库教程用例。实现 `ignore = user`、`user("column")`、模型列上的 `route("name")`、字面表上的 `route::<Model>("name")`，以及程序化 `ignore_user`、`ignore_route`、`ignore_column`。当前用户沿用 Request 的认证守卫，访客不排除行。路由继续用 `Request::model` 解析，包括 slug，和处理器的 Bound 共用缓存，按已加载模型主键排除。模型缺失仍返回 HTTP 404。显式 ID 继续使用两参数 `ignore(id, column)`。认证标识按已转义列的文本值比较，查询使用绑定参数；新排除路径保持空值安全，主键以外的列为 NULL 时仍参与唯一性检查。

真实 TCP 验证当前认证用户能保留自己的值、访客和其他行冲突、请求提交的任意 ID 不改变已认证身份、自定义列、含空键的重复行、slug 和同请求单次查找、未预绑定模型时的 404。默认验收 35 项通过，含 SQLite 3.54.1、三语示例、既有声明／认证／类型化绑定。MySQL 8.4.13 与 PostgreSQL 18.7 各 3 项独占验收通过，临时容器已移除。框架目标 Clippy（既有例外）、宏包全目标严格 Clippy、范围格式、根应用 Artisan、GET/HEAD /up、SIGINT 退出 0、三语锚点及 12 项浏览器检查通过。请求相关数据库过滤单独接续。证据位于 `target/tmp/lr02-database-exclusions/`。

## 数据库规则按路由模型过滤

从 `631091e845bf2c52f6a2c5f5a0857ed091bab3c2` 接续，对齐固定上游 `Exists::filter` 和 `Unique::filter` 的 `IntoCondition` 输入，复用现有查询条件转换。新增条件转换、可选空条件和多次过滤的实际消费者。Rust 1.95.0／WSL2 运行 `typed_database_rules`、`validation_database_exclusion`、`validation_http` 共 28 项通过，真实 HTTP 验证失效行被排除、活跃行仍参与唯一性检查、查询条件缺省及组合。三语站点构建及六项浏览器检查通过。验收脚本 `target/tmp/rel-v01-wsl/lr02-rule-conditions/`。

对照固定 Laravel Rust v0.1.3 的 Filtering rows、验证宏和数据库测试。`filter` 表达式支持 `route::<Model>("name")`，通过同请求的模型绑定取得实际主键，再将其作为绑定参数构造已有查询条件。支持类型化列的 `eq`、可空列的 `is_null`、字面表的 `col`，以及条件的与、或和取反。程序化规则可用 `filter_with_request`。查找继续遵循路由绑定和既有错误渲染。当前规则所需的列条件已落地，完整模型查询构造器和列生成仍在 LR-03 范围。

真实 TCP 验证列表的每个标签、团队数据隔离、归档和布尔组合、命名表、程序化唯一性及真实 404。处理器和多次规则执行共享一次模型查询。缺少模型类型的声明反例在编译期拒绝。默认验收 66 项通过，含 SQLite 3.54.1、三语实例和既有查询条件回归。MySQL 8.4.13 与 PostgreSQL 18.7 各 3 项独占验收通过，临时容器已移除。框架目标 Clippy（既有例外）、宏包全目标严格 Clippy、范围格式、根应用 Artisan、GET/HEAD /up、SIGINT 退出 0、三语锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-database-route-filters/`。

## 数据库构造器的查找消息

对照固定 Laravel Rust v0.1.3 的 `Exists::message`、`Unique::message` 和数据库失败处理。两个构造器可为查询无匹配或值重复指定提示，复用现有字段名替换和错误响应。输入类型错误仍走独立的类型提示，连接或查询失败仍走异常处理。声明后缀 `.message(...)` 保留，既有字符串入口及构造器默认消息不变。程序化 `exists_in::<T>` 和 `unique_in::<T>` 接受借用或拥有的表名、列名。

真实 HTTP 验证构造器模板、字段大小写替换、宏的自定义消息、类型错误及数据库失败。默认验收 25 项通过，含 SQLite、三语实例、规则变更和错误翻译回归。MySQL 8.4.13 与 PostgreSQL 18.7 各 2 项独占验收通过，临时容器已移除。框架目标 Clippy（既有例外）、范围格式、根应用 Artisan、GET/HEAD /up、SIGINT 退出 0、三语锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-database-builder-messages/`。

## 精确十进制类型与文本输入

对照固定 Laravel Rust v0.1.3 的 Decimal places and multiples 和数值类型。公开 `numeric::Decimal` 复用 BigDecimal，提供有界解析、精确运算、刻度保留、半偶舍入、哈希等值和字符串序列化。用 `Decimal` 构造数值规则阈值复用原比较器。表单文本和 JSON 字符串在声明式及独立验证保持精度，当前 JSON 数字解码仍沿用既有浮点解析，原数字字面量和数据库原生写入作为后续独立范围。

真实 TCP 验证超出二进制浮点整数精度的金额、保留尾零、运算结果和小数位、倍数、负数及指数限制反例。36 项回归通过，含独立值验证与三语教程实际消费者。框架目标 Clippy（既有例外）、范围格式、根应用 Artisan、GET/HEAD /up、SIGINT 退出 0、三语锚点及 12 项浏览器检查通过。证据位于 `target/tmp/lr02-exact-decimal/`。

## 类型化 JSON 的十进制数字原文

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 Validation「Decimal places and multiples」、`validation/typed.rs` 及请求 JSON 解码。当前 Rust 适配保留现有 JSON 解析和公开 `Value` 语义，在 `Valid<T>` 与 `Request::parse` 按声明字段取已验证正文的数值字面量。别名、嵌套列表、可空字段和字符串键映射走同一元数据。精确小数位规则按提交字面量判断；合并其他键保留原精度，显式改写同一键或替换输入使用新值。

71 项回归通过，含独立编译并运行的三语示例、真实 TCP 金额运算、相同二进制近似值的显式改写、多次出现的 JSON 键、尾零、指数写法以及普通 `f64`。隔离根应用 `./artisan route:list --json` 退出 0 并列出 6 条路由；GET/HEAD `/up` 均为 200，SIGINT 后退出 0。范围格式、框架目标 Clippy（现有基线例外）、宏全目标严格 Clippy、三语正文、站点锚点和 12 项浏览器检查通过。初轮三语提取夹具的重复导入和缺失处理器已修复；该轮未计入通过。证据位于 `target/tmp/lr02-json-decimal-input/`。

普通 JSON 正文仍沿用现有有限数值范围。超出范围时可提交 JSON 字符串；固定上游的超范围 JSON 数字、其他直接 JSON 解码入口、复杂 Serde 投影和数据库精确写入继续单列对账。

## 日期、地址与标识符的类型格式规则

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）Validation「Dates and times」「URLs and identifiers」、`macros/validation/src/validation/entries.rs` 和原测试 `typed_fields_check_their_format_without_a_rule`。`time::{civil::Date, Timestamp}`、`str::{Uuid, Ulid}` 及三种标准库 IP 地址类型通过现有规则树自动检查格式。通过实际 Rust 类型选择规则，支持类型别名同时避免对同名业务类型误判。兼容显式规则、字段标签和类型错误文案，并保留可空列表项。内置 RFC 3339 错误仍使用现有的时间戳专用翻译；固定上游的英文文案使用通用日期提示。此批仅引入对应验证类型，完整 `time` 与字符串服务另按各自章节核对。

默认 67 项及 Sanctum 组合 8 项通过，包括三语教程示例直接编译运行。真实 TCP 同时覆盖 JSON、表单、无效日历日期、闰秒、IP 版本、UUID 格式及版本、ULID 和带空值的日期列表。初轮测试的时间戳提示预期已按现有翻译修正。框架目标 Clippy（现有基线例外）、宏全目标严格 Clippy、范围格式、三语正文、页面锚点和 12 项浏览器检查通过。独立根应用 `./artisan route:list --json` 退出 0 并列出 6 条路由，GET/HEAD `/up` 返回 200，SIGINT 退出 0。证据位于 `target/tmp/lr02-native-type-formats/`。

## 类型化请求填充模型

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）Validation「Defining the input」「Handling the request」及 Models 的 Fill 派生和写入宏。接通 `#[input(fills = Post)]`、独立 `#[derive(Fill)]`、`#[fill(column = "...")]`、`#[fill(skip)]` 和 `model::create!(Post { ..form })`。当前模型以显式的大写类型化列常量为准，填充字段与列的类型由编译器核对。支持拥有输入、借用可克隆字段、显式列覆盖、未提交字段和显式 NULL。更新入口 `model::update_filled` 与创建入口均复用 Eloquent 批量赋值、转换与持久化。固定上游的模型生成列、通用 `update!`、关联及高级类型写入继续随模型公开契约对账。

默认 23 项回归通过，含三语教程示例直接编译并经 HTTP 内核写入 SQLite。真实 TCP 的创建、更新和请求反例分别在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 通过，覆盖值转换、预期的无写入 422、额外字段忽略、显式覆盖、非 Clone 字段按值填充与可空 PATCH。错误类型的填充列按预期编译失败。初轮借用输入被生成的 future 移走，现已在启动写入前完成类型化填充。专题夹具的模型时间戳和文档测试应用装配问题已修复并复验。独立库容器已回收。

根应用 Artisan 路由列表退出 0 并列出 6 条路由，GET/HEAD `/up` 均返回 200，SIGINT 后退出 0。框架目标 Clippy（现有基线例外）、宏全目标严格 Clippy、范围格式、三语正文、页面锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-input-model-fill/`。

## 策略按需查找路由模型

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）Validation「Authorizing the request」及 `macros/validation/src/validation/settings.rs`。策略参数支持按其实际类型和 `route("post")` 的路由名称查找 `RouteModel`。沿用已有请求级查询结果与作用域，执行策略前将同一共享值挂到请求。显式绑定优先，保留不实现 `RouteModel` 的原绑定对象。一个策略可混合两种绑定，沿用已有最多三个模型参数、同步及异步方法的契约。

真实 TCP 覆盖一请求一次加载、处理器共享模型、无授权 403、找不到记录及按策略隐藏记录 404、授权后才执行输入验证 422。23 项默认回归与 5 项 Sanctum 组合通过，含 SQLite 实际路由模型与直接提取运行的三语策略示例。独立 Artisan 路由列表退出 0 并列出 6 条路由，GET/HEAD `/up` 返回 200，SIGINT 退出 0。框架目标 Clippy（现有基线例外）、宏全目标严格 Clippy、范围格式、三语正文、页面锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-policy-route-records/`。默认策略发现和注册仍按授权章节核对。

## 类型化自定义规则与异步检查

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）Validation「Custom rules」「Asynchronous checks」及 `Field`、`ValidationRule`、`RuleError`。接入 `validation::ValidationRule`、`Field::get`、完整输入读取、上传借用、`Field::reject`、消息占位符和 `implicit`。声明支持规则名、路径、构造器和消息覆盖，程序化使用 `Rule::custom`，保留旧 contracts 规则与闭包。通过既有错误流程区分字段拒绝与执行失败，保留显式 HTTP 错误状态。当前 `InputValue` 是借用视图。任意表达式可用 `rule(Rule::custom(...))`；剩余的直接表达式语法、字段标签读取、字面错误和完整输入对象契约继续对账。

默认 51 项回归通过，含三语文档直接提取执行和旧规则扩展。真实 TCP 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证异步查询、早停、数据库失败 500、显式服务异常 503、相邻对象字段、上传文件、空值调度和位置占位符。初轮夹具的门面拼写改用项目 `Db` 后复验，临时库已回收。实际 Artisan 路由列表列出 6 条路由，GET/HEAD `/up` 均返回 200，SIGINT 退出 0。框架目标 Clippy（现有基线例外）、宏全目标严格 Clippy、范围格式、三语站点锚点和 12 项浏览器检查通过。证据位于 `target/tmp/lr02-native-custom-rules/`。

## 自定义规则的字段标签与字面错误

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `Field::label`、`Field::other_label`、`RuleError::invalid` 与实际消息处理。类型化规则使用验证器本身的标签解析，字面错误直接加入实际错误包，保留文本和占位符。模板错误仍经过占位符替换及规则消息覆盖。原有上下文规则继续直接等待原 future；两种规则使用同一空值和隐式规则调度。用具体转换保留 HTTP、数据库、验证和 I/O 错误来源，其他服务错误可通过 `RuleError::failed` 传播。

默认 51 项、Sanctum 3 项及 MySQL 8.4.13、PostgreSQL 18.7 各 1 项通过。测试覆盖嵌套标签、同一字段同时返回字面和模板错误、带 Retry-After 的 503、验证容量错误 413、数据库异常与旧规则。临时库已回收。三语正文、站点锚点与 12 项浏览器检查、范围格式及目标 Clippy（现有基线例外）通过。根应用 Artisan 列出 6 条路由，GET/HEAD `/up` 返回 200，SIGINT 退出 0。

工作区全量格式检查在干净父提交也命中相同的 34 个 AI／Gateway 源文件；候选额外三处仅为隔离的文档夹具。工作区严格 Clippy 报告原有 7 处 lint，涉及认证表达式、容器类型、Application 构造参数和验证器的集合表达式，本批未改对应行。两项全量检查未计为通过。首次缺失的旧 trait 导入已恢复，取消的中间候选及其守卫退出未计为通过。最终证据位于 `target/tmp/lr02-custom-rule-messages/`。

## 自定义规则的 Rust 表达式声明

对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）Validation「Custom rules」及 `macros/validation/src/validation/entries.rs`。字段和 `each(...)` 可以直接使用带泛型参数的规则表达式、全限定调用和返回规则的代码块。先按 Rust 语法识别完整表达式，再交给已有规则入口。内置比较、数据库条件、关键字、逐项标签和消息保留原有解析。

默认 26 项回归、MySQL 8.4.13 和 PostgreSQL 18.7 各 3 项通过。实际 HTTP 覆盖泛型逗号、全限定调用、逐项代码块和错误路径、早停、自定义占位符，以及现有候选、数据库、条件、时间与模型填充声明。首次定向 Clippy 发现夹具的同类型转换，改用实际 trait 工厂并复验。根应用 Artisan 和 GET／HEAD `/up`、SIGINT 退出 0、范围格式、宏全目标严格 Clippy、框架目标 Clippy（既有基线例外）、三语示例、站点锚点及 12 项浏览器检查通过。临时库已回收。证据位于 `target/tmp/lr02-custom-rule-expressions/`。

## 类型化解码失败时动态密码规则保护旧输入

固定请求验证在部分解码失败时仍可调用类型化规则以发现密码路径，继续用声明规则与真正的解码错误作最终裁决。本框架在原有 JSON、表单及上传解码器上，仅在解码失败分支尝试重建临时值，累计读取按次数和大小约束。重建结果只用于收集动态密码、别名及确认路径。钩子返回的错误或新规则不改变失败请求的验证判定，原输入和正式类型结果不使用占位值。任意 Serde 自定义解码和无法重建的枚举或容器形状仍须另项核对，必须普遍脱敏的字段以 `hash::Password` 或静态密码规则声明。 [固定请求验证分支](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/request.rs#L96)

macOS ARM64、Rust 1.95.0、锁定依赖。父快照用真实 TCP 复现回跳后旧输入仍含测试密码别名。修复后同一 Cookie 核对缺失或错误类型字段、JSON 与表单输入、别名和确认字段脱敏，保留非敏感和原始错误输入。JSON 422 只含真实解码错误，完整输入仍按动态规则验证，钩子失败仍按错误阶段返回 422 或 503。50 项默认测试通过，含浏览器表单管线、上传、声明及既有教程消费者。实际二进制 Artisan 路由清单和 `artisan test` 8 项通过。Inertia＋Sanctum 组合 8 项通过。范围格式、定向 Clippy（沿用三个既有 lint 排除）、三语站点与 12 项浏览器检查通过。证据在 `target/tmp/lr02-validation-recovery/`。

## 大小写转换后的类型化确认字段

固定教程在 `#[transform(...)]` 与 `#[validate(confirmed)]` 同时使用时，将确认值按字段类型解码并套用同一转换。OpenRust 继续复用类型化数据投影和已提交参数名，不修改请求输入。确认值在规则内部解析，支持字符串、可选字符串新类型与集合，集合比较不依赖迭代顺序。输入别名仍通过规范字段名寻找确认值。未带声明转换的规则保持既有严格比较。动态规则、嵌套无序集合及不具备 Serde 投影的自定义类型仍按剩余公开契约跟踪。 [固定转换确认实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/decoded.rs#L347) [固定教程消费者](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/validation_transforms.rs#L176)

macOS ARM64、Rust 1.95.0、锁定依赖。父快照对仅大小写不同的确认值返回 422。修复后 JSON 及 URL 编码表单、字段别名、Unicode、新类型无序集合去重和真正不同的确认值均通过。默认消费者 35 项通过，含实际 SQLite 排序规则下的 HTTP 验证、类型化 Query／声明规则和旧输入边界。实际二进制 Artisan 读取路由列表和执行三语文档示例 3 项，Inertia＋Sanctum 组合 7 项通过。追加 TCP 验证确认成功与失败，分别在默认和可选组合复验；三语站点锚点与 12 项浏览器检查通过。定向框架 Clippy（既有三个 lint 排除）和宏包全目标严格 Clippy 通过。具体默认和可选组合日志保留于 `target/tmp/lr02-transformed-confirmation/`。

## 泛型输入与查询字段转换

沿用固定版将大小写转换应用于已解码类型值的机制。本框架继续使用已有 Serde 远程定义，在泛型结构体上共用源类型参数、解码范围和字段类型约束。泛型 `#[input]`、`#[query]` 与同名属性共用入口，声明式确认从实际字段类型解码。当前支持的类型由 `TransformText` 约定，原始输入保持。复杂自定义容器反序列化、独立派生值投影、`Sometimes` 的组合及动态确认另项跟踪。 [固定类型化转换宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/validation/src/validation/mod.rs)

macOS ARM64、Rust 1.95.0、锁定依赖。旧快照拒绝泛型输入和查询两个公开声明。最终真实 TCP 验证带 Unicode、确认值和默认列表的递归泛型输入，以及显式 Serde 反序列化约束的类型化查询。默认 36 项消费者通过，含既有 SQLite 转换和验证 HTTP。实际 Artisan 路由清单及三语文档例子 3 项通过，Inertia＋Sanctum 组合 8 项通过，框架定向 Clippy（沿用三个既有 lint 排除）、宏包全目标严格 Clippy、三语站点锚点及 12 项浏览器检查通过。功能组合证据与命令日志保存在 `target/tmp/lr02-generic-input-transforms/`。

## 动态确认规则复用类型化字段转换

固定验证流程先构造并转换类型化输入，再运行请求规则，包括动态追加的确认。本框架在取得提交别名与嵌套字段的同一次遍历中记录转换字段的确认策略。动态 `Rule::confirmed()` 按具体字段路径复用同一类型化解码器与转换，覆盖嵌套列表的通配规则。非类型化数据仍用既有严格比较。未转换字段的类型化确认及嵌套无序集合等剩余特例继续跟踪。 [固定确认字段处理](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/text.rs#L164)

macOS ARM64、Rust 1.95.0、锁定依赖。父快照返回 422，包含根字段和嵌套项的错误。修复后真实 TCP 通过泛型输入和嵌套项的 Unicode 确认，真实请求内核验证不匹配仅在对应嵌套项返回 422。默认消费者 37 项通过，含旧数组、文件、查询和程序化规则。实际二进制 Artisan 路由清单与三语文档示例 3 项通过，Inertia＋Sanctum 组合 9 项通过。宏包严格 Clippy、定向框架 Clippy（沿用三个基线排除）、三语站点锚点及 12 项浏览器检查的证据位于 `target/tmp/lr02-dynamic-confirmation/`。

## 未转换字段的类型化确认

固定 Rust 的确认规则先将确认值解码成字段的实际类型，再比较投影值。本框架泛化已有确认解码器，使普通类型化声明和类型化请求直接追加的动态确认均可比较其字段类型。表单整数确认允许 `042` 与 `42` 比较，整数 JSON 字段的确认值要求数值。未经过类型化绑定的程序化验证维持严格比较。仅在请求规则含普通确认时收集未转换字段的类型元数据，已有转换字段保持兼容。自定义无法投影的值、组合规则内部及嵌套无序集合后续单列。 [固定确认解码源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/decoded.rs#L336)

macOS ARM64、Rust 1.95.0、锁定依赖。失败基线确认数字表单返回 422。修复后真实请求内核复验数字等价、数值不同、格式无效、JSON 数值与字符串。实际 TCP 复验动态追加的普通整数及既有 Unicode 规则。默认 38 项通过，真实 Artisan 路由清单及三语文档示例 3 项通过。Inertia＋Sanctum 组合 10 项通过。框架定向 Clippy 沿用三个基线 lint 排除，宏包全目标严格 Clippy、三语锚点与 12 项浏览器检查通过。首次构建因 32 GB 停线终止，释放 33,561,829,376 字节后重新构建，中断不计入通过。证据在 `target/tmp/lr02-typed-confirmation/`。

## 程序化条件的类型化值比较

- 对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/http/src/validation/{rules,presence,decoded}.rs`。新增公开 `RuleValue` 和十个 `*_value` 构造器，复用已存在的声明式条件调度。固定 Rust 的同名双参数入口与项目已有的单参数条件回调、旧多候选字符串入口存在签名或行为冲突，保留既有入口，通过有后缀的构造器表达单个类型化比较值。嵌套路径相对当前对象，集合和对象保持原结构。
- 原始表单及 JSON 的条件比较支持大小写敏感文本、复选框词、等价数字和严格比较聚合数据；依赖缺失时 `required_if_value` 跳过，其余比较默认以 null 为该依赖值。声明式规则用同一判定。实际 HTTP 验证全部十个入口、准确 422 键、通配列表同级字段、大小写和类型区分、整数组／对象相等以及显式 null 和缺失。
- 当前项目的 serde_json 未开启任意精度特性，不改变全项目 JSON 表示。128 位整数经有检查的 `TryFrom` 转换，超出精确范围时返回错误。已解码字段的 f32 特定舍入、日期和其他强类型比较仍在相应条目核对。本批以原始值语义验收。
- macOS ARM64 / Rust 1.95.0，默认 7 项及 Inertia／Sanctum 可选组合 10 项通过。旧多候选、条件回调、字段命名和验证消息回归通过。实际 Artisan 编译运行三语教程 3 例，包含成功及 JSON 422。主二进制真实 TCP GET／HEAD /up、JSON 404 和 SIGINT 退出 0。根格式、Rust 1.100.0 全工作区严格 Clippy、三语站点、三个正文锚点及 12 项浏览器检查通过。
- 初次 128 位整数转换尝试因现有 serde_json 的 `From` 支持范围编译失败，已换为检查转换。可选组合首次触发项目磁盘停线，守卫持锁清理释放 33,282,519,040 字节后重新验收。失败和中断均未计入通过。原始日志见 `target/tmp/lr02-programmatic-conditions/`，已清理临时教程与站点产物，保留编译缓存。Linux／Windows 复验留在发布阶段。

## 已解码标量的条件比较

- 对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/http/src/validation/decoded.rs`、`validation_composition.rs` 和日期／时间规范化消费者。沿用现有字段导航、Serde 名称、声明规则及错误调度，仅给能取得字段类型的 Rust 标识符引用装配类型化比较。加引号的路径、程序化原始比较、不能识别的类型、现有 PHP 字符串及条件回调继续用原入口。
- `f32` 按目标类型的有限精度比较。日期、民用日期时间、时钟时间、时间戳以及带时区时间用项目现有类型解析，时区不同但表示同一时刻时等价。支持可选字段、Box、Sometimes 的类型传递，继续保持缺失及 null 规则。类型化集合与定制结构的跨表示比较另行对账。
- 真实 TCP 的 JSON 和表单覆盖嵌套可选字段及 Serde 别名，按值比较等价偏移时间，拒绝未经匹配的输入，保留加引号的原始字段与字符串拼写语义，解码错误不会以替代值触发条件。既有字段引用、日期规则及三语示例随本批复验。
- macOS ARM64 / Rust 1.95.0，默认 7 项及 Inertia／Sanctum 可选组合 14 项通过。实际 Artisan 编译运行三语教程 3 例，验证等价时刻和浮点数的成功与 422。真实主二进制 GET／HEAD /up、JSON 404 及 SIGINT 退出 0。根格式、Rust 1.100.0 全工作区严格 Clippy、三语站点、目标锚点与 12 项浏览器检查通过。已清理临时教程和文档构建产物，保留可复用编译缓存和 `target/tmp/lr02-decoded-conditions/` 内的证据。Linux／Windows 仍归发布复验。

## 类型化集合的条件比较

- 对照固定基线 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `Decoded::matches_condition` 与 `conditional_presence_rules_compare_array_and_object_expectations_canonically`。沿用字段导航和标量比较。有序数组／列表逐项比较，HashSet、BTreeSet 与 IndexSet 核对成员并忽略顺序及重复，键值映射核对完整键集合与递归的类型化值。保留程序化原始聚合、带引号路径和既有字符串入口。
- 实际 TCP 的 JSON／表单覆盖顺序敏感的浮点列表、乱序且重复的集合、带数值文本的集合预期值、布尔列表、嵌套时间戳映射及别名对象。逆序列表、不同成员和不同映射键不会触发该条件。测试同时确认原始字段路径不会自动得到集合语义。自定义 Serde 对象更复杂的类型恢复和数值超范围问题仍单列。
- macOS ARM64 / Rust 1.95.0，初轮默认定向 7 项通过，包含布尔列表的最终 Inertia／Sanctum 组合 14 项通过。实际 Artisan 编译运行三语集合教程 3 项，原生 HTTP GET／HEAD /up、JSON 404 及 SIGINT 退出 0。Rust 1.100.0 全工作区严格 Clippy、根格式、三语站点、三个目标锚点及 12 项浏览器检查通过。已回收临时教程和文档构建产物，保留编译缓存及 `target/tmp/lr02-aggregate-conditions/` 的验收日志。Linux／Windows 目标留在发布验收。

## 自定义字段解码的多项错误

- 对照固定 Rust 的类型化输入、字段别名和逐字段诊断。接通现有 InputProbe 对 Serde `deserialize_with` 与 `with` 的探查。主解码失败后，使用同一个声明的解码器分别检查尚未定位错误的独立字段，沿用 JSON／表单的原生反序列化路径、上传位置和探查预算。失败字段使用实际提交名和声明的 `invalid` 消息。Serde 默认值仍允许缺键，带自定义解码器的字段缺键时由 Serde 原语义判定。
- 实际 TCP 在 `Valid<T>` 和 `request.parse::<T>()` 两个入口覆盖普通字段和两个自定义字段同时失败、JSON／表单、别名、正确的十六进制输入，以及省略可选字段。动态规则的替代值调用及其脱敏行为保持现状。固定版测试 `request_rules_never_read_a_field_that_failed_to_decode` 要求解码失败后不调用动态规则，本仓旧验收依赖这个调用识别临时密码别名，兼容裁决单列。
- macOS ARM64 / Rust 1.95.0，默认 18 项及 Inertia／Sanctum 组合 21 项通过，包含动态规则及现有旧输入脱敏回归。实际 Artisan 编译运行三语教程 3 项，真实主二进制 GET／HEAD /up、JSON 404 及 SIGINT 退出 0。Rust 1.100.0 全工作区严格 Clippy、根格式、站点、三个目标锚点及 12 项浏览器检查通过。已清理临时教程和文档构建产物，保留可复用编译缓存与 `target/tmp/lr02-custom-decoders/` 下的日志。Linux／Windows 复验归发布阶段。

## 类型化字段的局部预验证

- 固定 Rust v0.1.3 未定义 Precognition。选字段和成功短路对照固定 PHP 13.40.0 的 `CanBePrecognitive` 与 `FormRequest`，沿用已经验收的选择器。类型化入口在选定字段上复用 JSON／表单解码探查，新增对只有类型约束或自定义解码器的字段的诊断。选择器使用声明名称，错误与上传路径使用提交名称。局部请求不构造完整结构，不执行动态输入钩子或处理器。
- 本机真实 TCP 覆盖 JSON 与表单、嵌套别名、集合通配符、三个并列错误、无关解码器未执行、空选择、成功的空 204 与响应头。默认组合 28 项通过，其中 MySQL 验收夹具使用 8.4.13。固定 JavaScript 帮助包 2.0.0 的真实 Chrome 测试单独通过；覆盖 204／422、正常提交及客户端文件选择。Inertia／Sanctum 可选组合 22 项通过。
- macOS ARM64 / Rust 1.95.0 的实际 Artisan 从三语页面提取并运行 3 个消费者，检查别名 422、局部 204 和正常提交。真实主二进制 GET／HEAD /up、JSON 404 和 SIGINT 退出 0。根格式、Rust 1.100.0 全工作区严格 Clippy、三语站点三个锚点及 12 项浏览器检查通过。首次默认运行缺 MySQL 夹具和教程断言参数的记录保留，均以最终通过日志为准。已回收隔离文档、浏览器依赖和临时教程，保留可复用编译缓存及 `target/tmp/lr02-precognitive-decode/` 验收证据。

## 解码失败时的声明规则与旧输入脱敏

- 复核固定 Rust 源码 `7837d40d8508957fd0e48a25d0087c851095fcc9` 的 `crates/http/src/validation/request.rs` 及 `mod.rs`。上游在成功恢复临时值时仍调用动态规则收集密码路径，忽略该次调用的规则和错误。上条记录把测试名称理解成从不调用动态规则，实际测试约束是临时值生成的规则不能决定失败结果。本批保留上游同款脱敏语义，未移除旧输入保护。
- 有类型错误的字段只执行诊断用类型／格式规则。缺字段或显式 null 时仍执行隐式规则。失败字段的条件引用使用原输入，其他字段继续执行声明规则。已统一 Precognition 的具体属性选择及其字面点号行为。恢复成功时的完整类型化兄弟字段投影、嵌套集合和无法恢复的输入仍留作独立核对。
- 真实 TCP 复验两个同名规则分别在失败字段跳过、在成功字段执行，核对缺字段的必填提示、别名、字面点号及正常解码后执行业务规则。既有密码回归覆盖实际 Web 会话、旧输入与确认字段，以及动态钩子失败在解码成功和失败时的不同结果。
- macOS ARM64 / Rust 1.95.0，默认和 Inertia／Sanctum 组合各 23 项通过。实际 Artisan 三语教程覆盖同请求的规则与解码错误，真实主二进制 HTTP GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 严格 Clippy、三语站点与三个锚点、12 项浏览器检查通过。回收临时文档与教程，保留构建缓存和 `target/tmp/lr02-decode-rule-phases/` 下的验收证据。

## 解码不完整时的兄弟字段投影

- 对照固定 Rust v0.1.3 的 `Request::validate` 和 `validate_decoded`，重用现有反序列化和字段投影。在一个字段无法解码、但能够恢复临时结构时，成功解码字段仍可带着自身转换参与声明规则。按 Serde 名称及别名定位真实提交路径，过滤恢复中替换过的字段。无效父对象只报告其形状错误；保留原始值用于类型诊断。
- 带错误的序列保留原始顺序和值，因为集合可能去重或重排。无法恢复结构、路径无明确定义、手写类型未提供投影以及投影无法生成时维持原始数据。临时值只用于上游已有的动态密码路径识别与识别可投影字段，本批未替换完整输入树。
- 实际 TCP 覆盖 JSON、表单、嵌套别名、成功字段大小写转换、错误字段导致的条件提示、父对象不生成虚假子错误、无序集合不使用替代值，以及普通解码成功路径。现有类型化验证、条件、旧输入和动态密码回归复验通过。
- macOS ARM64 / Rust 1.95.0，默认及 Inertia／Sanctum 组合各 24 项通过，真实 Artisan 运行从三语文档提取的 3 个消费者。主二进制 GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 严格 Clippy、三语站点与三个锚点、12 项浏览器检查通过。回收临时文档和教程，保留可复用编译缓存以及 `target/tmp/lr02-partial-projection/` 下的验收证据。

## 有序列表的部分解码 {#ordered-list-partial-decoding}

2026-12-27 从 `827f4714f` 接续。固定 Laravel Rust 的列表验证沿提交索引递归检查已解码值和原始输入。真实 HTTP 基线在第二项数量无法解码时只返回该类型错误，遗漏第一项按已解码状态应触发的必填错误。OpenRust 复用原来的有界恢复过程，标准 `Vec` 的部分投影在成员数量一致时按原索引合并，失败字段仍用原提交值。集合自定义解码器和去重集合保留原输入的顺序与值。 [固定 Laravel Rust 的列表递归](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/mod.rs#L2001-L2091)

Windows x64、Rust 1.99.0，经守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-framework --test typed_conditional_rules --test typed_nested_validation --test validation_json_projection --test typed_input_transforms --test validation_password_input`，23 项通过。真实 HTTP 验证 JSON 的相邻成员、稀疏表单原数字键、Serde 别名和转换、原始类型错误、去重或自定义重排时的错误隔离，以及合法输入进入处理器。既有类型化条件、确认字段、SQLite JSON 投影和密码旧输入保护同步复验。框架库、五个测试目标及路由宏库严格 Clippy、修改文件格式、三语正文与差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/validation-ordered-recovery-{baseline,focused,final}.log`。

## 部分解码时的条件默认值 {#recovered-conditional-defaults}

2026-12-27 从 `de9138bc9` 接续。固定 Laravel Rust 的条件取值优先读取未解码失败的字段，并独立检查输入存在性。原生 HTTP 基线中，同一请求有字段解码失败时，未受影响字段的 Serde 默认值被从条件数据中丢弃，导致 `prohibited_if` 漏报。OpenRust 继续只将默认值提供给已解码值的比较条件，并按失败字段路径排除恢复用的占位值。正文的 `required_if` 仍检查依赖字段是否已提交。 [固定条件取值和字段存在性](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/mod.rs#L755-L795) · [固定存在性规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/presence.rs#L21-L46)

Windows x64、Rust 1.99.0，经守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-framework --test typed_conditional_rules --test typed_query --test typed_nested_validation --test validation_json_projection --test typed_input_transforms --test validation_password_input`，25 项通过。同一库和六个测试目标的严格 Clippy 通过。真实 HTTP 覆盖 JSON、稀疏表单和查询，保留显式 `null`、Serde 别名与失败路径，确认恢复占位值不会触发比较。日志为 `target/tmp/artisan-db-sqlsrv/validation-recovered-defaults-comparison-baseline.log` 和 `target/tmp/artisan-db-sqlsrv/validation-recovered-defaults-verified.log`。

## 部分解码时的类型化映射键 {#recovered-typed-map-keys}

2026-12-27 从 `03be19652` 接续。固定 Laravel Rust 通过解码后的键定位映射条目，并保留原始提交键用于诊断。真实 HTTP 基线中，IPv6 地址采用展开写法且相邻条目有类型错误时，投影使用规范键，输入仍用提交键，导致 `required_if` 漏报。OpenRust 在成功恢复部分结构后按类型化键对齐 JSON、表单和查询数据，并将错误路径映射回实际提交键。 [固定映射投影](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/validation/decoded.rs#L1515-L1548)

Windows x64、Rust 1.99.0，经守卫运行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-framework --test typed_conditional_rules --test typed_query --test typed_nested_validation --test validation_json_projection --test validation_password_input`，20 项通过并通过同范围严格 Clippy。真实 HTTP 验证 JSON、表单和查询的条件错误、展开写法的错误键、恢复占位排除及等价键冲突。日志为 `target/tmp/artisan-db-sqlsrv/validation-recovered-typed-map-{baseline,regressions}.log`。

同一源码的 `typed_map_keys` 与 `typed_input_transforms` 共 10 项通过，包含自定义键、时间戳等价键、诊断预算和确认字段转换。两个目标的严格 Clippy、改动格式、三语正文及差异检查通过。补充日志为 `target/tmp/artisan-db-sqlsrv/validation-recovered-typed-map-neighbors.log`。

## 自定义字段规则读取实际请求

- 对照固定 Rust v0.1.3 `crates/http/src/validation/mod.rs` 的 `Field::request(rule)`。把当前请求的只读借用沿用已有验证上下文传入原生字段规则。独立验证没有请求时，按上游返回规则执行错误，保留规则名称。
- Axum 正文类型可发送但不可共享。仅在框架 Request 内包装正文所有权，共享借用读取元数据。正文仍通过独占引用或转移所有权读取，封装不执行锁获取，不复制流、不合成请求，也不改变公开正文类型。
- 实际 TCP 覆盖类型化 `Valid<T>` 和程序化 `request.validate(rules)` 的同一请求头读取，正例 200、反例 422。独立输入验证复验执行错误。复验 Axum 部件和正文、multipart、并发请求门面、带会话的按值请求及正文和字段大小限制。本批核定正文请求上下文，类型化查询的只读上下文单列。
- macOS ARM64 / Rust 1.95.0，默认 SQLite 相关回归 20 项，通过 MySQL 8.4.13 的 Inertia／Sanctum 组合 37 项、PostgreSQL 18.7 的定向 2 项。实际 Artisan 运行三个文档消费者；真实主二进制 HTTP GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 严格 Clippy、三语站点三个锚点和 12 项浏览器检查通过。首轮发现 Axum 流类型不能直接共享及按值初始化漏接，证据保留。已回收临时文档、教程和容器，保留 `target/tmp/lr02-field-request/` 证据及可复用缓存。

## 类型化查询验证读取实际请求

- 固定 Rust v0.1.3 的类型化 query 让验证字段读取同一请求。原生 `Query<T>` 请求依赖、请求实例和 Facade 统一走同一查询解析与声明验证，访问到真实只读请求。仅接受 Axum Parts 的独立适配仍沿用独立验证。正文验证独占访问会话和正文的路径继续复用。
- `Request::query_as()` 的 Future 现在持有请求借用，直接调用需在释放请求前 await。通过 Facade 验证时，规则从 `Field::request` 读取上下文。旧的独立验证、数据读取优先级、可选回退与 HTTP 状态保持。
- 实际 TCP 在三个 OpenRust 入口逐一覆盖请求头与查询参数一致时 200、不一致时 400。另外复验带类型化正文的处理器与必填字段，直接 Axum 抽取覆盖常规查询、400 和需要应用请求的规则在缺上下文时的执行错误。共用验证器的正文和旧输入脱敏回归通过。
- macOS ARM64 / Rust 1.95.0，默认 10 项，Inertia／Sanctum 组合 27 项通过；实际 Artisan 从三语文档提取并跑通 3 项。真实主二进制 GET／HEAD /up、JSON 404 和 SIGINT 退出 0。全仓格式、Rust 1.100.0 全工作区严格 Clippy、三语站点、三个锚点和 12 项浏览器检查通过。首轮组合触及 32 GB 停线，守卫释放 29,495,001,088 字节，独立重跑通过。教程夹具首轮遇到容器 get 与 HTTP get 同名，按公开测试 trait 显式调用后通过。回收临时文档和教程，保留 `target/tmp/lr02-query-request/` 证据与可用缓存。

## 查询解码错误与字段规则共同报告

- 对照固定 Rust v0.1.3 `Request::query` 的反序列化、规则执行及可选回退。查询使用已有字段探查、恢复投影和声明诊断。可选字段失败时先移除该提交值，由既定默认值接管。严格字段失败时仍验证其他字段，已解码同级字段按投影提供给规则。解码失败与规则错误合并，沿用查询的 400 响应。
- 实际 TCP 覆盖不同字段同时发生类型错误与规则错误、别名、可选字段解码和数值规则失败的回退。原生抽取器、请求实例和 Facade 三个入口都在同一失败请求中读取真实请求头并报告另一个字段的解码错误。再次验证请求正文不替代查询参数、独立 Axum 的查询及正文输入和脱敏回归。
- macOS ARM64 / Rust 1.95.0，默认 19 项、Inertia／Sanctum 组合 38 项通过。实际 Artisan 直接运行三语查询教程 3 项并断言错误字段及回退结果。真实主二进制 GET／HEAD /up、JSON 404 及 SIGINT 退出 0。全仓格式、Rust 1.100.0 全工作区严格 Clippy、三语站点及三个锚点、12 项浏览器检查通过。回收临时文档与教程，保留可用构建缓存和 `target/tmp/lr02-query-decode/` 下的证据。

## 类型化结构体的条件比较

- 对照固定 Rust v0.1.3 `Decoded::matches_condition` 的结构体分支。字段导航复用已有宏。结构体逐声明字段按序列化名称和类型比较，比较对象省略的字段按 null 处理。只在预期对象出现的未知键不参与比较。现有引用字符串、程序化原始对象和映射继续按完整对象比较。
- 真实 TCP 的 JSON、表单覆盖列表内的结构体、Serde 别名及字面点号、等价时区、f32 舍入、经自定义解码得到的有序数值列表、可选字段缺失，与非 null 字段和逆序列表不等的反例。已验证同一请求的字符串字段路径不进入结构体比较。兼容扩展 `serde(flatten)` 保留原始比较。缺失字段的非空解码默认值与更复杂的输入投影继续核对。
- macOS ARM64 / Rust 1.95.0 默认 20 项，Inertia／Sanctum 组合 26 项。实际 Artisan 运行三语教程 3 项，主二进制 GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 全工作区严格 Clippy、三语站点三个锚点与 12 项浏览器检查通过。临时文档与教程回收，保留构建缓存及 `target/tmp/lr02-struct-conditions/` 验收证据。
- 派生 `database::Json` 的请求字段以已解码值的 Serde JSON 表示参与条件比较。该派生与数据库查询模板共用，验收见 [LR-03 JSON 请求条件投影](../02-02/README.md#lr-03-json-请求条件投影)。

## 类型化条件读取解码默认值

- 对照固定 Rust v0.1.3 的 `Field::other_decoded`、查询模式下的 `other_is_present` 和结构体条件。完整解码后，在现有投影元数据中记录未提交的非空字段。只在带类型信息的条件比较时读取这些值。提交路径及原始输入未加入默认值，正文 `required_if` 仍按提交判断依赖存在，类型化查询允许解码默认值参与。部分解码的恢复值不会生成该元数据。
- 真实 TCP JSON 与表单覆盖列表内结构体的省略默认值、Serde 别名和显式非默认值。正文省略依赖时不触发 `required_if`，但解码默认值可以满足 `required_unless`。类型化查询省略或提交无效可选值后回退，其他字段的禁止条件按回退值生效。显式有效的其他值保持 200。原始字段路径和程序化原始比较保持。
- macOS ARM64 / Rust 1.95.0 默认 20 项，Inertia／Sanctum 组合 26 项，实际 Artisan 运行三语默认值教程 3 项。主二进制 GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 严格 Clippy、三语站点三个锚点和 12 项浏览器检查通过。首轮编译发现子树投影元数据的初始化未覆盖默认值，已接通并重跑。验收证据在 `target/tmp/lr02-condition-defaults/`。

## Serde 分属性声明的输入与输出名称

- 固定 Rust v0.1.3 的验证宏会遍历 Serde 属性，分别读取反序列化方向。修复本地字段名和类型大小写解析遇到仅有序列化方向时停止的问题。分开书写 `rename`、`rename_all` 时，正文、查询默认回退和验证规则现在使用反序列化名称，响应仍由 Serde 使用序列化名称。未改现有 JSON 和表单处理方式。
- 真实 TCP 覆盖声明顺序为输出在前的情况、JSON 输入的字面点号和错误键、输出名称被当作错误输入、URL 编码表单使用显式别名、查询默认值和 JSON 输出名称。首轮表单字面点号探测显示本仓沿用 PHP 顶层名称正规化，固定 Rust 保留其字面名称。此差异涉及值覆盖、重复键和既有表单消费者，单列至 HTTP 请求解析对齐范围。
- macOS ARM64 / Rust 1.95.0，默认 23 项，Inertia／Sanctum 组合 31 项。实际 Artisan 从三语文档提取并验证 3 项，覆盖不同输入和输出键及两个准确错误字段。真实主二进制 GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、全工作区严格 Clippy、三语站点三个锚点和 12 项浏览器检查通过。回收临时文档和教程，保留 `target/tmp/lr02-serde-input-names/` 验收证据。

## 自定义规则读取数组、对象和上传项

- 对照固定 Rust v0.1.3 的 `Field.input` 与 HTTP `InputValue` 的标量和容器访问。复用验证 Data 的 JSON 树和已关联上传对象。原有借用值继续支持轻量复制；新增形状和数值检查及 JSON 容器视图。在 `RuleInput` 上按路径借用元素并解析已有文件引用，避免构造第二棵输入树。文件引用和索引都沿用现有规范路径。
- 实际 multipart TCP 验证两个按序文件、由包含字面点号的对象键读取第三个文件、按路径和迭代访问获得同一文件引用、元数据数字与布尔、根字段和数组长度，错误布局返回 422。回归既有规则上下文、查询／正文限制和解码。原始提交字段和类型化投影在规则视图中的完整区分仍单列。
- macOS ARM64 / Rust 1.95.0 默认 SQLite 27 项，MySQL 8.4.13 的 Inertia／Sanctum 组合 27 项，PostgreSQL 18.7 两项。通过实际 Artisan 执行三语文档的 multipart 示例 3 项。主二进制 GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 严格 Clippy、三语站点三个锚点及 12 项浏览器检查通过。回收临时容器、文档产物和教程，验收证据在 `target/tmp/lr02-rule-input-view/`。

## 自定义规则读取已提交的别名路径

- 对照固定 Rust v0.1.3 `Field::get` 和 `other_label` 对提交名称的解析。复用现有 Data 别名映射。规则读取字段、数组、对象和标签时均能解析实际使用的别名和声明名。单个字段及根对象仍使用原有投影视图，完整原始输入视图单列。
- 真实 JSON 与 multipart TCP 覆盖同一列表项内从别名读取兄弟字段及其标签、跨层别名、布尔／数字／字符串视图，以及含字面点号的上传键。声明路径和提交路径读取同一个上传对象，失败使用实际提交的字段名。
- macOS ARM64 / Rust 1.95.0 默认 SQLite 27 项，MySQL 8.4.13 的 Inertia／Sanctum 组合 27 项，PostgreSQL 18.7 定向 2 项。实际 Artisan 运行 3 个三语别名上传消费者。主二进制 GET／HEAD /up、JSON 404、SIGINT 退出 0。全仓格式、Rust 1.100.0 严格 Clippy、站点三个锚点与 12 项浏览器检查通过。回收相应容器、教程及文档构建产物，验收证据在 `target/tmp/lr02-rule-input-aliases/`。

## 自定义规则读取类型转换前的提交值

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`crates/http/src/validation/mod.rs` 的 `Field::value`、`Field::input`，以及 `http/input.rs` 的上传值。应用可用 `field.submitted_value()` 读取当前字段原值，或 `field.input.submitted()` 读取完整解析输入。原始视图以提交键访问并保留上传文件句柄；正文经过既有中间件及输入准备。已有 `field.value`、`field.get` 和 `field.input` 的默认投影供现有消费者继续使用。原始快照共享不可变输入值及上传句柄，别名、点路径和分支定位复用现有实现。未调整 HTTP 解析和线上的数据格式。
- macOS ARM64／Rust 1.95.0。真实 TCP 验证 multipart 文件与原始文本、带字面点号的 JSON 别名，以及大小写转换前后视图。默认 34 项通过，含 Decimal、类型化查询、AnyOf 和正文上限。MySQL 8.4.13 的 Inertia／Sanctum 组合 27 项和 PostgreSQL 的原生规则消费者 2 项通过。实际 Artisan 运行三语上传示例，验证成功和错误路径。真实制品通过 HTTP 探活、JSON 404 和 SIGINT；三语构建、章节锚点和 12 项浏览器检查通过。最低工具链格式检查及 stable 工作区全目标严格 Clippy 通过。
- 第一轮编译发现 `Request::parse` 亦使用 Decimal，复用同一入口后重验。其后磁盘守卫以 75 停止一轮并释放 28,034,428,928 字节，该轮未计入通过。原始证据见 `target/tmp/lr02-submitted-rule-input/`。

## 类型化 JSON 正文的多字段解码错误

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `crates/http/src/http/json.rs`、`crates/http/src/validation/typed.rs` 和 `tests/http.rs`。`Json<T>`、请求实例和门面的 `json_as<T>()` 共用原正文解析和异常渲染。第一次解码失败后复用既有有界恢复过程，记录可定位的后续失败字段；恢复出的占位值无法进入处理器。工作量受原有 256 次及 32 MiB 重读估算上限约束。无法定位独立字段或无法恢复结构时保留已定位的错误。保持正常解码只有一次，正文大小、媒体类型、语法错误和响应格式继续沿用原路径。
- macOS ARM64／Rust 1.95.0。父提交的真实 TCP 和 Axum 消费者均复现只返回第一项。修复后同一 422 覆盖变形、缺失及多个数组成员；默认 36 项、MySQL 8.4.13 环境 Inertia／Sanctum 组合 24 项、PostgreSQL 环境的 JSON 回归 2 项通过。实际 Artisan 运行三语请求文档示例，覆盖抽取器、请求实例及门面的正常响应和多个错误，3 项通过。实际二进制 GET／HEAD 探活、API JSON 404 和 SIGINT 退出 0。范围内格式、工作区全目标严格 Clippy、三语站点、三处正文锚点和 12 项浏览器检查通过。原始证据在 `target/tmp/lr02-json-decode-errors/`；本站构建产物已清理。

## 类型化查询的密码字段遮蔽

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`crates/http/src/validation/request.rs` 的 `Request::query` 及 `http/request.rs` 的 `hide_passwords`。查询的密码类型及声明规则共用既有字段与确认字段识别、诊断遮蔽和会话旧输入移除。一次请求的借用参数、按值参数和内核共享惰性凭据状态。独立传输副本取得状态快照，后续请求各自持有状态。验证使用原值；遮蔽范围是诊断输入和会话旧输入，传输 URI 属于不同契约。
- macOS ARM64／Rust 1.95.0。父提交的真实 TCP 请求复现诊断载荷暴露嵌套查询凭据。修复后核对借用和拥有请求、400 分支、嵌套别名、确认字段、密码规则、普通字段及不同请求隔离。HTTP 会话回访确认手动闪存只保留普通查询字段。默认 33 项、MySQL 8.4.13 环境 Inertia／Sanctum 组合 25 项、PostgreSQL 18.7 环境观察回归 9 项通过。三语教程用实际 Artisan 运行 3 项，首轮夹具的 `get` 调到容器接口，显式使用 HTTP 测试 trait 后复验通过。实际二进制 GET／HEAD 探活、JSON 404、SIGINT 退出 0；范围格式、工作区全目标严格 Clippy、三语站点正文和 12 项浏览器检查通过。证据见 `target/tmp/lr02-query-secrets/`。

## 独立 Axum 查询规则的请求上下文

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`crates/http/src/validation/query.rs` 的 `FromRequestParts`。独立 Axum 抽取器用当前 HTTP 部件构造无正文请求，复用同一个 `query_as` 验证入口。规则能读取请求头、URI、扩展。用守卫在正常返回、拒绝和取消时归还部件，后置抽取器继续取得原正文。服务及会话由承载的应用负责装配。
- macOS ARM64／Rust 1.95.0。父提交的独立 Axum 请求规则失败为 500。修复使匹配请求头的请求返回 200，规则拒绝返回 400。真实 TCP 验证在同一处理器继续读取正文，直接抽取还核对扩展、请求头及取消后的原 URI。默认 29 项、MySQL 8.4.13 环境 Inertia／Sanctum 组合 21 项及 PostgreSQL 18.7 环境查询回归 2 项通过。实际 Artisan 执行三语查询和规则请求示例 6 项。实际制品 GET／HEAD 探活、JSON 404、SIGINT、格式、工作区严格 Clippy、六处章节锚点及 12 项浏览器检查通过。
- 首次专项夹具发现生成方法遇到字段开头下划线时违反命名检查，单列核对宏。本单元先用普通字段复现请求上下文问题。首轮组合留下已废弃的 trait 导入，并触发磁盘停止。移除导入，守卫清理后从冷缓存复验。证据见 `target/tmp/lr02-axum-query-context/`。

## 前导下划线字段的类型化导航和默认值

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `tests/validation_messages.rs` 中 `_account_type` 与别名条件用法，以及 `macros/validation/src/validation/mod.rs` 的查询表达式默认值。为验证字段导航及查询默认值生成合法的内部方法名，保留开头下划线数量以区分同一结构体中的 `status`、`_status`、`__status`。字段的 Rust 声明、Serde 字段名和查询参数按原名解析。
- macOS ARM64／Rust 1.95.0。父版本用实际消费者复现四处生成方法触发严格命名错误。修复后真实 TCP 验证别名只触发正确字段的条件、同名词干分离、显式查询值及无效查询值的表达式默认回退。默认 18 项，MySQL 8.4.13 环境 Inertia／Sanctum 组合 13 项，PostgreSQL 18.7 环境查询回归 2 项通过。三语字段规则示例以实际 Artisan 验证有效和失败请求，共 3 项。实际二进制 GET／HEAD 探活、JSON 404 和 SIGINT，格式、工作区全目标严格 Clippy、三语站点、6 处正文锚点及 12 项浏览器检查通过。证据见 `target/tmp/lr02-field-identifier/`。

## 严格查询拒绝未知空参数

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`tests/validation.rs` 的 `query_with_serde_default_and_deny_unknown_fields_rejects_unknown_params` 与类型化查询的默认值判定。查询宏使用 Serde 的已声明输入名和别名，严格结构先保留未知空参数，由 Serde 给出对应字段错误。已知空参数继续回退到声明的默认值或缺失状态。
- macOS ARM64／Rust 1.95.0。父提交在真实 TCP 上接受了未知的 `extra=` 并返回 200。修复后未知的非空、空串和空白参数均返回带 `extra` 键的 400。已知名字、别名及空值回退通过。默认 27 项和 MySQL 8.4.13 环境 Inertia／Sanctum 组合 16 项通过。三语查询示例经实际 Artisan 3 项通过。实际制品 GET／HEAD 探活、JSON 404、SIGINT 退出 0，格式、工作区全目标严格 Clippy、三语构建和 12 项浏览器检查通过。证据见 `target/tmp/lr02-strict-query-fields/`。

## 查询参数主名称和别名的成组回退

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`crates/http/src/validation/mod.rs` 的 `strip_failed_lenient` 及 `typed.rs` 的重复字段恢复。Serde 的重复字段错误归到声明字段。类型化查询回退时移除该字段的主名称和全部声明别名，继续在其他参数上验证。仍通过同一个有界重试和 Serde 默认值入口。
- macOS ARM64／Rust 1.95.0。父提交用真实 TCP 复现同时传主名称和别名时返回 `body` 400。修复后两种提交顺序及无效主名称与有效别名组合均使用默认值，其他参数保持独立。默认 26 项和 MySQL 8.4.13 环境 Inertia／Sanctum 组合 15 项通过。三语查询示例经实际 Artisan 3 项通过。实际制品 GET／HEAD 探活、API 404、SIGINT 退出 0，格式、工作区全目标严格 Clippy、三语站点及 12 项浏览器检查通过。证据见 `target/tmp/lr02-query-alias-fallback/`。
## 类型化输入拒绝未知字段

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）`validation/typed.rs` 的 `Kind::Unknown` 与解码回读测试。基线的同名 Serde 声明已经能拒绝查询中的未知空参数，但在 TCP 和原生 Axum 消费者均复现通用类型文案。现在按提交字段名渲染 `validation.prohibited`；`Valid<T>` 与 `Query<T>` 经应用验证器的字段名和翻译分派，其他解码入口使用同一消息键。
- 保留 Serde 路径收集与已有回读上限。只在诊断副本中丢弃未知键，继续收集同次多个未知键和其他声明字段的失败。实际处理器仍要求原始输入成功解码。JSON、表单、嵌套数组及空查询参数通过实际消费者；原生 Axum `Json<T>` 仍报告 422，严格查询仍返回 400，声明允许回退的坏参数仍按字段回退。普通解码失败的动态规则仍只提取密码路径。Serde 未知枚举成员及自定义解码类型继续按对应类型契约检查。
- macOS ARM64、Rust 1.95.0 默认组合 21 项、`inertia,sanctum` 组合 18 项通过。实际 Artisan 编译运行提取自三语教程的 3 项请求用例均通过。全工作区格式、严格 Clippy、三语站点、三个教程锚点及 12 项浏览器检查通过。最终默认组首次触及 32 GB 停线，构建守卫保留锁后释放 22,507,606,016 字节，冷恢复后的完整成功记录计入验收。隔离教程测试和文档产物已清理，保留证据 `target/tmp/lr02-unknown-field-errors/`。
## 未知枚举名称与缺少必填字段的解码消息

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `typed.rs`。原生 Serde 枚举无法识别成员名称时使用标准选择错误，复用已有 `validation.enum` 词条，保持固定上游 `selected` 对应的显示语义。缺失字段使用 `validation.required`。通过应用验证器时使用现有字段标签和翻译，独立解码入口使用当前语言或规则的默认译文。定制类型提示优先，普通类型错误和独立上传项规则维持原路径。错误不转写 Serde 原始内容或枚举的候选列表。
- 旧快照在实际 HTTP 及 Axum `Json<T>` 中复现两个错误文案偏差。最终 macOS ARM64、Rust 1.95.0 默认 23 项、`inertia,sanctum` 13 项通过。真实 JSON、表单、嵌套字段、未知输入、上传、认证和条件规则回归通过。三语教程经实际 Artisan 运行 3 项，覆盖正确枚举绑定、未知枚举名称和缺失字段。
- 格式、全工作区严格 Clippy、三语站点、三个锚点及 12 项浏览器检查通过。最终默认组首次触及磁盘停线，守卫持锁清理 20,947,161,088 字节，恢复后的完整成功记录计入验收。临时教程和文档产物已回收。记录在 `target/tmp/lr02-enum-decode-errors/`。
## 超出浮点范围的类型化 JSON Decimal

- 对照固定 Laravel Rust v0.1.3（`7837d40d8508957fd0e48a25d0087c851095fcc9`）的 `numeric::Decimal`、类型化数字读取及范围规则。基线实际 TCP 中，`1e400` 在输入类型识别前返回 400。新实现仅在常规 JSON 解码失败时，用 Serde 校验整个 JSON 语法，再复用现有数字字面量路径遍历。声明为 Decimal 的越界数以原文投影，保留别名、嵌套数组与字面点号键。其他类型由原 JSON 解析器判定。未全局启用 arbitrary_precision，正常数字及 Decimal 字符串序列化机制保持。
- 已实际 HTTP 验收 `Valid<T>` 和借用 Request 的 `parse`，包含 `1e400`、`1.250e-400`、`1.25e1000`、小数尾零和嵌套别名。超出 Decimal 指数界限为字段 422，非 Decimal 字段飞出范围和无效 JSON 仍返回 400。通用 Json 抽取器、按值 Request 的预读和数据库写入分别由相应契约继续核对。 [固定 Decimal 源码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/numeric.rs)
- macOS ARM64、Rust 1.95.0 默认 24 项、`inertia,sanctum` 16 项、实际 Artisan 三语示例 3 项通过。格式、全工作区严格 Clippy、三语站点、3 个锚点、12 项浏览器检查通过。Clippy 首次触线，守卫持锁回收 19,841,110,016 字节，恢复后完整通过。已回收临时教程和站点产物，证据保留在 `target/tmp/lr02-wide-decimal-input/`。

### 通用 Json 与直接 json_as 的精确十进制

对照固定 Laravel Rust `7837d40d8` 的 `crates/http/src/http/request.rs` 原始 JSON 解码及 `crates/core/src/numeric.rs` 的 Decimal。固定版使用 serde_json 的全局任意精度特性。本轮利用既有 RawValue 支持在 Decimal 解码时读取原始合法数字，并将精确字面量恢复限定在通用 JSON 请求解码。标准 Value 和应用改写输入的表示维持原样。只有未被显式修改且仍匹配原数值的字段使用原文。对象重复键以最后一项为准，真正提交的字符串仍按字符串解码。对于普通 f64 超范围和非法 JSON 继续返回 400；Decimal 自身超出允许指数时返回对应字段的 422。已编译的表单输入转换与类型化验证原逻辑继续使用。

基线真实 HTTP 将 `9007199254740993.250` 舍入成 `9007199254740994`。修复后，无需要求 DTO 实现额外验证 Trait，`Json<T>`、`Request::json_as` 和原生 Axum 抽取器都能接收精确有限值和 `1.25e400`。实测保留标签规范化、明确合并覆盖、重复键和字段路径。保留 JSON 正文对象中普通的 serde 私有标记键，避免将带转义标记的客户端对象解释成 Decimal；编码前的实测反例会把该对象解释为 `123`，修复后返回 422。本批证据限定在原生 HTTP 读取与 Decimal 解码，数据库写入精度和外部自定义 Serde 实现继续按所属契约核对。

macOS ARM64、Rust 1.95 默认 57 项、inertia＋sanctum 49 项、Request 门面回归 17 项、实际 Artisan 三语通用 Json 教程 3 项通过。严格 Clippy、全工作区格式、三语站点构建、12 项浏览器检查和三语锚点均通过。构建守卫 2 次触及磁盘停线，清理后重跑，通过数只计最终退出 0 的运行。证据见 `target/tmp/lr02-generic-json-decimal/`。

### 已缓冲正文的原生 JSON 读取

固定 Laravel Rust `7837d40d8` 的 `Request::json<T>(&self)` 从已缓冲的原始正文解码对象、数组及标量。请求级输入转换作用于根对象，保留根数组和标量的原值。按值接收请求的处理器可直接调用，借用请求的中间件应先读取输入。正文缺失或语法无效以及 multipart 返回 400，正文未读返回 500，目标类型解码失败返回带字段路径的 422。实例上的旧动态读取迁到 `json_field`，兼容门面 `RequestFacade::json(key)` 委托此入口。新方法沿用通用 JSON 解码器的 `DeserializeOwned` 契约和精确 Decimal。固定版 `FromInput` 的类型声明转换与密码字段登记仍属待核对项。 [固定版请求解码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/request.rs)

基于 `98ac36103654879651d0b5ca14202a60d1a4689d` 的候选快照在 WSL2 Linux x86_64、Rust 1.95.0 上用 `cargo test --locked --offline -p openrust-framework --test typed_json --test request_input --no-fail-fast -j 1` 通过 47 项。实际 Artisan 启动的 TCP 路由覆盖按值请求、借用请求预读、根数组、标量、输入替换后的原始正文、精确 Decimal、无效及空正文、multipart、未预读时的 500 和含逐项路径的 422。格式与三语站点构建通过，Chrome 在 `/` 及 `/docs/` 实际访问 6 个页面并确认公开方法。日志见 `target/tmp/rel-v01-wsl/lr02-buffered-json/`。

Pulse 消费者通过 `cargo test --locked --offline -p openrust-framework -p openrust-pulse --test provider request_recorders_attribute_named_livewire_updates_to_the_decoded_page -j 1`。实际 Artisan 迁移和应用 HTTP 请求验证动态读取后的 Livewire 路径归因及 SQLite 持久化。WSL 构建卷首次空间不足，持 Cargo 锁回收已完成批次的构建产物后重试通过。

框架与 Pulse 的库和三组测试完成定向 Clippy，告警均来自候选基线的未改动文件。全工作区严格 Clippy 停在路由宏 `once.rs` 的既有告警，定向严格 Clippy 停在框架的 11 条既有告警。macOS 实测和最终发布组合留待平台验收。

#### FromInput 和 DTO 诊断

同步 JSON 方法使用 `FromInput`，支持有输入形状信息的标量、派生 DTO 和标准容器。DTO 声明的转换由现有输入派生在解码时执行。提交密码的字段、Serde 别名和直接确认字段在解码前登记，根数组可沿容器索引定位字段。仅有 Serde 的 DTO 可改用 `json_as` 或 `Json<T>`。依赖旧 `FromInput` 隐含 `Validate` 的通用 `parse` 调用可显式添加 `DeserializeOwned + Validate`。`QueryInput` 继续要求结构化验证约束。通过自定义 Serde 访问器动态发现密码、上游祖先确认路径和输入解码时密码字节限制仍待核对。

基于 `ce2315681aa79f661f60b85d30d5242a216d78c7` 的候选快照，在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test typed_json -j 1` 和 `cargo test --locked --offline -p openrust-framework --test typed_query --test typed_input_transforms --test request_facade_full --no-fail-fast -j 1`，共通过 26 项。实际 Artisan 启动的 TCP 路由验证根数组的嵌套 DTO、转换、密码别名和确认字段，以及另一个字段解码失败时返回 422 且诊断仍遮蔽密码。格式、三语站点和两个挂载路径共 6 项页面访问通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-dto/`。

框架、路由宏及上述四组测试的定向 Clippy 完成，告警均在候选基线的未改动文件。全仓严格 Clippy 和平台验收仍开放。

#### 已知密码类型的字节限制与容器确认

固定版在同步 `Request::json` 解码时限制 `Password` 为 72 个 UTF-8 字节，并对根对象下嵌套容器的确认键展开密码诊断路径。同步读取复用现有密码规则的字节校验和错误文案，报告实际提交的键及索引。字节错误与同一正文其他解码错误合并。确认容器能定位对应字段时，只遮蔽该字段，无法定位时遮蔽整个确认值。此次以已知 `Password` 类型的路径为依据，自定义 Serde 访问器的动态发现仍待核对。 [固定版密码解码](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/validation/typed.rs)

基于 `f473eaf06` 的候选快照在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test typed_json --test typed_credentials --no-fail-fast -j 1`，通过 3 项。经实际 Artisan 启动的 TCP 应用验收 72 和 74 字节的多字节值、根标量、数组密码别名与其他字段同时失败，以及同结构与异结构确认值的脱敏。保留正常请求正文的 128 字节测试上限，首次超限的确认夹具缩短后复验通过。三语站点与两个挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-password-limit/`。

全工作区格式检查与框架库和两组测试的定向 Clippy 完成，告警来自本批未修改的文件。

### 集合键规则与确认诊断

同批按固定版 `validation/responses.rs` 补充 View::with_errors 和 Redirect::with_errors 借用入口，待覆盖默认与具名表单、请求上下文和会话覆盖顺序。

对照 `validation/invalid_input.rs::page_form` 和 `http/request.rs::publish_form_input`，在请求元数据中仅同步已解析表单名，按请求属性身份隔离。查询、表单、JSON、输入改写和验证成功后更新；待验收处理器无请求借用、多个请求交错及显式名称覆盖。

基点 `52f5bc8da`，开发中，未验收。固定框架 `7837d40d8` 的 `validation/rules.rs`、`collections.rs` 使用实际提交键，缺失时回退到解码集合。补充 `Rule::allowed_keys` 和 `Rule::required_keys`，声明宏改用同名入口，定制消息键随之切换；原数组规则保留。JSON 诊断按密码别名匹配确认路径。

集中验收时覆盖宏及手写规则的原始键、空集合、空值、额外键、语言包与定制消息，以及请求诊断在 200、422 和非集合确认值下的遮蔽。先前构建在依赖编译期间中止，无通过结论。

### 嵌套密码确认脱敏

基点 `c467917e4`。固定框架 `7837d40d8` 的 `validation/mod.rs` 独立收集确认对象的密码路径，`validation/decoded.rs` 按解码值确认。旧版 `origin/v0.x@6d1a81924` 未找到同名 secret_paths 或 validation_password_input。主对象合并辅助输入之前保留整体确认投影，独立遍历确认对象的别名且不重复校验长度。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP JSON 和表单覆盖异名密码、重复别名和会话旧输入，两个列表均保留 label，不保留密码。

### 嵌套输入自定义解码确认

基点 `252fee55a`。固定框架 `7837d40d8` 的 `validation/decoded.rs::ProjectConfirm` 按字段类型解码并比较投影。旧版 `origin/v0.x@6d1a81924` 未找到同名 typed_input_transforms。派生宏与框架配套更新，嵌套输入使用 NestedInput 投影，未派生 Serialize 的 DTO 不再直接比较原始 JSON。无公开调用签名变动。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 JSON 与表单覆盖 ref 别名、编号自定义解码和 zone 大写转换；等价值 200 返回 42 和 EU，表单不等或无法解码的确认值均 422 定位 entry。

### 列表内集合确认

基点 `9d47a0bc9`。固定框架 `7837d40d8` 的 `validation/decoded.rs` 对 Decoded::List 按顺序比较、对 Set 按成员比较。旧版 `origin/v0.x@6d1a81924` 未找到同名 typed_input_transforms。派生宏与框架配套传递字段类型的比较策略，仅调整确认比较副本，不重排处理器输入。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP JSON 的 Option<Vec<IndexSet<String>>> 大写转换后内层重复与换序返回 200；外层换序或成员不同均为 422，错误定位 groups。未外推至自定义 Serde 容器。

### 集合成员显式确认

基点 `0829dd3a6`。固定框架 `7837d40d8` 的 `validation/mod.rs::confirmation` 定义默认确认键；显式比较沿用本仓 Rule::parse 与 tests/reference/validation-factories.json 的 confirmed:repeat_value 契约。旧版 `origin/v0.x@6d1a81924` 未找到同名 typed_input_transforms。保留已解码字段优先级，集合投影缺失时按原提交位置读取辅助确认字段。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP 同时启用声明式默认确认和动态 confirmed:members.*.repeat，JSON 两个重复项转换后匹配返回 200；稀疏表单只有第二个 repeat 不匹配，422 仅报告 rows.5.token。

### 集合成员确认值

基点 `2baf85145`。固定框架 `7837d40d8` 的 `validation/mod.rs::confirmation` 在对应提交对象读取确认值。旧版 `origin/v0.x@6d1a81924` 未找到同名 typed_input_transforms。原先集合投影遗漏 DTO 未声明的确认值，两条正确输入都返回 422。现集合子字段的默认确认路径读取原始提交对象，不改变显式比较字段及公开签名。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP JSON 的两份正确确认值返回 200，处理器收到去重后的 AB；稀疏表单第二项不匹配，422 只报告 rows.5.token。

### 双层集合投影

基点 `053611335`。固定框架 `7837d40d8` 的 `validation/decoded.rs::project_set` 在实际存储成员上继续投影。旧版 `origin/v0.x@6d1a81924` 无同名 nested_input。本仓使用当前层提交键递归访问保留成员的子集合，不改变公开签名。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP 双层 IndexSet 的 JSON 同 ID 联系人先提交 Ada 再提交 x，200 返回 Ada；反序稀疏表单 422 同时报告 groups.3.contacts.2.name 与 groups.3.contacts.5.name。

### 集合自定义相等

基点 `c8d2fc4e7`。固定框架 `7837d40d8` 的 `validation/decoded.rs::project_set` 用解码键查找实际存储成员。旧版 `origin/v0.x@6d1a81924` 无同名 nested_input。Validate 增加带默认空实现的隐藏 project_set_items，手写实现无需补方法；框架和派生宏配套更新。解码成功的请求按集合 get 返回值投影，部分失败保留原诊断逻辑。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP IndexSet 按 ID 比较，JSON 先提交 Ada 后提交 x 返回 200 且仅保留 Ada；稀疏表单反序提交返回 422，contacts.2.name 与 contacts.5.name 均报错。未覆盖集合内再嵌集合的投影。

### 嵌套结构体集合

基点 `f1a4342dd`。固定框架 `7837d40d8` 的 `validation/decoded.rs::project_set` 按提交键读取集合成员。旧版 `origin/v0.x@6d1a81924` 未找到同名 nested_input 或 typed_nested_validation。集合复用 NestedInput 子规则与别名，递归编译从原始数据读取提交位置，避免扁平数据重建后遗漏重复项。未要求 DTO 派生 Serialize。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP 200 验证大写转换与 BTreeSet 去重，422 验证 JSON 下标 1、2 与稀疏表单键 5、6 均使用 title 别名。自定义相等仅比较部分字段时的实际存储值查找尚未闭合。

### 文本集合提交位置

基点 `3e88a01c9`。固定框架 `7837d40d8` 的 `validation/decoded.rs::project_set` 按提交位置转换文本。旧版 `origin/v0.x@6d1a81924` 未找到同名 text_transform 或 nested_input。复用字段转换信息和 TransformText，处理器仍接收去重集合。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --test typed_input_transforms --no-fail-fast`，25 项通过。真实 HTTP 200 验证 HashSet 小写合并、IndexSet 大写合并与顺序；ß 转 SS 通过长度下限。JSON 和稀疏表单 422 均准确报告两组各两个无效提交位置。

### 整数集合提交位置

基点 `fab11ae6a`。固定框架 `7837d40d8` 的 `validation/decoded.rs::project_set` 逐个读取原始提交项。旧版 `origin/v0.x@6d1a81924` 未找到同名 typed_nested_validation 或 nested_input。此前 BTreeSet<u32> 对 [9,0,0] 的逐项下限仅错误报告 options.0。现按提交位置读取整数集合子项，集合本身保持去重投影，不改处理器签名。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --no-fail-fast`，20 项通过。真实 HTTP 422 分别报告 JSON 下标 1、2 和稀疏表单键 7、8；原有最小成员数、最大提交数、重复项及 200 消费者通过。未将本次结果外推至 HashSet、IndexSet 或字符串转换。

### 整数键查询映射

基点 `0795e232a`。固定框架 `7837d40d8` 的 `validation/request.rs::query` 移除验证失败的宽松参数后重试，`validation/decoded.rs::project_map` 识别键碰撞。旧版 `origin/v0.x@6d1a81924` 未找到同名 typed_query。原先 String 值映射绕过嵌套键检查，真实 GET 复现 opts[7] 和 opts[07] 被合并并保留后者。普通标量现在复用原值转换并允许外层映射检查键，不再依赖后值覆盖。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_query --test typed_json --test typed_nested_validation --test typed_conditional_rules --no-fail-fast`，20 项通过。TCP GET 验证正常映射 200、可选映射冲突回退 None 且保留其他参数、必填映射冲突 400 仅报告别名 rows。

### 映射键碰撞

基点 `54a4b1257`。固定框架 `7837d40d8` 的 `validation/decoded.rs::project_map` 标记重复解码键，`validation/mod.rs` 在映射字段报告 invalid 并停止子项验证。旧版 `origin/v0.x@6d1a81924` 未找到同名 nested_input 或 input_aliases。本仓在类型化键规范化时记录冲突，由请求验证器报告；同一数据上的嵌套密码验证器不重复报告。原先可能覆盖前一值的请求现在验证失败，调用方需确保键在解码后唯一。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_choices --test typed_json --test typed_nested_validation --test typed_conditional_rules --no-fail-fast`，20 项通过。真实 JSON 和表单同时提交同一 UUID 的大小写写法，422 仅报告 owners，单键正常。查询和整数键碰撞另验。

### UUID 与非零整数键

基点 `443d7864a`。固定框架 `7837d40d8` 的 `crates/http/src/validation/decoded.rs` 中 Project 和 project_map 支持 UUID 与非零整数键，旧版 `origin/v0.x@6d1a81924` 未找到同名 nested_input 或 typed_nested_validation。扩展内部 InputMapKey，不改公开签名。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_choices --test typed_json --test typed_nested_validation --test typed_conditional_rules --no-fail-fast`，20 项通过。真实 HTTP JSON 与表单提交大写 UUID 键 HashMap 和 NonZeroU32 键 IndexMap，处理器收到类型化键及密码。JSON 非法 UUID 和零键被拒绝，成功和失败的旧输入均按提交键保留 label 并移除密码别名与确认值。未覆盖多个原始键解码到同一键的投影。

### 整数键嵌套映射

基点 `2748abbe9`。固定框架 `7837d40d8` 的 `crates/http/src/validation/typed.rs::deserialize_enum` 和本仓 `input_scalar.rs` 均只承诺无字段 Enum，带数据枚举不作为该派生缺口。固定版 `validation/mod.rs` 支持可投影键的映射。旧版 `origin/v0.x@6d1a81924` 未找到同名 input_shape 或 secret_paths。原先非 Serialize 的 MemberInput 用作 BTreeMap<u32, _> 值时报 E0599。扩展嵌套映射的键类型，保留 String，整数按十进制投影，无签名迁移。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_choices --test typed_json --test typed_nested_validation --test typed_conditional_rules --no-fail-fast`，20 项通过。真实 JSON 与表单读取 teams[7]，会话回读保留 label 并剔除 legacy 和确认值；JSON 非法键与 label 类型错误均拒绝且仍剔除密码。未将 BTreeMap<u32, _> 的结果外推到其他键、HashMap 或 IndexMap。

### 无数据枚举与动态密码恢复

基点 `ba0c677a3`。固定框架 `7837d40d8` 的 `crates/http/src/validation/typed.rs::deserialize_enum` 仅约定无数据枚举，恢复时使用首个变体。`origin/v0.x@6d1a81924` 未找到同名 validation_password_input 测试。修复前真实 HTTP 会话回读复现未知枚举列表项导致 alias_access 进入旧输入。JSON 与表单解码器现按单次读取记录首个变体，在原有重读预算内恢复，保留原始失败，不改公开接口。

WSL2 Linux x86_64 Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test validation_password_input --test typed_choices --test typed_json --test typed_nested_validation --test typed_conditional_rules --no-fail-fast`，20 项通过。JSON 缺失嵌套必填枚举、未知列表项与表单多错误重定向后均不保留动态密码别名和确认值，保留原始普通输入。JSON 422 仅报告 channels.0，不追加动态 computed 错误。未覆盖带数据枚举和任意自定义解码。

### 嵌套别名与自定义解码失败

基点 `6db7bfb9a`。固定框架 `7837d40d8` 的 `crates/http/src/validation/request.rs` 分别收集声明与解码发现的密码路径。旧版 `origin/v0.x@6d1a81924` 无同名 typed_json、typed_credentials 或 json_password_trace 文件。本仓 `Request::json` 经 `SecretPaths::json_password_errors` 合并两类路径，无需修改公开接口。

WSL2 Linux x86_64、Rust 1.95.0 守卫隔离执行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test typed_credentials --test typed_json --no-fail-fast`，3 项通过。真实 TCP 请求提交列表别名 rows 和密码别名 passcode，200 与同项自定义解码器拒绝 mode 的 422 均遮蔽密码与确认值、保留 label，错误定位 rows.0.mode。仅覆盖声明式密码，不推断无法构造 DTO 时动态规则可执行。三语内容及定向 rustfmt 检查通过。

#### 自定义 Serde 字段的密码识别

基点 `2954bcd7c`，沿用下段命令，三项通过。固定框架 `crates/http/src/validation/typed.rs` 在输入解码器内观察 Password 标记。独立 Value 二次转换后以 String 保存时，原解码器无法观察二次转换。真实 TCP 请求对显式 `#[validate(password)]` 字段覆盖 200 与其他字段类型错误 422，均按别名遮蔽密码及确认字段，保留同值普通字段。不按值推断秘密路径，不把声明式 Password 的 72 字节限制套用到 String。

基点 `c14917ffd`，WSL2 Linux x86_64 Rust 1.95.0 守卫隔离运行 `cargo test --locked --offline -p openrust -p openrust-framework --features sanctum,passport,fortify --test typed_json --test typed_credentials --no-fail-fast` 三项通过。真实 HTTP 消费者先将别名字段解码到独立 JSON Value，再转为声明式 Password。请求诊断隐藏别名和确认字段、保留同值普通字段，72 字节通过、74 字节按别名返回 422。首次请求超过 128 字节触发 413，拆分同值和长度用例后通过。普通 String 目标未覆盖。

同步 JSON 的 Serde 适配器观察 `Password` 读取标记，沿实际提交的映射键、数组索引和外部枚举标签登记路径。普通 JSON 解码、保留 Decimal 字面量的解码和错误恢复共用此过程。解码器可将读取结果存为另一种 Rust 类型，脱敏和字节上限仍按实际键处理。同值的其他输入保持可见。Serde 把数据完全缓冲到独立中间值后再进行的读取继续核对，声明式路径仍由 DTO 元数据登记。

基于 `e2cf5fc5b` 的候选快照在 WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test typed_json --test typed_credentials --no-fail-fast -j 1`，通过 3 项。经 Artisan 启动的 TCP 应用验收自定义解码器将密码存为字符串、Serde 别名、转义文本、同值普通字段、精确 Decimal，以及先遇到另一个字段错误时仍定位密码并合并 422。三语站点与两个挂载路径的 6 项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-json-dynamic-password/`。

全工作区格式检查与框架库和两组测试的定向 Clippy 完成，告警来自本批未修改的文件。
