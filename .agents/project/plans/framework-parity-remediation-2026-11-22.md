# 框架对齐开发计划

日期：2026-11-22。状态：用户已授权接手全部差异的实现与验收，正在持续实施。用户追加授权：已完成并验收的依赖闭合批次及时本地提交；未授权推送。原审计及计划生成时的事实保留为历史，当前结果以下方实施记录及统一数据中的逐项状态为准。

本次实际执行的需求、编号、依赖、路径、联网来源与状态核对见[计划重做核对](#plan-review)。该记录不是框架功能验收结论。


## 本地分批提交（2026-11-22）

用户已明确要求“能提交的文件，处理完成后就提交，不要持续堆积”。已核对原有验收记录并按依赖提交：

| 提交 | 范围与验收依据 |
|---|---|
| c84c4a9fb | 磁盘守卫、规范入口；本次重跑8项隔离测试通过。启动前、运行中、正常/失败/取消退出后复查，Cargo锁及协作者保护。 |
| ba651bbbd | JsonSchema类型、工厂、反序列化、三语用法及来源；此前6项Rust与39组真实固定PHP对照。 |
| 8ff569d77 | manager/哈希/日志/译器/进程/URL公开接口与三语正文；使用既有定向及严格Clippy/三语站点验收，不称本次全部重跑。 |
| 3de36e733 | 事务管道与缓存锁；既有三库事务及file跨进程、Redis/database锁矩阵。管道用法随后随helpers正文提交。 |
| 244683407 | 验证器、消息袋、Lottery及HTTP测试依赖簇；既有77规则/25,499真实Validator/HTTP固定oracle、严格Clippy及三语站点验收。 |
| b74bfa561 | 将前一提交误纳入的并行新增blade_query_helpers测试移回未跟踪WIP，源码保留。对应编译器改动不属于本轮已验批次。 |

以上是受支持范围的提交，不能据此关闭完整API裁决。Query C16–C19仍在补验，未混入这些提交；欢迎页、语言控件、版本查询及新模板改动均保留为协作者WIP。索引操作以逐文件/部分正文为单位，不提交全部工作区。未推送。

Q03补充：原临时守卫只在运行中检查、未自动清理且漏掉退出瞬间；新tests/build_guard.py覆盖上述边界，并将真实清理事件写入target/tmp/build-guard-events.jsonl。绕过入口的raw Cargo仍不能自动拦截，须执行规范中的阶段检查。第四次实际安全清理见disk-cleanup-query.json：12个profile，锁inode保留，清理前28,469,579,776字节可用，之后94,545,403,904，实测净释放66,075,824,128字节。此为此前阶段检查触发的实际清理，不冒称由新守卫执行；本次守卫测试只清隔离假项目。仍保留正常增量与并发。当前其他协作者构建继续保留，不触线不清理热缓存。

## 多态聚合入口（2026-11-23）

C25补Model::loadMorphMax/loadMorphMin/loadMorphSum/loadMorphAvg，四个方法直接委托既有loadMorphAggregate及RelationAggregateQuery，不引入另一套聚合引擎。固定Framework13.40.0 Model.php:1063–1104为同样四个委托入口；v0.x对应model无这些接口，沿用当前已验多态目标/聚合/快照回写。公开参数仍是既有Rust类型化relation/alias而非PHP动态关系映射，返回Result<()>，这项语言适配不能记成签名1:1。

真实PHP8.5.12 PDO SQLite生成16组四种聚合×有数据/空关系/其他目标/空目标参考，Rust1项集成用例全部核对通过，另覆盖全局scope过滤、自定义属性别名、original同步、SQL错误和错误目标类型不改缓存。PostgreSQL18.7与MySQL8.4.13隔离库各实际执行同一用例并通过；数值按驱动返回可能为文本/整数/浮点，不伪装类型一致。fmt、workspace/all-targets严格Clippy、三语build、12组合浏览器和双前缀全导航通过。证据：target/tmp/framework-parity-20261122/eloquent-morph-reference.log / morph-{postgres,mysql}.log / clippy-morph.log / fmt-morph.log / docs-{build,browser,scope}-morph.log；参考生成脚本和JSON纳入tests/reference。C20/C21/C23/C24及更广泛ORM审计继续，未全量关闭。

## ORM 主键与单值（2026-11-23）

C22补whereKey列表、whereKeyNot/orWhereKey/orWhereKeyNot、value/sole/soleValue/valueOrFail；复用原Conditions整数/集合/分组、scoped水合及关系查询既有sole_match基数错误检查。主键带表限定，OR不越过全局scope；单值读取经过真实模型访问器/转换/检索生命周期，不直接取底层SQL标量。原有投影保留，SQL NULL和无行分别按对应方法职责处理。公开Key枚举是PHP单值/数组参数的Rust表达，已有Into<Value>标量仍可调用，Vec和数组直接支持；模型参数显式取getKey。PHP Expression与动态模型/Arrayable输入全集仍需后续签名裁决。

固定来源为Framework13.40.0 Eloquent Builder 285–358/880–920及现有Query/Model/relations实现。旧版v0.x只有旧model元数据/SeaORM组织，无当前builder.rs，未直接复制不兼容的旧架构。联网页面工具未返回内容，采用已有固定源码与真实PHP8.5.12 PDO SQLite，136组主键+45组属性/基数=181组参考由纳入测试的脚本生成，Rust全部通过。

本轮eloquent_key_values4项通过（含181参考），SQLite模型既有回归2项实际执行；eloquent_models中的MySQL测试因无其专属变量只提前返回，不计实际MySQL。另经隔离入口，PostgreSQL18.7及MySQL8.4.13各3项主键/模型属性用例实际通过，表名按用例隔离，正常并发运行。fmt、workspace/all-targets严格Clippy、三语build、12页面浏览器、根及/docs/全导航通过。证据：eloquent-key-third.log / eloquent-{postgres,mysql}.log / clippy-eloquent-key.log / fmt-eloquent-key.log / docs-{build,browser,scope}-eloquent-key.log，均位于target/tmp/framework-parity-20261122/。首次helper可见性与测试类型推断编译失败已修复，保留原日志，不算作最终通过。

## Query 与重定向补验（2026-11-23）

C16–C19新增来源、值连接、二进制/整数集合/行值/组合OR条件、HAVING组合、随机排序、ID翻页、rawValue与惰性存在回调，沿用既有AST/绑定/方言。参考固定上游Builder/Grammar与现有查询实现，真实PHP固定源码156组SQL/绑定对照。Composer使用真实symfony/polyfill-php86 v1.36.0补齐SortDirection，未编造枚举；联网页面读取未返回内容，不能称新增联网结论。

本轮新守卫入口验收：database_query22、database_query_writes18、query_parity4项通过，另1项PG专项明确ignored，非空跑通过。隔离PostgreSQL18.7显式执行3项查询及1项PG编码专项通过；MySQL8.4.13实际3项通过。非法rowValues运算符在添加时立即拒绝并覆盖and/or。PG服务端将无类型参数推断为文本时按TEXT/VARCHAR/BPCHAR/NAME文本编码，覆盖标量/null/JSON/bytes/非法UTF8及强类型bigint恢复；不通过强制SQL cast掩盖原问题。查询失败不调用存在回调，回调错误传播。C20分类绑定尚未实现。

C11–C15追加真实Session默认/login命名错误袋的返回上一页断言，正反例、缺key/错误bag/无错误反例通过；本轮test_response_assertions9项与metadata7项全部通过。

本轮完整快照fmt --all --check、workspace/all-targets严格Clippy通过。Query三语正文补使用方式与当前typed/driver边界，三语构建、12页面组合浏览器、根及/docs/双前缀全部导航通过。证据：target/tmp/framework-parity-20261122/{query-current-guard,query-postgres-explicit,query-mysql-explicit,redirect-errors-current,fmt-query-current,clippy-query-current,docs-build-query,docs-browser-query,docs-scope-query}.log。只提交这些明确文件，协作者新模板与版本/欢迎页不计通过。

保留差异：整数raw集合仅Vec<i64>而非PHP动态转换；existsOr返回类型化Satisfied/Callback(T)；空HAVING回调在Rust不添加条件，而固定PHP对应完全空闭包抛TypeError；binary只提供MySQL语法；PostgreSQL无类型投影可能为Value::Text。完整API、动态参数及所有方言行为尚未关闭，不把本轮通过扩展为全框架完成。

## 原生日志访问验收（2026-11-23）

C49在已有通道解析器、sink、格式器和处理器上拆出真实 `NativeLogger`。`Logger::getLogger` 返回实际使用的 `Arc<NativeLogger>`，`LogManager::getLogger` 与 `Log::getLogger` 解析默认通道并返回同一实例；forget后已持有句柄继续写入，新解析使用新实例。原生写入只用调用上下文，不合并频道上下文或Context元数据，不派发MessageLogged/Pail；真实输出和处理器失败直接返回，框架写入继续保留原有恢复职责。发布前tap沿用现有配置入口，不另建日志引擎或增加Rust依赖。

固定Framework v13.40.0 Logger.php和LogManager.php、Monolog3.9.0与psr/log3.0.2为参考。真实PHP8.5.12/Monolog输出与事件JSON对照通过。官方固定raw文件经curl核对，与已有固定源码9401字节及SHA256 `b7382fcab927960291e1c6b595cb0755b46e4fe6d7d94f91e7372a268a61fdd1` 一致；来源 https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Log/Logger.php 。实际PHP确认低于级别的框架日志不派事件，现有实现正确，未提交临时错误判断产生的改动。旧版v0.x的logging.rs及logging/manager.rs使用不同async LogSink组织，未搬入不兼容架构。

`native-log-final.log`中新增3项和既有logging15、context3、listeners7项全部通过（共28项）；真实应用booted生命周期分别调用Facade、manager、channel验证同实例，缺失Facade作用域的首次失败已修复，未绕过公开入口。覆盖级别过滤、处理器、格式器、真实文件、错误返回、应急恢复、懒解析、缓存、withName及上下文/事件隔离。`fmt-native-log.log`、`clippy-native-log-final.log`通过，后者为隔离快照workspace/all-targets严格Clippy；三语build/browser/scope通过，证据`docs-build-native-log-final.log`、`docs-browser-native-log.log`、`docs-scope-native-log-final.log`。PHP参考安装记录在`native-log-composer.log`，未将参考依赖声明为通过安全审计。

构建触及32GB停线后中断的Clippy和scope未计通过；协作守卫持14个Cargo profile锁清理编译/文档产物，保留锁inode、源码、WIP、日志、下载和数据。`target/tmp/build-guard-events.jsonl`记录可用31,805,612,032至133,673,054,208字节，净释放101,867,442,176字节；恢复后重新构建并执行最终检查。原中断及ENOENT日志保留。

Rust适配：返回拥有型Arc及Result，原生类型为Rust执行器而非PHP Monolog对象；共享通道运行期可变Monolog对象接口和全部Monolog动态API未伪造。getLogger/getChannels本批职责已实现并验收，不据此关闭Log全部接口、真实HTTP sink或整个框架。以上日志除全局清理事件外均在`target/tmp/framework-parity-20261122/`。

## 授权策略发现验收（2026-11-23）

C45在已有GateRegistry、Policy<T>和应用容器上补 `getPolicyFor`、`guessPolicyNamesUsing`、`resolvePolicy`、`policies`，Facade及forUser Gate提供对应入口，Gate契约补getPolicyFor。`PolicyHandle`保留真实策略Arc，按具体策略类型downcast，不复制策略对象。显式映射优先；已编译候选由 `discoverPolicy<T,P>` 登记，按默认模块约定或应用回调的顺序选第一个已登记候选，空列表关闭默认发现。实例/PolicyTarget两类目标共用查询；发现目录不进入显式映射快照。注册后不提前构造，实际解析复用容器make，保留依赖、瞬态/共享及原始失败；失败不尝试后续候选。before给出结果时不构造策略。回调和工厂在释放注册锁后执行，可安全重入。

采用固定Framework v13.40.0 Gate.php 653–769及Contracts/Auth/Access/Gate.php；联网curl的官方固定raw与已有源码SHA256同为 `5e3fde80482ba0142c684355e3b17292da7b58a8303a1e1bfd0c6446aa6ec571`，来源 https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Auth/Access/Gate.php 。旧版v0.x auth/policy.rs是SeaORM角色权限查询，没有当前Gate发现职责，不复制其业务数据库结构。没有新增Rust依赖、反射模拟器或独立容器。

真实PHP8.5.12固定源码11项对照覆盖默认/嵌套优先、未映射/非类、空回调、首个存在候选、允许拒绝、显式覆盖、映射及快照/应用隔离。`gate-policy-third.log`新增4项通过，含真实应用booted生命周期Facade、registry/forUser/契约入口、容器依赖和瞬态/共享、错误/重入、两独立应用HTTP允许与403拒绝。已有SQLite鉴权、事件及Response状态3项和原生日志3项通过；未提供MySQL/PG专属变量时的早退不计驱动通过。随后独立PostgreSQL18.7和MySQL8.4.13各真实HTTP鉴权1项显式通过（gate-policy-postgres.log、gate-policy-mysql.log）。第一次HTTP用例遗漏默认/api前缀返回404，已修正请求地址，失败保留在gate-policy-second.log。`fmt-gate-policy.log`、`clippy-gate-policy.log`严格workspace/all-targets及三语docs-{build,browser,scope}-gate-policy.log通过。全部证据在target/tmp/framework-parity-20261122/。

必要Rust表达及剩余：resolvePolicy使用泛型类型而非PHP动态类名；候选回调接收完整Rust模型类型名并返回Vec<String>；发现只处理显式登记的已编译策略，分文件模块使用实际类型名回调；显式policy继续共享传入实例，policies快照为TypeId到类型名的HashMap且不保证迭代顺序。PHP UsePolicy属性/父类查找与任意动态类输入没有伪造实现，仍属后续裁决，不把本批三个入口与Response既有状态Builder通过扩展成完整Gate/Auth模块关闭。

## HTTP请求标识与TLS开关验收（2026-11-23）

C26补PendingRequest、Factory和Http Facade的 `withUserAgent` 与 `withoutVerifying`，使用现有请求头/reqwest客户端构造链，无新增依赖。User-Agent按固定PHP trim的六种ASCII边界字符处理，Unicode空格不裁剪；显式设置覆盖已有同名头，非法内部换行在发请求前报InvalidRequest。withoutVerifying只为当前PendingRequest设置证书链/主机名校验关闭，默认共享客户端仍验证；自定义connectTimeout路径保留同一开关。

真实固定PHP8.5.12生成7组trim及2组覆盖/追加对照，新Rust2项通过并在真实HTTP捕获UTF8/空值/内部制表等头值；既有HTTP客户端20项回归全部通过。受控TLS服务使用OpenSSL3.6.4生成自签名证书，SAN为untrusted.example，通过127.0.0.1请求同时验证证书不受信任及主机名不匹配：默认、关闭后默认、自定义超时的默认共3次拒绝，PendingRequest/Factory/Facade显式关闭共3次成功，未用fake替代TLS。原测试误用未启用的axum Json夹具以及将withHeader追加误判为覆盖，分别在http-options-first/second.log失败；已按真实上游纠正夹具/断言，未错误修改withHeader。最终http-options-third.log通过；fmt-http-options.log、clippy-http-options.log严格workspace/all-targets及三语docs-{build,browser,scope}-http-options.log全部通过。

参考固定PendingRequest.php 524/551/617与reqwest0.13.5官方ClientBuilder，运行期rustls0.23.46/tokio1.54.1。官方固定raw SHA256 `2e9119d425ddfc683ab4b23b4210623d12af3198b2fbe7ed34460c591b4abf9e` 与已有源码一致，来源 https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Client/PendingRequest.php 及 https://raw.githubusercontent.com/seanmonstar/reqwest/v0.13.5/src/async_impl/client.rs 。旧版v0.x http/client.rs使用共享HttpClientConfig/目标约束接口，不直接搬入不同契约。Rust的User-Agent输入是字符串而非PHP string|bool域，Result和所有权Builder保留为适配。

C26未关闭：当前reqwest没有集成NTLM握手，withNtlmAuth未伪造入口。已调研Devolutions/sspi-rs（master当时提交2f447436fe6ff696aab9284bd18ab5f6410de5c1）官方README，存在跨平台NTLM实现，但尚未集成并验证连接绑定、多轮握手、凭据/重试/重定向；不能以Basic、Digest或拼头冒充。该批时C27静态核对确认先全量缓冲再写sink路径；后续实现与当前验收见下方“HTTP分块下载与正文资源”，不将该批历史核对当作当前状态。

全部证据在target/tmp/framework-parity-20261122/。遵循并行更新的PHP工具规范，新的PHP脚本移至该批次reference/http-client-options.php，仅作本地工具，不提交；普通Rust回归只消费保存的JSON。重新执行上游需要准备此本地脚本、固定源码与PHP依赖，不把新克隆缺少脚本时的Rust回归说成重新跑过PHP。

## HTTP分块下载与正文资源（2026-11-23）

C27将sink移到既有Transport响应消费链中：网络正文逐块写文件，不再先收集完整Vec再写路径；Response持文件句柄，非sink响应继续使用Bytes。PendingRequest、Factory及Http Facade提供sink(path/file)。路径沿Guzzle LazyOpenStream的首次写入创建/截断行为，成功空响应也打开/清空；文件资源从当前游标写入、不截断，完成后rewind。每次重试/重定向独立处理路径，首块前连接失败保留旧文件，断连/超时/取消/超限及I/O错误保留已写部分，不增加原子替换或删除语义。

Response::body改为Result<Bytes>，显式调用时从开头读取完整正文；json传播读取失败。resource返回Read/Write/Seek资源，与Response克隆共享正文和游标；close关闭共享正文，后续操作报错。调用方已同步支付、Socialite、OIDC测试、图片、邮件、短信、Slack和Telescope：支付保持OutcomeUnknown分类，通知保留既有投递错误，Telescope已关闭正文记录Stream Response，可定位文件读取失败沿事件链传播原始I/O错误。读取完整正文的观察器仍会分配正文内存，这个边界已写入三语正文。

固定Framework13.40.0 Response.php官方raw SHA256为fa3e52a026f8aeb47e73a3d98fc049bef2fe276956583499e1ca0d42ab4cd5b7；联网取得Guzzle7.10.0 StreamHandler/CurlFactory，采用LazyOpenStream/rewind/sink职责，不引入另一套HTTP引擎或新Rust依赖。v0.x的HttpResponse只有消费式next_chunk/bytes接口，无现契约的sink，复用其分块消费思想，不迁回旧配置/目标约束组织。PHP8.5.12+真实Guzzle7.10.0/PSR7 2.8.0 StreamHandler通过本地HTTP生成12字段对照，覆盖路径、空响应、连接失败旧文件、文件偏移、不截断、重复读取、关闭及Laravel fake。Rust保存JSON用于普通回归；PHP脚本仅留target/tmp/framework-parity-20261122/reference/http-sink.php，新克隆不声称能独立重跑该本地脚本。

新增11项HTTP sink测试及既有HTTP22项通过，真实TCP在终止块发送前检查文件已经写入，覆盖partial/timeout/cancel/limit、只读句柄写错、只写句柄读取失败、三层公开入口、响应资源读写/定位/共享关闭及重试/重定向。单独进程接收128MiB正文，macOS /usr/bin/time -l实测sink峰值RSS 19,726,336字节，完整内存缓冲对照154,697,728字节；此为本机场景，非跨平台固定上限。三语build、12组合浏览器和双前缀全部导航通过。严格workspace/all-targets Clippy通过（clippy-http-sink-accepted.log），并修正bindings.rs两处get_or_insert_with(Box::default)为get_or_insert_default。相关扩展回归：框架图片/邮件/短信54项、支付10项、Socialite39项、Cashier8项通过；最终核心HTTP/语言41项、配置/翻译15项、Telescope4项和OIDC真实HTTP1项通过。邮件两个ignored夹具分别由父测试调用或需要专用SMTP；OIDC共享MySQL专项未配置URL，本批最终精确筛除，不能计作数据库驱动验收。没有真实商户或第三方账号验收；不得据此声称完整HTTP API或全框架已关闭。

必要Rust适配：File所有权移交及I/O Result；std资源直接共享游标，不复制PHP包装资源的预读缓冲/独立包装位置，亦不覆盖任意PHP流包装器。File::try_clone使用OS共享偏移，原请求选项持有的资源生命周期随其所有权结束，不承诺关闭调用方另行克隆的文件描述符。body/json及Telescope等主动读取正文仍可占用完整内存。真实磁盘耗尽未注入；I/O错误使用真实只读/只写文件描述符验证，不通过耗尽宿主磁盘验收。

扩展回归同时修复Telescope入站相对URI，以及服务端/客户端响应字符限制的整除与1000倍放大错误；固定Telescope源码在PHP实际运行21组边界，保留`size_limit * 1000`的字符职责。入站不透明正文仍为Not Captured，客户端已关闭正文为Stream Response，可定位文件读取错误传播到底层io::Error。现有URI用例覆盖普通根路径与查询串，非默认应用baseUrl的全部组合未验，不能据此关闭整个Telescope模块。

OIDC真实HTTP验收发现Provider.register设置的app父配置在启动容器作用域中被LocaleOverrides截留，导致启动后丢失app.key。已提交fe462307c：以任务局部且按应用容器区分的启动标记，使register、boot及booted回调中的配置与译器语言成为应用默认值；正常请求/任务仍隔离。新增bootstrap_locale_config及既有application_locale、config_scoped_overrides等回归通过，未改OIDC配置夹具绕过。联网核对固定Application.php（SHA256 ae13509777d78c237c3a31d048ed0c2270edf31924bc102d3e757a88b4460191），与本地固定源码相同；v0.x版本化Figment仓储无可直接复用的语言作用域实现。临时OIDC诊断仅在快照使用，最终已从正常源码还原；参考HTTP服务器已安全停止。

证据均在target/tmp/framework-parity-20261122/：http-sink-final.log、http-sink-reference.json/log、http-sink-source-verification.json、http-sink-memory-{stream,buffer}.log、clippy-http-sink-final.log、fmt-http-sink-final.log、http-sink-{core,config,telescope,oidc}-final.log及docs-{build,browser,scope}-http-sink.log；相关扩展结果使用http-sink-{framework,pay,socialite,cashier,telescope,oidc}.log。验收快照沿本批登记目录复用；为修正已提交调用方和旧快照路由接口组合，显式同步f0cdf6150的router.rs/support/facades.rs，以及本批启动修复所需application/config/translator与测试；未混入其他语言/路由WIP。三语站点日志来自本批正文最终版本，触线清理已回收dist，不将清理后的目录当作仍存在的交付文件。

### 图片驱动处理器与来源生命周期（2026-11-23）

C35在既有原生Driver/Pipeline上实现transformUsing，不另引图片引擎。Driver、ImageManager和Image Facade分别提供实际入口；管理器保存驱动级处理器，支持先登记处理器再extend驱动，也能更新已存在驱动。内置转换按变体名称匹配，Custom按给定名称匹配，回调接收实际后端对象的&mut dyn Any；内置NativeImage是image::DynamicImage。回调在注册锁释放后执行，可登记后续转换；返回错误停止流水线，修改后的帧仍检查尺寸限额。默认不支持处理器的自定义Driver明确返回UnsupportedTransformationHandler；Driver::dimensions有真实默认实现，可由自定义后端覆盖。

补flip/flop、usingGd/usingImagick、hashName、toString、Responsable/toResponse及实际路由返回；GD/Imagick入口只选择应用已注册驱动，不把原生后端冒充PHP扩展。getDefaultDriver按当前images.default读取，Facade提供driver/getDrivers等实际转发。resize/scale两尺寸都缺失时立即返回错误，零尺寸归一为1；cover/contain/crop同样规范零尺寸，blur/sharpen在进入自定义回调前限制100。resize/scale现在返回Result<Image>，调用方及文档已同步。

来源成功读取一次后在分支间共享；已渲染图像继续修改时以处理结果为新来源，清空已经执行的流水线，避免重复旧回调。dominantColor有自身缓存；未渲染时处理克隆流水线计算颜色但不标记原图已处理，已渲染时使用处理结果。hashName每实例稳定、克隆复制已有名称，store复用；storeAs/storePubliclyAs支持None名称的完整文件名形式，按上游只裁掉合并路径两端斜杠。Error保留底层source，路由返回包含真实字节和MIME。覆盖Orient且未执行内置旋转时保留EXIF方向，避免仅覆盖回调就擅自重写元数据。

图片存储验收发现下层拒绝重复分隔符。本批沿FilesystemAdapter读写边界合并中间重复的 `/` 分隔符，实际本地读写/复制/移动/删除共用规范路径；path、url及临时URL构造器保留路径文本，S3配置的root前缀同样保留内部重复斜杠。目录列表空根继续沿既有职责。没有降低既有绝对路径/点路径/反斜杠/冒号/临时文件名与Unix链接保护。这些保护与Flysystem完整归一化仍不同，保留为C43未完成差异；仅此修复不能关闭完整Filesystem模块。

联网核对固定Image.php/ImageManager.php/InterventionDriver.php/Driver.php并与本地固定源码逐字一致；另核对Flysystem3.30.2 WhitespacePathNormalizer，SHA256保存在image-source-verification.json。v0.x树未找到可复用的对应image模块。PHP8.5.12实际运行固定Image/ImageManager的来源、克隆、归一化、文件名、响应和存储职责，Driver/Filesystem是明确测试桩，没有执行PHP原生像素处理；Flysystem真实运行7组路径，保存完整输出和本地更严格行为的差异。Rust普通回归读取image-lifecycle.json及filesystem-paths.json；脚本只保留在target/tmp。

图片22项和本地文件系统10项通过，包含真实像素翻转、内置处理器覆盖/顺序/失败/动画三帧、处理器重入、来源/已处理分支、稳定存储名、Facade/路由响应、参数边界及路径保护。S3本批仅配置的path/url键映射，不是远程对象I/O验收；真实GD/Imagick及原生像素与其逐像素等价均未验。最终严格workspace/all-targets Clippy、fmt及三语站点构建、根路径/子路径浏览器与导航检查全部通过。证据目录target/tmp/framework-parity-20261122/，使用images-filesystem-release-final.log、clippy-images-filesystem-final.log、fmt-images-filesystem-final.log、image-lifecycle-reference.json、flysystem-paths-reference.json、image-source-verification.json及docs-{build,browser,scope}-images-filesystem-final.log。

尚未关闭：公开直接构造/任意惰性Closure来源，Manager惰性creator/rebind/getContainer/setContainer/forgetDrivers，存储任意options，Conditionable完整重载；fromStream仍构造时读取借用流。类型/方法逐项裁决已追加同一JSON的本批method_review：未完全复验的方法保持待核对，不能据新增方法或32项通过宣称Image模块或全框架1:1。Rust默认image后端、typed尺寸/颜色/格式、名称/JSON替代转换类、逐帧回调以及async/Result/无隐式字符串IO均是需保留登记的差异。

### 图片上传文件信息生命周期（2026-11-23）

继续核对C35发现Image::file从当前Source读取上传文件；渲染后再变换、转码或选择驱动会把Source换成Bytes，导致原上传信息丢失。按固定Image的独立file属性保留UploadedFile，克隆和处理分支不再依赖当前来源；非上传来源仍为None。没有改变图片缓存、像素处理或来源读取时机。

联网逐字核对固定Image.php与ImageManager.php；v0.x未找到对应图片实现。PHP8.5.12使用真实UploadedFile和固定Image/ImageManager，验证渲染后四种分支保留同一文件对象及原始名称。Driver与Storage仍是职责测试桩，不属于PHP原生像素验收。Rust真实multipart上传后执行存储、再次cover、toPng及using，逐分支检查上传名称，并实际核对新旧尺寸与格式；非上传图像确认None。普通测试读取更新的reference/image-lifecycle.json。完整图片22项、fmt、严格workspace/all-targets Clippy及三语站点构建、根路径/子路径页面和导航检查全部通过。证据为target/tmp/framework-parity-20261122/下image-upload-{reference.json,reference.log,source.json}、images-upload.log、fmt-image-upload.log、clippy-image-upload.log及docs-{build,browser,scope}-image-upload.log。C35其余公开接口与适配差异保持未完成。

### 路由公开入口与官方用法（2026-11-23）

从固定Router、Route、Registrar、BindingRegistrar、RouteRegistrar及Facade入口向本地核对，连同Router/Route所用trait、ViewController父类及固定routing官方章节建立逐项记录。统一JSON的routing_public_surface_and_shortcuts区分公开声明候选、@method动态候选与已追踪实现；尚未裁决的条目分别保留待核对，不由同名或局部测试宣布模块完整。

本批补Router::fallback/view、Route Facade对应入口及With配置闭包，Route::isFallback/fallback/setFallback；普通路由先匹配，最后返回第一个匹配的后备路由，同身份覆盖仍沿原by_method规则。缓存只复用候选索引，运行期仍核对后备标记，不另建通配符引擎。Facade不能返回跨RefCell借用的可变Route，沿既有With配置方式；Router直接返回可变路由。GET自动包含HEAD；组前缀/域名/中间件照常应用；已匹配处理器的404不重新匹配其他路由。

视图入口复用默认View Facade工厂和Response::view，路径/域名参数先覆盖data，随后执行创建器/组合器；状态、响应头、HEAD、失败及模板缓存继续走已有HTTP机制。Rust没有省略位置参数及int/array自动重载，data/status/headers合并为显式ViewRouteOptions，Default对应空数据/200/无附加头，headers-in-status重载由headers字段表达。ViewController::new使用静态view/options并从当前应用解析工厂，不等同上游注入ResponseFactory的构造器；该类型构造与callAction/父类入口仍待完整裁决。混合类型Route::defaults、setDefaults与模型对象自动转换视图数据属于实现缺口，不能解释成Rust不支持，三语正文明确保留。

同时发现Contracts::Routing::Registrar仅有add_route，补get/post/put/delete/patch/options/match的对象安全薄封装；trait接收Arc<dyn Handler>，具体Router继续接受IntoRouteHandler。将原match大写规范化移至同一契约默认实现，避免两套逻辑。resource/group/substituteBindings/substituteImplicitBindings及BindingRegistrar完整公开契约仍未关闭。

联网读取固定Router、AbstractRouteCollection、ViewController、官方routing与Integration/Routing/{FallbackRouteTest,RouteViewTest}；旧v0.x存在Axum后备路由，但限制每scope一个fallback及静态前缀，与当前集合顺序/参数化组契约不同，不复制旧限制与独立分发引擎。PHP8.5.12实际运行固定路由器/普通集合与CompiledRouteCollection，两种匹配逐例相同；使用Symfony Routing/HttpKernel/HttpFoundation7.4.0，依赖仅在target/tmp。ViewController以ResponseFactory职责替身核对data合并，不声称执行PHP Blade或完整PHPUnit。普通Rust回归读取reference/routing-shortcuts.json。

Rust1.94.0的routing_shortcuts、routing_methods、routing_groups及route_metadata均通过，覆盖真实TCP HTTP、组与域名、根路径/多段路径、普通优先/标记撤销、同身份覆盖、405/Allow及自动OPTIONS、默认与自定义视图数据/状态/响应头、创建器/组合器顺序及异常、并发请求、route:cache/clear与view:cache。严格workspace/all-targets Clippy、fmt、三语build/12组浏览器/6组导航通过。首轮测试导入HeaderValue与Middleware返回类型有误，已修正并复跑；浏览器首轮在文档构建完成前启动而报ENOENT，等待构建完成后重跑通过，保留失败日志。随后扩展应用startup路由回归触32 GB磁盘停线（退出75，不计通过）；相关构建自然退出后取得Cargo锁，清理项目构建产物并保留锁inode、源码、日志、下载依赖和数据，释放98,484,879,360字节。恢复后发现欢迎页旧测试夹具仍读取已移除的name/version注入，改用已确认公开config用法，保留原断言；应用startup路由4项通过。

初核从官方命名fallback示例确认respondWithRoute缺口，没有删掉该用例或以普通GET绕行称通过；随后按下节完成命名分发核心行为与运行期绑定，事件/完整resolver等具体剩余继续登记。完整Router/Route/Facade/trait、Registrar其余契约与官方其余章节、Windows/Docker/release等保持未完成。未改数据库/缓存驱动，本批不计三库或缓存矩阵。用户仅授权审计/开发/验收，未暂存/提交/推送/发布或操作开发生产数据；共享错误转换WIP保留。证据在target/tmp/framework-parity-20261122/routing-shortcuts-{third.log,cached-final.log,cached-reference.json,cached-reference.log}、routing-startup.log、clippy-routing-shortcuts.log、fmt-routing-shortcuts-final.log及docs-{build,browser,scope}-routing-shortcuts日志，浏览器采用-final后缀。最终以7136605b6完整源码加本任务明确文件组合验收：图片28项、路由8项、应用startup路由4项通过，fmt、严格workspace/all-targets Clippy、三语构建/12组浏览器/6组导航均通过。最终日志为routing-image-combined-final.log、routing-startup-combined.log、clippy-routing-image-final.log、fmt-routing-image-final.log与docs-{build,browser,scope}-routing-image-final.log；routing-image-final-closure.json确认本任务源码/测试/三语文档与快照逐字节一致。其他未提交View/模型等WIP保留，未混入本批通过结论。

### 命名路由分发与运行期绑定（2026-11-23）

接续官方FallbackRouteTest暴露的respondWithRoute缺口，新增Router与Route Facade同名公开入口。Kernel将已配置中间件的同一Arc<Router>登记为router单例并建立typed别名；Facade运行期沿用现有容器，不使用注册期RefCell或请求全局变量。注册期配置闭包继续走原注册作用域。共享run_route负责目标路由参数/绑定计划/元数据/路由名称、路由中间件及终结器；命名分发不重写URI或HTTP方法。RoutePattern不再假设必须先匹配，目标路径不匹配时仍按上游用默认值绑定，覆盖Linear和PCRE两种捕获分支。

联网重新读取固定Router、RouteParameterBinder、RouteCollection及官方FallbackRouteTest，保存SHA256；v0.x没有可复用的respondWithRoute入口。PHP8.5.12真实Router/Container/CallableDispatcher和中间件对照验证命名fallback、原路径参数、不匹配目标默认值及缺失名称500；首轮使用了错误的CallableDispatcher契约命名空间，修正后实际重跑，失败日志保留。PHP的Error与消息不作为Rust异常类型承诺，Rust用Result<HttpError>内部错误保留失败/500语义。

Rust显式respondWithRoute(name, &mut Request)使请求独占借用可追踪；不引入不安全的隐式可变请求。公开Router与Facade、普通Application/Kernel真实HTTP和route:cache、两应用交错请求、嵌套分发、HEAD、目标失败/未知名称、参数替换、终结器顺序和取消后作用域释放均通过。config:cache不能在普通测试进程中重启应用，这是既有可执行入口约束；另编译临时独立消费者，通过run_application正式入口执行config:cache/route:cache并实际启动HTTP，不能把普通测试返回1算通过。最终独立消费者通过冷启动、config:cache/route:cache、清除缓存后重启三轮HTTP；框架图片28项/路由11项及应用startup路由4项通过，无ignored。fmt、严格workspace/all-targets Clippy、三语构建/12组浏览器/6组导航均通过。本任务源码/测试/三语正文与最终门禁快照逐字节一致，产品Cargo清单一致；临时example只为实际消费者追加目标声明与host/port配置，最终门禁前已恢复Cargo清单并移出临时fixture，保留reference/parity_named.rs用于复现。未混入其他协作者未提交View/模型等WIP；未执行完整workspace测试/all-features/Windows/Docker/release及本批未受影响的数据库/缓存驱动矩阵。

本项不关闭整个接口或Routing：固定runRoute的RouteMatched事件和完整Route对象resolver尚未实现；current/getCurrentRequest、Provider注册期解析/用户替换Router生命周期及其余类型/官方章节继续开放。这些属于实现或待核对项，不能解释为Rust不支持。三语路由正文仅介绍已实现的显式调用方式与HTTP启动后绑定边界。证据目录仍为target/tmp/framework-parity-20261122，新增routing-named-accepted.log、routing-named-startup-final.log、routing-named-consumer-final.log、routing-named-consumer-results.json、clippy-routing-named-final.log、fmt-routing-named-final.log、routing-named-final-closure.json、docs-{build,browser,scope}-routing-named.log、reference/named-routing-sources.json和reference/parity_named.rs；不新增分散计划材料。

### 图片管理器惰性创建与官方用法（2026-11-23）

按固定ImageManager继承的Support Manager实现extend惰性创建、driver缓存、getContainer/setContainer/forgetDrivers；原生驱动也在首次选择时创建。替换creator保留已缓存实例，forget保留creator与transformUsing登记；失败不缓存。构造器和转换处理器在状态锁外执行，创建中同名递归/并发返回WouldBlock，忘记缓存期间的旧创建不回填。复用现有HashManager模式，无新增依赖/平行管理器。PHP闭包绑定this与容器参数转换为显式&ImageManager；闭包Send+Sync+static，Weak容器避免服务环，独立管理器getContainer为None。这些是具体适配，非逐字签名等价。

setContainer按上游只改后续解析容器，保留原config与已解析driver；同时修复fromStorage/fromUrl过早捕获磁盘/HTTP工厂，改为首次加载解析当时容器，成功来源仍缓存一次。File/Path及借用流的容器替换与惰性流边界继续登记。已读固定官方images章节、ImageManagerTest和ImageTest并保存来源摘要；统一JSON新增17个管理器入口及每个官方小节裁决，不用本批局部修复关闭整个Image。

PHP8.5.12实际固定ImageManager/Manager与容器：验证创建/覆盖/缓存/forget/失败重试、config保持、容器切换及Storage/URL来源；Driver/Storage为明确桩，URL为真实HttpFactory fake，未跑PHP原生像素。最初依赖缺Guzzle Promise，复用已有php-sink-reference Guzzle7.10后复验通过。Rust图片27项通过，包括真实multipart、原生像素、两个容器的真实磁盘与HTTP fake源；另在Provider::boot通过Image Facade登记thumbnail，以images.default选中，经默认应用正常HTTP并发/重复请求确认两应用隔离及惰性缓存。严格workspace/all-targets Clippy、fmt及三语构建、12组浏览器和6组导航通过。导航首次因协作磁盘清理移除dist报ENOENT；复建后重跑通过，不将失败批记为通过。

证据在target/tmp/framework-parity-20261122/：images-manager-final.log、image-manager-sources-reference-second.json/.log、image-manager-source.json、reference/image-official-sources.json、clippy-image-manager-final.log、fmt-image-manager-final.log及docs-browser-image-manager-final.log、docs-{build,scope}-image-manager-recovered.log。随后已实现Driver::ensureRequirementsAreMet默认钩子：创建后、处理器前在状态锁外调用，失败原错误传播且不缓存，缓存命中不重复检查，forget后重新检查。PHP固定Manager次序对照与Rust回归通过，最终组合图片28项；严格Clippy/fmt/三语与本任务快照一致性均通过，证据见上述最终组合日志及image-requirements-reference.json。协作错误转换已进入7136605b6基础提交，最终验收已含该基础。当前仍未完成Image公开直接构造/任意Closure、惰性流、默认driver完整转发、任意存储选项/Conditionable和完整官方示例/后端矩阵；未改数据库/缓存驱动，不重复计其矩阵。用户最新授权审计开发验收，不暂存/提交/推送/发布及不操作开发生产数据；本批保持工作区。

### 分页解析器与视图工厂（2026-11-23）

C39按固定AbstractPaginator、AbstractCursorPaginator及PaginationState核对，实际联网比较六个固定分页源码与本地参考逐字一致；v0.x只有第三方sea-orm分页器，无可复用的当前框架入口。应用容器登记PaginationState保存路径、页码、查询、游标和视图工厂回调，Paginator与LengthAwarePaginator共享偏移分页解析状态，CursorPaginator共享视图工厂并持独立游标回调。回调取Arc后释放锁再执行，支持重入；不使用进程级可变全局。

Links实际接入resolveCurrentPath/resolveCurrentPage/resolveCurrentCursor；查询构建器、模型、关联和手工分页共用现有Links，无新增查询引擎。显式页码、游标和路径优先。withQueryString在调用时求值，按上游覆盖既有同名appends并排除分页位置参数，不再读取构造时冻结的URI副本。

视图替换验收发现Factory::make返回的View未绑定创建它的Factory，导致最终重新使用默认工厂；本批在创建时保留原工厂，并使HTTP响应渲染同样优先使用该绑定。同步视图契约渲染、实际HTTP返回、工厂错误传播及应用隔离均纳入回归。实际Route::get返回Result<View,HttpError>暴露缺失响应适配，已让View接入既有Responsable链，移除重复的专用闭包适配，直接/异步/可失败视图统一消费；不借此新增平行错误转换。没有通过把测试改成直接factory.render来绕过公开View/分页入口。

PHP8.5.12实际执行固定分页类的默认值、跨子类共享回调、同名覆盖、两次动态查询求值、游标和共享视图工厂，保存pagination-resolvers-reference.json。视图工厂PHP对照为对象身份桩，没有执行PHP模板渲染；Rust另外以不同目录同名模板及实际HTTP响应核对替换生效。脚本只保留target/tmp，普通Rust回归读取跟踪的reference/pagination-resolvers.json。

PostgreSQL18.7、MySQL8.4.13在隔离容器中开启必需连接校验，实际分页各1项通过，容器已回收。SQLite及分页/Blade/视图原有回归34项通过；随后补充显式页码/游标/路径不调用解析器的实际入口回归，分页最终9项通过。旧分页夹具使用locale参数专门验证翻译器区域回退，现行HTTP候选校验会提前拒绝未配置的zh-TW；在该夹具显式设置app.locale_query_parameter=null隔离职责，保留原有回退断言。根应用HTTP16项、欢迎页34项通过；严格workspace/all-targets Clippy、fmt、三语站点构建及根路径/子路径浏览器与导航检查通过。不能关闭完整Pagination类型。保留具体差异：页码为u64且回调静态Fn；查询为字符串键值对，未支持PHP动态string/array/null回调返回与嵌套值；默认页码/游标来源仍为URI查询，不读取POST/JSON输入；整数字符串校验未完全等价FILTER_VALIDATE_INT；默认路径仍为相对路径；Abstract类型继承入口和其他公开方法须继续逐项裁决。临时验收快照先暴露新旧View依赖组合错误，已按47e48890e06a08026f28405310b23180eeb1acca全部已提交源码统一并覆盖本批文件，未混入协作者WIP；失败日志保留。共享view/mod.rs、factory.rs、pagination/views.rs与pagination_state.rs使用本批验收内容按差异暂存，工作区中的并行错误转换及ViewObject扩展改动保留。证据为pagination-resolvers-{reference.json,postgres.log,mysql.log}、pagination-source-verification.json、pagination-view-accepted.log、pagination-options-final.log、pagination-http-welcome-final.log、clippy-pagination-options-final.log、fmt-pagination-options-final.log与docs-{build,browser,scope}-pagination-final.log。

### 分页空查询与整数字符串边界（2026-11-23）

在6ff17cf0d之后继续修复C39两项具体差异。queryStringResolver允许原有Vec或Option<Vec>返回，显式None与空列表都不回退到请求查询或默认参数；resolveQueryString仍区分None/空数组，withQueryString保留已追加值。默认页码来源复用已有support::input_scalars::valid_integer及integer，不新增解析引擎；拒绝前导零/负数/零/浮点与指数文本/64位溢出，保留固定过滤规则所允许的空白和正号。

PHP8.5.12以固定PaginationState真实绑定Http Request输入，实际运行18组字符串，并对照空查询回调与默认值；依赖使用现有php-testing-reference中的Symfony HttpFoundation7.4.0。最初使用不含HttpFoundation的php-reference失败，原始日志保留，最终使用正确依赖重新运行；没有用测试桩替代Request输入。普通Rust测试读取更新的reference/pagination-resolvers.json，在实际HTTP入口逐组核对，并并发运行None/空列表/默认请求三个应用验证来源抑制与隔离。

本地分页11项（含18组实际HTTP输入与两类回调）及PostgreSQL/MySQL隔离实际查询各1项通过；严格workspace/all-targets Clippy及fmt通过。三语站点构建、根路径/子路径浏览器和导航检查全部通过。本批不重复计入前批HTTP/欢迎页/独立视图测试；没有关闭默认POST/JSON输入、动态string/嵌套query、Abstract继承入口和完整Pagination逐项复核。证据目录仍为target/tmp/framework-parity-20261122/，使用pagination-boundaries-{reference-accepted.json,reference-accepted.log,final.log,postgres.log,mysql.log}、clippy-pagination-boundaries.log、fmt-pagination-boundaries.log与docs-{build,browser,scope}-pagination-boundaries.log。

## 当前实施与验收（2026-11-22）

本节记录正在实施的事实，不能将清单登记或API出现当作全部完成。源码基线为b214e46be及实时WIP；协作者SetLocale实例回调与其三语正文、规范和验收记录保留。本批未操作开发数据或Git索引。

- C01补JsonSchema类型层、工厂与Deserializer；固定PHP8.5.12执行39组对照，Rust6项通过。静态/实例工厂、Result和128层栈深度保护是明确Rust适配，完整边界继续裁决。MIT来源纳入既有THIRD_PARTY_NOTICES；golden生成脚本纳入测试reference。
- C02/C03补有序MessageBag及真正ViewErrorBag，named/default bag、session flash与View共享错误已接通，5项消息袋及相关验证/HTTP回归通过。C03的PHP稀疏/关联内层键、递归数组merge和JSON flags仍未处理。
- C28补五项URL资源与origin/default接口，含清除CDN、显式协议、子路径、实例隔离；urls6项通过。Facade服务的可变来源配置契约和输入防护差异继续核对。
- C32进程顺序/负向/零执行断言已补，15项通过含断言反例。assertRan/assertRanTimes/assertDidntRun已改为记录与Option结果双参数，factory返回&Self；typed闭包替代动态匹配，失败记录职责仍需核对。
- C33邮件实例清理、C42哈希默认参数setter、C50会话配置查询已补；对应manager2项/hash9项通过，完整历史行为回归仍按清单推进。Session配置为装配快照，不声称可实时读取后续Config修改。
- C34补可替换Selector与getLoader，2项选择器及6项Blade通过；实际临时文件Loader读取追加用例通过。C45只补Response状态Builder（authorization4项通过），Gate策略发现相关接口未完成。C49只补getChannels，真实写入/懒解析/快照已验收，logging15项在短项目内TMPDIR通过；原长路径3项Unix socket失败保留。底层logger适配待裁决。
- C40在既有trait补forceRelease/currentOwner/restoreLock原名，不造新锁引擎；实际PostgreSQL18.7/MySQL8.4.13/SQLite/Redis8.10.3/file矩阵通过，含争抢/等待/所有者/恢复/强制释放/过期，welcome11项通过；真实跨进程file争抢/错误owner/restoreLock释放/重获已在file-lock-cross-process.log通过。

- C09补运行期值/规则/消息/属性/值名/译器及typed异常工厂；6项mutation含4组真实固定PHP操作序列通过，上传标量替换移除旧文件引用，真实HTTP自定义400与普通422隔离通过。getRules已应用Precognition展开字段过滤。getRules读取时展开、变更后显式重验和typed异常替代PHP类名为明确Rust适配；扩展/replacer及全生命周期仍开放。
- C53的withinTransaction改为仅配置，then/thenReturn触发连接解析及事务；显式Transaction上下文贯穿阶段/终点，finally在提交/回滚后及恐慌/取消时执行一次。SQLite/PostgreSQL18/MySQL8.4实际成功/SQL错误/取消/嵌套复用通过；新增默认连接及缺失连接finally在SQLite复验。当前mutation-pipeline-second.log共40项通过、1浏览器专项未执行；clippy-mutation-pipeline.log严格workspace/all-targets通过，fmt及三语build通过。先前Precognition键排序预期不符已修，失败日志保留；via/setContainer等动态职责仍继续裁决。

- C08在现有执行器内补Factory的extend/extendImplicit/extendDependent/replacer/resolver、trait/Facade及实例单项/复数注册；工厂快照和resolver无锁执行保留实例隔离。include/excludeUnvalidatedArrayKeys及公开策略已生效，修正原投影对任意父数组过宽的裁剪，现只裁无参数array/list且有子声明的父字段；validated/safe随策略即时重算。自定义replacer接管规则参数替换，不先执行:min等内置替换。extensions-fifth.log55项通过，含92组真实PHP扩展、16组数组策略、typed min/dyn Factory、真实HTTP两应用并发隔离；既有25499组Validator/199属性/4mutation保持通过。严格Clippy、fmt、三语build/browser/scope均通过。precognition-browser-extensions.log补验官方助手2.0.0在Chromium153真实成功/拒绝/提交/上传/省略文件通过。回调只读/Option/Result、拥有型resolver及动态Class@method/子类边界明确；通用:index等占位符、全typed输入域与完整API继续裁决。
- 该批构建再次触发32GB停线，guard安全停构建后取得10个Cargo profile锁并保留inode，清除本项目全部编译内容和docs dist，保留源码、WIP、日志、下载、独立交付文件及数据。实测清理前36.351328256GB可用，清理后94.875521024GB，净释放58.524192768GB；停止构建后的清理前实测与触发瞬间不同，均按日志记录，不混写。证据extensions-first.log及disk-cleanup-extensions.json；继续保留正常增量/并发与复用缓存。

- C11/C12补状态、头缺失、正文/文本/顺序/负向、JSON子集/片段/缺失/路径/批量/严格结构等断言。test-response-json-expanded.log中3035组真实正文/实体、60组允许标签和4064组JSON固定PHP+PHPUnit12.5.8对照通过，含7HTTP/2字符串/6断言测试。共享去标签改为固定PHP状态机，修正HTML401 lang/rang，不用正则或HTML5表冒充HTML401；旧Stringable属性中>保留预期已用实际PHP纠正。动态callback/完整混合排序/深度保护等输入域仍开放。
- C13追加具名Session错误包、闪存输入、valid/invalid与JSON错误消息；2128组真实Store/PHPUnit参考已生成，当前验收进行中。C15补按TestApp实例的ResponseCaptureOptions/withResponseCapture，保留1MiB/5秒默认保护；新增大小/时间/取消/恢复测试待验。启用Session暴露相对URL未补origin的真实测试入口问题，已按MakesHttpRequests复用应用URL生成器准备地址；夹具只对自己的fixture端点显式CSRF例外。未以首轮419/500或测试未运行计通过。
- 正文构建触发停线后安全清理11个profile，保留Cargo锁inode与源码/日志/下载/数据。disk-cleanup-content.json实测可用31.815520256GB至95.333986304GB，净释放63.518466048GB；继续使用正常增量与并发。

- C11–C15当前追加验收：89项HTTP/request/strings/view/time回归通过，后增地址专项与metadata7项通过。2128组真实Session对照与跨请求闪存生命周期、3项大小/超时/取消恢复测试已验；原始视图/creator/composer、签名路由/上一页、流及文件、Cookie live clock、17组真实PHP编码参考通过。修复响应头忽略大小写和包含断言。严格workspace/all-targets Clippy及三语build/browser/scope通过；后续Query不在该Clippy快照。动态参数/混合JSON排序/完整Cookie与下载边界仍继续裁决，全任务未完成。日志test-response-metadata-fifth.log、test-response-origins-second.log、clippy-testing-second.log和docs-*-testing.log。

证据统一在`target/tmp/framework-parity-20261122/`。`regression-current.log`共86项通过，`translation-selectors.log`另8项通过；`clippy-third.log`为该快照workspace/all-targets严格Clippy通过，之后译器/日志等改动仍须重新运行。三语内容、站点构建、12项页面组合及`/`、`/docs/`完整导航通过；后续追加正文同样重验。初次Clippy的type_complexity与needless_borrow已修，第二次查出welcome旧MessageBag调用已修；保留各失败日志，不掩盖。

构建使用项目内隔离源码、TMPDIR与空闲的welcome-locale工作流Cargo缓存，不复制缓存、不禁用增量、不限并发。Clippy期间触及32GB停线，guarded_run安全停构建后确认无Cargo进程，取得10个profile排他锁并保留inode，清除本项目全部编译内容与文档dist/cache；实测从31.952089088GB可用恢复92.411977728GB，净释放60.459888640GB（见disk-cleanup.json）。历史日志、源码、WIP、下载和数据保留。已证实快照路径/profile变体与多缓存叠加增长，临时guard只停止并不会替代理执行清理；Q03完整入口修复尚未完成。

- C04补Lottery胜负回调、强制结果/sequence/reset与异步scope；5项Lottery、7项异常报告及9组固定PHP对照通过。chooseTimes、typed回调、同步线程/异步任务作用域、非有限概率拒绝和异步scope外静态控制拒绝是明确适配。
- C07的77条原缺失字符串规则均已接入。199组属性方法、25,499组完整固定PHP Validator对照及41项定向测试通过，含真实multipart排除/文件KB比较、三时区冻结时钟及真实DNS A/AAAA/NXDOMAIN/SERVFAIL/超时/取消恢复。当前快照严格Clippy、fmt、三语构建、12浏览器组合及双前缀全部导航通过，证据validation-77-second.log、clippy-validation-77-final.log及docs-*-validation-77.log。
- 日期规则复用Calendar；timezone元数据由同一固定IANA2025b/PHP8.5.0生成器提取canonical与国家信息，PHP8.5.12的2026.5库598标识分组对照全部一致，不升级运行期时区数据。DNS采用成熟Hickory0.25.2的真实传输层，避免高层localhost合成/hosts查询冒充DNS记录。fakeDnsLookups为验证器实例开关，setDnsResolver提供服务器/超时/重试配置；不声明PHP全局静态、缓存或所有特殊域名语义已等价。
- 失败回归修正数值分类实际每条规则重置、浮点消息与null同型大小、主机字符串0的PHP假值、DNS本地合成结果误通过。保留全部失败日志；新增psr/container2.0.2等真实PHP依赖的source refs见统一数据。原77名称有实现不等于整个C07完成：既有/typed规则矩阵、动态PHP输入、特殊DNS/IDNA及JSON表达等继续审计；输入预算、JSON低于128层、指数±1000和Result适配仍明确保留。

Q02全部声明/类型/模块/19包裁决、余下基础组件、Validation其余规则、Testing/Query/ORM、真实流式sink与Reverb signin等仍按下方依赖顺序实施；本节不是最终交付结论。

## 模型保存删除变体验收（2026-11-23）

C24 已补 `saveOrFail`、`updateOrFail`、`updateQuietly`、`deleteOrFail`、`saveOrIgnore`，复用现有保存引擎、模型连接事务和驱动 `insertOrIgnoreReturning`。22组真实固定 PHP/PDO SQLite 参考覆盖成功、空模型、不存在模型、保存/创建/更新/删除取消、唯一冲突、保存/删除后监听器失败、quiet、忽略冲突与事件修改。SQLite、独立 PostgreSQL 18.7、MySQL 8.4.13 各1项集成通过，另测任务取消后数据库与审计写入回滚。MySQL/SQL Server 的忽略插入 RETURNING 按固定 Grammar 明确不支持；MySQL 验证 Unsupported，不称22组全部支持。

真实对照发现原实现提前同步 original：保存后监听器失败会错误清除 dirty，成功监听器修改却保留为 dirty。红测试 `model-write-original-red.log` 复现；修复为保存后事件/owner touch成功才从最终实例属性同步，22组版本通过。普通模型与事件5项回归通过，其中旧MySQL缺变量早退不计真实数据库；关系6项在 `RUST_MIN_STACK=16777216` 下通过，默认线程栈曾溢出（`model-write-final.log`），只证明增栈可通过，默认栈原因仍需定位，不掩盖为原环境通过。

`fmt-model-write.log`、`clippy-model-write.log`、`docs-{build,browser,scope}-model-write.log` 均通过，包含严格workspace/all-targets Clippy、三语构建、12页面组合与双前缀全部导航。证据及隔离驱动位于 `target/tmp/framework-parity-20261122/`；源码参考固定 Framework v13.40.0 的 Model.php，来源及许可沿用既有记录。新联网读取仍为空，未宣称额外联网核实。真实PHP参考补用 serializable-closure v2.0.10 测试依赖，Composer报告该包6项advisory，仅用于隔离参考工具，不将其声明为已通过安全审计。

后续已解除默认栈问题：只将忽略插入的驱动 Future 装箱，避免它扩大普通 save 的状态体；`model-write-boxed.log` 同一关系6项在默认线程栈通过，写入1项及隔离PG/MySQL重验通过，无需设置 RUST_MIN_STACK。`clippy-model-write-boxed-clean.log` 与 fmt通过。初轮全量复验混入协作者尚未完成的语言配置类型/格式错误，已在独立快照使用HEAD加本批修复验收，未修改其工作区；失败日志保留。此结果覆盖此前“默认栈仍待定位”的限制。

Rust通过 `saveInTransaction`/`deleteInTransaction` hook执行事务变体；已有外层事务显式传入，未实现PHP环境式事务或动态save覆盖及options数组。模型内存状态不会因数据库回滚自动复原，符合实测参考。C20/C21/C23及其他未完成任务继续实施，此处不是全任务完成结论。

## 模型作用域与查询构造器验收（2026-11-23）

C21已实现 `withGlobalScope`、`withoutGlobalScopesExcept`、`removedScopes`、`applyScopes`、`getQuery`、`setQuery`、`getEagerLoads`、`setEagerLoads`，增加 `Scope::extend` 注册钩子和 `Model::newEloquentBuilder` 默认查询工厂。采用现有 Scope/Conditions/EagerLoads，不引入依赖或第二套查询器。注册表按顺序覆盖同名项，移除历史保留顺序/重复，清空后新增与移除后重注册可生效；软删除成为公开 `SoftDeletingScope` 并使用同一注册/移除路径。Rust类型名通过 `std::any::type_name` 引用，无PHP类名别名。

23组真实固定PHP/PDO SQLite参考覆盖默认/覆盖/移除/仅保留/OR保护、软删除、查询替换、未应用及重复应用作用域、预加载替换与关系模型隔离。SQLite、独立PG18.7、MySQL8.4.13各1项集成通过，另验证工厂公开消费、extend/apply时机、错误恢复及并发查询隔离。相关事件/主键181参考/模型/聚合/写入12项，默认栈关系6项、factory/force-fill/路由9项通过；旧MySQL缺变量早退不算真实库。首轮测试夹具签名/关系输出类型错误已修，日志保留；登记表堆存放后关系回归默认栈通过。fmt、严格workspace/all-targets Clippy、三语build/12页面组合/双前缀全导航通过，日志 `scopes-{fourth,third,regression,postgres,mysql}.log`、`clippy-scopes.log`、`fmt-scopes.log`、`docs-*-scopes.log`。

来源为固定Framework v13.40.0 Builder.php/SoftDeletingScope.php；本地旧版v0.x的Model元数据与Query使用不同SeaQuery装配，查阅后未直接搬入。联网raw读取仍为空，采用既有固定源码与真实PHP oracle，不宣称新增联网验证。`getQuery`/`applyScopes`用消费所有权代替PHP共享对象/隐式克隆，工厂返回框架typed Builder而非任意运行期派生类；应用额外方法用Rust trait/wrapper，文档已明确。动态Model静态scope注册/宏等全域不据此冒称完成。C20分类bindings独立未实现，此批未依赖其公开API，未把依赖状态改成已交付。

## 严格属性与关联更新时间（2026-11-23）

C23补 shouldBeStrict、三项prevent策略、丢弃/缺失处理钩子及 withoutTouching/withoutTouchingOn/isIgnoringTouch，沿用应用容器、现有属性转换、模型水合与关联touch路径。严格配置按应用和模型类型隔离，显式传入app；类型化钩子替代PHP共享静态回调。原生/枚举缺失读取、访问器、SQL NULL、新建/最近创建实例及处理器返回值按固定源码执行。getAttribute/getRawOriginal保留原始Option低层接口；严格读取使用getAttributeValue/getEnum，这些签名与静态配置差异不称为字面1:1。多模型水合在Retrieved之后记录lazy策略快照，单模型不自动设置，已水合实例保留原策略。

真实PHP8.5.12/PDO SQLite生成51项参考，50项对应一致行为，1项记录有意差异：同类型嵌套withoutTouching的固定上游结果为[true,true,false,false]，Rust恢复外层作用域为[true,true,true,false]。任务局部上下文在Future轮询时继承，并在成功、Err、panic、取消后恢复；并发任务不串扰。抑制的是目标模型关联时间戳，仍保存子模型并派发owner Saved及遍历后续关联。此项修复式适配已明确保留，不能把C23记成全部行为相同。

批量fill按字段顺序执行；后续setter失败保留前面成功赋值，四份旧模型/强制填充/哈希/加密测试原有整次回滚断言已按真实PHP参考纠正，单个setter失败原子性仍验。最终5目标13项通过，其中无变量的MySQL专项目标早退不计真实库；此前其余事件/factory/主键181参考/多态/关系默认线程栈/路由/作用域/写入回归已通过。SQLite、隔离PostgreSQL18.7、MySQL8.4.13各实际执行严格策略与touch集成；MySQL另实际通过模型完整持久化、哈希、加密及HTTP forceFill四项。fmt、workspace/all-targets严格Clippy、三语build/browser/scope通过；第三方imgalifier-avif既有cfg警告不等于依赖安全审计通过。首轮旧断言失败已保留日志，未冒称通过。

来源：固定Framework13.40.0 Model.php/HasAttributes.php/Builder.php、既有转换与事件实现；旧版v0.x元数据/SeaQuery装配不同未直接搬入。联网raw依然无内容，采用现有固定源码与真实PHP oracle，不宣称新增联网验证。源码/参考见tests/eloquent_strictness.rs与tests/reference/eloquent-strictness.php/json；证据位于target/tmp/framework-parity-20261122/strict-{eighth,sixth,postgres,mysql,mysql-models}.log、strict-reference-final.json、fmt-strict.log、clippy-strict.log及docs-*-strict.log。C20及更广泛公开API裁决仍未完成。

## Query 分类绑定（2026-11-23）

C20补 getRawBindings/setBindings/addBinding/mergeBindings，保留九类顺序，复用现有AST、Grammar和参数执行器。手动变更记录已有自动绑定前缀，后续条件继续追加，select/reorder清空对应类别；来源替换保留已有from绑定。HAVING嵌套将手动绑定带入条件组，子查询在嵌入时保留最终绑定，快照深拷贝变更；分页计数暂时移除排序绑定后恢复。普通update/delete与PostgreSQL updateFrom按实际SQL位置取绑定；updateFrom拆分来源与连接条件，覆盖含参数子查询及原WHERE。没有拼接不可信值或建立第二套查询器。

真实PHP8.5.12按固定v13.40.0编译SQLite/PG/MySQL共93组SQL、九类原始绑定、展平绑定及错误参考，全量对照通过。SQLite实际验证投影/where/having/union、注入文本、聚合、计数排序恢复、groupLimit、update/delete及beforeQuery快照；PG18.7/MySQL8.4.13独立库实际执行同一用例，PG另覆盖updateFrom。三库各3项既有查询实际回归通过，PG无类型编码专项显式执行通过；主机原22查询/18写入/4查询对照通过，1项PG专项ignored不冒称主机执行。原MySQL专项无连接早退不计实际库。关系6项默认线程栈、scope/strict各1项及新绑定2项通过。新增状态最初触发关系栈溢出，改为按需堆存放groupLimit状态后默认栈全部恢复，没有调大线程栈；失败日志保留。最终fmt、workspace/all-targets严格Clippy、三语build/12页面组合/双前缀全部导航通过。

明确差异：接口用消费所有权与Result、Option类别和BindingValues/Value表达，非PHP任意动态输入；类别读取会校验相关SQL结构。getRawBindings保留原逻辑类别，现有groupLimit不会像上游toSql那样改写类别/offset，getBindings返回实际窗口排序及绑定数值限额。数值限额占位而非上游直接内联，以及PG updateFrom参数按真实SQL位置重排均保留为已有执行适配，不称字面1:1。无占位符的手动绑定属于调用方错误；未覆盖全部无效查询组合、其他数据库版本/SQLServer实际驱动与所有公开API，不据此关闭全Query或全框架。

来源为固定Builder.php:4695–4810、Grammar/PostgresGrammar、现有AST/写入/分页。旧版v0.x同路径builder使用SeaQuery/共享QueryState/get_bindings，无这四项分类API，未搬入旧锁与状态架构。联网raw仍无内容，采用本地固定源码与真正PHP oracle。参考tests/reference/query-bindings.php/json；证据target/tmp/framework-parity-20261122/bindings-{second,sixth,eighth,postgres-final,mysql-final}.log、clippy-bindings-final.log、fmt-bindings-final.log及docs-*-bindings.log。C23已本地提交7aba9cc19；其他剩余继续，未推送。

本批再次触及32GB停线，通知相关开发对话暂停新增构建后，核对无Cargo/rustc进程并持13个profile排他锁清理全部项目编译与docs dist，保留锁inode、源码/WIP/日志/依赖下载/数据。实测可用31,797,075,968→135,643,385,856字节，净释放103,846,309,888字节；证据disk-cleanup-bindings.json。清理后通知恢复并沿用正常增量/并发，未关闭用户应用。

## 目标与依据

按固定上游逐项补齐可实现的目录、命名、公开接口、默认值、装配顺序、生命周期和错误行为。Rust 必要适配与用户确认的额外功能单独登记，保留可追溯的差异；不能把这些差异删除后称为完成，也不能将其算作字面 1:1。

- 输入：[全仓审计](#historical-audit)、[审计快照（audit_snapshot）](framework-parity-data-2026-11-22.json)、[固定基线](laravel-rebuild-baseline.md)、[项目规范](../conventions.md)、[当前交接](../current.md)、[待办](../todo.md)。旧审计只代表当时的源码。
- Framework：v13.40.0，`1449bf241017087fbd38c118ecaabef3f6797fdc`；应用骨架：v13.11.0，`06d016a364a37430eec9cbc52209adce3d7667ce`；文档：`960eedf0911155ad16326ade49c0ea5d18eda0b8`。不得自动升级比较基线。
- 原审计本地 HEAD：`d4a40d7f46e708e6e2b12dee3033148042984638`，当时另有配置、语言、Blade、欢迎页等在途修改。当前HEAD已为 `8277bdb4a4d8a5156780ea8fc959a140d7bc56c6`，且有middleware与三语正文／测试在途修改。执行前重新核对实时HEAD、全部WIP和占用进程，保留协作者修改。
- 输入包含 54 组 C 差异、188 行选定方法缺口、77 项缺失字符串规则、14 项 R 适配、24 项 X 扩展、19 项 E 生态边界；10550 处公开方法声明中，10229 行尚待契约裁决。另有类型、helper、文档边界线索。各数字有交叉，不相加为缺陷数或对齐百分比。
- 该审计是全仓静态清点与选定契约复核，尚非全量语义认证。方法名出现或没出现，都不能直接裁定兼容性。


## 从对话要求到可执行工作

本批审计与计划材料集中在两个文件：本文包含历史审计全文、[26条需求对照](#requirements)、调研依据、开发计划和[核对记录](#plan-review)；[统一任务清单](framework-parity-data-2026-11-22.json)包含116项主任务及77条规则子任务。实施直接接续本文与统一数据，不再保留独立Agent提示词；任务及验收全部完成后统一归档本批材料。数据文件同时保留14张原始审计表和audit_snapshot；work_items共193行，使用item_type区分主任务和规则，parent关联规则所属C07，不能将子项累加为独立缺陷。

116项由C54＋R14＋X24＋E19＋Q5构成，为有交叉的工作分解，不是独立缺陷数。每个C项已经包含具体修改与完成条件；188条方法逐条关联原始表，不能以所在组关闭代替逐方法核对。77条规则逐条有稳定子编号；其余现有规则和typed Rule对象仍按完整规则矩阵核对。

| 补充任务 | 具体执行范围 | 验收条件 |
| --- | --- | --- |
| Q01 当前基线与增量 | 核对HEAD、WIP及自旧快照后的语言、欢迎页、控制器trait、中间件变更；保留原审计，新账本使用当前路径 | 已完成事实／历史结果／当前待验分开；不存在的旧docs/zh_CN锚点只作历史，不用作当前消费证据 |
| Q02 全部候选逐项裁决 | 10550处声明、1651类型、120 helper线索、163文档线索，逐项追踪所属类型与生命周期；覆盖38模块19包，新增问题并入任务 | 原名存在不自动通过；名称缺失不自动缺陷；没有未裁决行才可称本清单核对完成，不能据此推导全部输入语义证明 |
| Q03 构建增长根因 | 核对真实进程／路径、TMPDIR和target对子进程传递、缓存复用、退出与失败收尾、停线和锁；查明能证实的失效入口再改 | 有增长来源与失效链路证据；验证相关入口正常／失败／取消和缓存复用；保持增量／并发，不以重复冷构建或只改规范代替修复 |
| Q04 品牌规范实际落实 | 覆盖源码、注释、提示、Cargo元数据、README、发布和生成模板、三语正文；当前Cargo description仍需逐项裁决 | 自有说明改写，外部包／协议／许可真实保留；同步调用方与生成器，不以关键词零命中验收 |
| Q05 历史决定回归保护 | 标准队列三表、合并迁移、旧辅助机制不恢复；rust-toolchain.toml持续不存在，最低版本与子进程一致 | 新库迁移／回滚／ledger、批次失败重试与链流程实际验证；既有库只交付升级说明，不擅删数据或改迁移账本 |

### 当前事实更新

原审计的54组是在旧快照上确认，并非已经对当前HEAD重跑54组。原审计时ViewErrorBag为占位，当前已接通named/default bag，PHP内层稀疏键等仍有差异；sink入口仍为路径参数；其他组先重核具体契约。C38旧语言输出事实已被BCP 47提交替代，但规范化、输入拒绝和上游原样locale行为仍是有意差异，继续保留于结果表。X01及微信／QQ等已有实现和历史本地验收，不应从零再造；真实供应商结果仍未验。

原计划制定时未运行验收；用户随后授权实施，当前实际结果以上方“当前实施与验收”为准。未进行本批Git暂存、提交或推送。

## 复用与调研顺序

每个功能簇先读固定源码及其测试，再按规范检查 `openrust-v0.x` 或已有 Git 引用，最后查官方文档、生态项目和成熟 Rust 库。沿用现有职责和依赖；记录来源版本／提交、采用理由、许可和必要差异。Star 数不能替代契约验证。

固定源码及来源在 `target/tmp/laravel-code-audit-20261121/`。重点参考包括上游 `Support/MessageBag.php`、`Support/ViewErrorBag.php`、`Validation/Concerns/ValidatesAttributes.php`、`Testing/TestResponse.php`、`Database/Query/Builder.php`、`Http/Client/PendingRequest.php` 及对应测试。对照入口可从[固定 Framework 源码](https://github.com/laravel/framework/tree/1449bf241017087fbd38c118ecaabef3f6797fdc)定位。

本次重做已通过HTTPS实际读取固定Blueprint、PostgresGrammar、应用jobs迁移、PendingRequest、三种SocialiteProviders驱动及EasyWeChat MiniApp源码，具体采用与失败边界见[对话要求与调研记录](#本次实际调研与复用)。实施阶段仍按功能簇补充成熟方案调研，不自动升级基线。

## 必须保留的决定

1. 数据库表／字段／状态值注释使用简短开发者惯例，如“用户表”“用户名”“状态：0开启，1关闭”；含义必须来自真实枚举。沿用迁移 comment API 与可扩展翻译资源，按配置语言写入，不硬编码只有三种语言。迁移文件名、结构与方法尽量保持上游习惯。
2. 微信网站扫码、公众号网页授权、小程序继续统一在 `services.wechat.web`／`official_account`／`mini_app` 下配置；保留已有驱动名与独立小程序 code2session 语义。QQ 保留 `qq`。避免并造第二套登录管理器。
3. [BCP 47 迁移方案](../audits/03-07/locale-bcp47-2026-11-22.md)是较新的用户决定，优先于旧审计的语言标识描述。默认三语 `en`／`zh-Hans`／`zh-Hant`，覆盖资源、公开 API、事件、配置、文档目录／URL、生成部署及自有持久化数据；规范化与浏览器选语分离。`zh-CN` 不等于 `zh-Hans`，不得将地区与文字体系强行合并。该方案已由 `02fdc4ce8` 实施，并有本地验收记录；欢迎页回退后续由 `24563cc34` 修正。当前继续保护该实现，仅对受影响行为复验；其他部署自有数据／旧载荷升级与真实目标／Windows仍单列。不能按旧审计重复迁移或回退公开标签。本轮没有重跑其验收。
4. 公开代码和开发者文档以 OpenRust 为主体，注释及未国际化提示优先简体中文。内部对照资料可注明上游；真实协议、外部标识和许可声明保留。
5. 不恢复 `rust-toolchain.toml`，保留 Cargo `rust-version`，日常显式 Rust 1.94.0。保留正常并发、增量和可复用缓存，不为减小占用全局限并发／关闭增量。
6. 保留功能和数据。可选扩展的表与服务应由所属 Provider 装配；迁出根应用默认迁移须处理已有数据库与迁移账本，不删表或重跑破坏性迁移。`jobs`／`job_batches`／`failed_jobs` 属于正常上游骨架，不因表多而删除。
7. 资源防护不能为了模拟无限输入而直接移除。逐项核对默认值、可配置范围、失败行为和安全代价；仍存在的输入域差异明确登记，不能冒充等价。

## 执行账本与状态

实施者直接复用本文与统一数据：在统一数据文件中的work_items维护任务、状态、实际命令和证据位置，在本文集中记录阶段验收、决定及未完成条件；详细运行日志放项目target/tmp，不逐项新增分散文档，也不覆盖原审计快照。既有已实施事实引用对应提交与原验收，当前未执行的复验保持未验；不预填新实现或通过结果。

每条记录分别保存“与上游的关系”“实现状态”“验收状态”，不因保留扩展或语言适配而自动通过。至少包括：稳定 ID、所属阶段／负责人、上游类型及源码锚点、本地类型及公开消费入口、参数／默认值／返回值／失败与执行时机、裁决及理由、依赖、代码和文档位置、测试名称、实际命令／环境／结果、剩余条件。大表可用 CSV；命令和结果放同主题验收记录，不复制整份源码。

状态分别使用“待复核、待实现、实现中、待验收、验收通过、Rust适配、保留扩展、不适用、外部阻塞”。后三类差异必须有依据；外部阻塞不算验收通过，Rust适配与保留扩展不称字面 1:1。确认组关联行也要核对具体契约，不能仅因归组就整体通过。

## 阶段与依赖

以下是本计划的执行顺序，并非声称各功能均未实现；已有实现先复核再补缺口。P1／P2 沿用审计处理优先级，不表示实测事故级别。

| 阶段 | 工作内容 | 依赖及完成条件 |
| --- | --- | --- |
| S0 基线与逐项裁决 | 核对当前 WIP、固定来源、旧修复；建立 C/R/X/E、38 个核心模块和19个包账本。逐行核对全部方法、类型、helper、文档线索，并将新缺口拆成稳定任务 | 先完成基线与账本，再随每批实现持续裁决；名称相同也检查所属类型、签名和时机。10229 行待裁决、2948 行名称候选及其余映射均有明确去向，不能只做54组 |
| S1 基础契约 | JsonSchema 类型工厂与还原、ViewErrorBag、MessageBag、Lottery、宏支持矩阵、Concurrency／Pipeline 生命周期 | S0；先建立可公开消费的真实类型，再补调用端。PHP 动态行为逐项映射，禁止空类型／常量返回／静默 no-op |
| S2 校验与测试工具 | 全规则清点、Factory／Validator 扩展、TestResponse 与 Process fake 断言、捕获策略 | S1 错误包完成后处理会话／验证断言；77条逐项实现及测试，其余已存在规则也核对语义。保留已修复的数值、regex、相对签名等行为 |
| S3 数据与分页 | Query、Eloquent、绑定、关系、事务、严格模式与分页 resolver | S0/S1；共享 SQL 行为通过三库实际执行；不以生成 SQL 相似替代实际绑定、结果和事务验证 |
| S4A HTTP与文件 | Client 配置和流式 sink、Request／URL resolver、请求限制、File／Storage、Image | S0；sink 优先按P1实施。文件中断／句柄／大响应、非法路径和图像资源边界验证 |
| S4B 身份与状态 | Gate／Guard／AuthManager、SessionManager、Cache Lock／RateLimiter、Hash 参数和资源上限 | S0/S1/S3相关能力；跨请求／任务隔离、并发锁、异常恢复与失败路径均验证 |
| S4C 消息与服务 | Events、Queue failed providers、Bus Queueable、Mail、Translation、Notifications、Log | S0及相关S3/S4B；事务后投递、失败驱动、缓存清理、解析顺序等通过真实公开入口验证；语言改动接续BCP 47方案 |
| S5 协议与包 | 优先完成 Reverb signin；为19个包逐一固定参考和映射接口、装配、驱动、命令、默认值、生命周期与错误 | 相关核心依赖先满足；包实现者可直接修改必需核心代码。不能用framework方法表代替包审计 |
| S6 扩展与默认应用 | 执行X清单处置，保护已实施BCP 47并处理剩余影响；梳理默认Provider／迁移／配置／生成应用 | 复核语言既有实现／验收与实际剩余升级条件；不把已完成本地迁移重复列待实现，不擅改实际数据。可选扩展独立启用，既有业务能力继续可用 |
| S7 生态边界 | 按E清单裁决核心／可选包／PHP工具职责；形成有范围的实施任务或明确替代／暂不提供边界 | 先完成基础核心依赖；优先资源构建／前端联通与Prompts，其他按实际需求立项，不为同名创建空包 |
| S8 集成与交付核对 | 重验受影响生成应用、正式入口、全feature组合、文档及最终差异表；核对所有账本行 | 所有内部可执行任务闭环；真实服务／Windows条件不足继续单列。没有未裁决行才可称本轮清单裁决完成，有限测试不等于所有输入语义证明 |

S4A／S4B／S4C 是范围划分，不自动授权多Agent并行；单Agent按依赖连续处理。有外部阻塞时登记条件，继续可独立完成的项目。

### C清单分派

原问题、188行方法明细和证据分别保留在[差异表（audit_tables.confirmed_differences）](framework-parity-data-2026-11-22.json)、[方法表（audit_tables.confirmed_api_gaps）](framework-parity-data-2026-11-22.json)及[规则表（audit_tables.validation_rules）](framework-parity-data-2026-11-22.json)。下表每个C编号只设一个主归属；跨阶段依赖不重复计完成。

| 编号／阶段 | 具体修改要求 | 完成条件 |
| --- | --- | --- |
| C01／S1 | 补齐JsonSchema工厂、类型层次、组合类型、约束、序列化及反序列化；沿固定类型与原名导出，不只补anyOf名字 | 逐类型公开构造与JSON往返；组合／必填／默认／非法Schema及错误传播对照上游；新测试目标由实施者真实创建后记录 |
| C02／S1 | 将ViewErrorBag占位改成具名MessageBag集合，实现hasBag/getBag/getBags/put/count及上游默认bag职责 | 默认和自定义bag、空bag、覆盖、缺bag、视图及Session真实消费；错误输入和恢复，不能只测构造成功 |
| C03／S1 | 补MessageBag完整key/format、keys/merge/has/hasAny/all/unique/forget及格式化行为，保留可表达的原名 | 重复消息、通配key、空集合、首条／全量格式、合并顺序、删除和序列化；ViewErrorBag与校验消费不回退 |
| C04／S1 | 补winner/loser回调、alwaysWin/alwaysLose/fix/sequence测试控制，核对静态控制作用域 | 概率两分支、回调返回、序列耗尽、嵌套与异常复位、并行测试不串扰；不能让测试控制泄漏请求 |
| C05／S1 | 逐类列Macroable目标、注册／替换／清理／查询／调用映射；先复用现有注册机制，动态PHP调用记录typed入口 | 每个目标类单独公开消费、未知宏失败、冲突替换、清理和请求隔离；ResponseFactory支持不能替全部类作证 |
| C06／S1 | 核对process/sync和fork驱动职责；复用Registry与序列化任务，明确闭包／平台边界，可实现生命周期继续补齐 | 任务正常／异常／伪造输出／取消、延后执行、注册缺失、子进程清理及不支持驱动显式失败 |
| C07／S2 | 逐条处理77条缺失字符串规则，复核其余34条及typed规则对象；接入现有parser/validator/消息，不造第二套规则引擎 | 每规则正反例、缺失/null/空串/类型转换、参数和数组通配、依赖规则、大小／文件／日期／DB／网络；外部条件不足不能跳过后算通过 |
| C08／S2 | 补Factory隐式／依赖规则注册、扩展、消息replacer和unvalidated array keys策略原名入口，接入现有Validator | 自定义普通/隐式/依赖规则真实执行、嵌套数组键排除、替换器次序、错误规则和跨验证器隔离 |
| C09／S2 | 补Validator运行期值／规则／译器／异常重设及其缓存失效职责，参数与返回参照所属类型 | 修改前后再次执行、错误包与validated结果刷新、stop/bail、异常类型及错误消息，不能返回旧缓存 |
| C10／S2 | 盘点字段／路径／展开／输入／深度／匹配／规则数限额的来源，评估现有配置入口；逐项记录与上游不同输入域 | 每限额边界-1/边界/边界+1、畸形输入和配置覆盖；保留防护，未等价边界明确列出 |
| C11／S2 | 补正文／文本／顺序／否定及client/server error等TestResponse原名断言，核对HTML转义与文本提取 | 每断言正确值通过且错误值失败，文本与原始HTML区别、顺序和状态边界；失配输出有诊断 |
| C12／S2 | 补JSON匹配／count／fragment／missing／path集合／严格结构断言，不以ExactJson替代其余语义 | 对象／数组／嵌套路径／类型／顺序／缺键／null与严格结构，每项均验证错误值确实失败 |
| C13／S2 | 补Session错误包、闪存输入和valid/invalid断言，使用真实Session与ViewErrorBag | 默认及具名bag、指定字段／消息、old input、valid/invalid相反分支及跨请求消费 |
| C14／S2 | 补redirect route/action、header missing、Cookie过期、view与streamed等断言，沿现有Response生命周期 | 重定向参数／签名、header大小写、Cookie时间／加密、视图数据、流内容及否定断言，不吞流错误 |
| C15／S2 | 核对1MiB/5秒捕获策略与可配置接口，保留真实传输测试入口，typed测试适配独立记录 | 超1MiB正文、长响应、无限流超时取消与可配置覆盖；测试工具限制不误判生产传输行为 |
| C16／S3 | 补fromRaw/joinWhere/leftJoinWhere/rightJoinWhere，区分ON列比较与WHERE值绑定 | 三库实际连接、别名／子查询／原始片段／空与转义值、binding位置；错误SQL如实传播 |
| C17／S3 | 补binary/raw integer/row values与orWhereAll/Any/None等条件入口，按grammar保留原参数与嵌套逻辑 | 三库支持矩阵、空集合、null、布尔分组、二进制与行值、原始整数绑定和注入反例 |
| C18／S3 | 补havingNull/NotNull/NotBetween和嵌套having，保留逻辑分组及参数顺序 | 三库聚合后过滤、null／区间边界／嵌套or、bindings及不支持语法明确失败 |
| C19／S3 | 补随机排序、按ID前后分页、reorderDesc/rawValue/existsOr/doesntExistOr，核对回调执行时机与结果 | 三库空／单行／多行、稳定分页无重漏、前后方向、存在与不存在回调各只执行正确分支 |
| C20／S3 | 补getRawBindings/setBindings/addBinding/mergeBindings；使用现有binding分类与grammar，不拼接不可信值 | join/where/having/union等混合绑定顺序、类别错误、合并、clone隔离及三库实际执行 |
| C21／S3 | 补动态全局scope和Builder替换等可实现职责；模型元数据与typed scope建立所属类型映射 | scope注册／移除／组合、模型隔离、关系查询和自定义Builder公开消费；不以同名元数据替代生命周期 |
| C22／S3 | 补whereKeyNot/orWhereKey/orWhereKeyNot/soleValue/valueOrFail及其返回与失败语义 | 三库单／多主键、字符串键、零行／一行／多行、or分组、错误类别与原结果值 |
| C23／S3 | 补shouldBeStrict与静默属性丢弃／缺属性读取／withoutTouching策略，保留已支持lazy loading防护 | 策略开关、嵌套作用域、异常恢复、属性缺失与关系touch、并发模型或任务不串扰 |
| C24／S3 | 补updateOrFail/updateQuietly/saveOrIgnore/saveOrFail/deleteOrFail等变体，逐项核对事件和事务职责 | 三库成功／唯一冲突／事件取消／SQL失败／事务回滚，quiet不发事件但写入正确，非quiet不漏事件 |
| C25／S3 | 补loadMorphMax/Min/Sum/Avg原名与多态类型分组聚合，复用既有关系加载链 | 多态多类型／空关系／null聚合／条件约束、查询数及三库实际结果，不能退成逐行N+1 |
| C26／S4A | 补withUserAgent/withNtlmAuth/withoutVerifying原名及真实职责；先核对传输库能力，NTLM不能用普通Authorization假代 | 本地服务器捕获User-Agent；受控证书验证开关；NTLM受支持握手或明确真实缺口，不以名字存在宣布支持 |
| C27／S4A | 改sink为传输中分块写入，支持上游路径／资源职责的Rust表达，复用现有HTTP重试／回调链 | 大分块响应可观察边收边写及内存上界、中途断连／超时／取消／磁盘错误／句柄输入，失败文件状态与重试明确 |
| C28／S4A | 补secureAsset/assetFrom/getDefaultParameters/useOrigin/useAssetOrigin；不重开已支持的相对签名 | 协议／主机／子路径／CDN／默认参数覆盖、代理上下文和相对／绝对签名回归 |
| C29／S4A | 补getUserResolver/getRouteResolver/setRouteResolver，沿现有Request身份与路由解析链 | 自定义／默认／缺失resolver、路由参数与用户更换、请求隔离；Request::user仍沿当前正确入口 |
| C30／S4C | 补hasWildcardListeners/setQueueResolver/setTransactionManagerResolver/getRawListeners，保留解析顺序 | 普通／通配监听、注册／清除、注入resolver、事务提交／回滚、队列监听及fake作用域 |
| C31／S4C | 补数字database/file/dynamodb failed providers与配置装配、记录／查询／删除职责；沿失败任务契约 | 三库数字ID存储、文件持久化与损坏／并发写、DynamoDB本地协议和真实权限分别记录；retry/prune/forget实际入口 |
| C32／S2 | 补assertRanInOrder/assertNotRan/assertNothingRan及上游匹配职责，复用Process fake记录 | 命令／参数／执行顺序、零次／多次／负例／嵌套fake恢复；每断言错误时确实失败 |
| C33／S4C | 补MailManager.forgetMailers并真正释放／清空已解析实例，保留配置快照职责 | 不同mailer缓存、清理后重新解析、请求作用域及发送／取消／地址默认值历史回归 |
| C34／S4C | 补Translator.getSelector/setSelector/getLoader并保留原调用职责，与已完成BCP 47协同 | 自定义复数selector生效、Loader对象公开读取与真实查询、显式locale／fallback／损坏资源，BCP 47不回退 |
| C35／S4A | 补flop及可实现transformUsing；GD／Imagick专有驱动按实际原生后端映射，不能假装存在PHP扩展 | 水平／垂直方向、转换顺序、自定义转换失败、backend不支持时显式错误，输入格式与输出实际核验 |
| C36／S4A | 盘点图像字节／边长／像素／帧／总像素限额、色彩和JXL延迟归一，明确可配置范围和驱动边界 | 各限额边界、恶意图片与动画、metadata／色彩／延迟实测；不为对齐移除防护或声称逐像素等价 |
| C37／S5 | 实现完整pusher:signin服务端状态与客户端处理，复用既有authenticateUser签名入口而非止步HTTP | 真实协议客户端登录／拒绝／签名错误／身份串扰／重放与重连；客户端事件和服务器状态一致 |
| C38／S6 | 纠正旧审计现状：BCP 47已本地实施，保留有意差异；核对事件／API／资源／文档／持久化消费者并接续剩余升级边界 | en/zh-Hans/zh-Hant及精确zh-CN独立、关闭浏览器策略、旧输入拒绝与文档URL；其他部署旧载荷／数据迁移按授权和冲突审阅 |
| C39／S3 | 补currentPathResolver/currentPageResolver/queryStringResolver等原名接口，保留typed数据与请求隔离 | 自定义resolver、默认请求、非法页码／query、游标、多个应用与并发请求无全局状态泄漏 |
| C40／S4B | 在现有Lock／LockProvider契约补forceRelease/currentOwner/restoreLock等原名与所有实现映射，不另造锁引擎 | Redis8/file/database三库实际owner、过期、阻塞／超时、恢复与强制释放；动态trait对象可直接调用原名 |
| C41／S4B | 核对bcrypt和Argon执行上限配置及生成／校验职责，明确旧高成本哈希迁移与资源拒绝行为 | 可配置边界和旧hash验证、超限显式错误、正常密码错误；仅受控成本运行，不靠删防护换对齐 |
| C42／S4B | 补Bcrypt.setRounds与Argon.setMemory/setTime/setThreads原名，接入现有Options／执行限额 | setter后生成参数、invalid／超限、校验／needsRehash及实例隔离；参数实际生效 |
| C43／S4A | 补Filesystem工具类和File Facade真实入口，如sharedGet/replaceInFile/relativeLink/copyDirectory/cleanDirectory | 公开Facade解析、本地文件／目录／锁／相对链接、权限错误、符号链接边界和失败恢复；不以std::fs示例冒充框架API |
| C44／S4A | 补Adapter assertExists/assertMissing/assertDirectoryEmpty/assertEmpty/fileMissing/directoryMissing/copyToDisk/moveToDisk | 本地跨盘读写、目标失败与move源保留、空目录、断言正反例；远程对象存储本地协议与真实目标分列 |
| C45／S4B | 补Gate.getPolicyFor/guessPolicyNamesUsing/resolvePolicy与Response.withStatus/asNotFound，使用既有容器与策略注册 | 策略推断／覆盖／未找到、允许与拒绝、404/自定义状态、响应修改及公共HTTP消费 |
| C46／S4B | 补attemptWhen/getLastAttempted/setRememberDuration/getSession/getRequest/getTimebox，核对条件登录和remember职责 | 条件拒绝不登录、凭据错误、remember时间、上次尝试、timebox与Session轮换、真实HTTP及并发用户隔离 |
| C47／S4B | 补resolveUsersUsing/hasResolvedGuards/forgetGuards，清除正确作用域中的守卫缓存 | 自定义用户resolver、解析前后状态、forget后重建、任务／请求之间无身份泄漏 |
| C48／S4C | 补ChannelManager.deliversVia/deliverVia和readNotifications/unreadNotifications等关系入口 | 通道选择与覆盖、数据库通知读／未读关系、标记读取、队列与locale恢复；不要重造发送管理器 |
| C49／S4C | 补可提供的getChannels与typed底层logger访问；Monolog对象不适用单列，不能把所有内省一起豁免 | 已解析channel枚举、懒解析不误触发、logger句柄真实记录、监听和上下文隔离；无PHP类型伪壳 |
| C50／S4B | 补shouldBlock/blockDriver/defaultRouteBlockLockSeconds/defaultRouteBlockWaitSeconds/getSessionConfig，保留已存在阻塞机制 | 配置默认／覆盖／缓存、真实Session阻塞与超时、manager读取和路由选项一致，不能误报缺锁 |
| C51／S4C | 补allOnConnection/allOnQueue/withoutDelay/beforeCommit/withDeduplicator，核对typed Job／Chain级传播 | 链中每任务连接／队列／延迟、事务前后提交／回滚、去重标识作用与失败重试；不引回额外队列账本 |
| C52／S4A | 将Request正文／文本／字段固定限制逐项映射配置及代理行为，沿现有解析器与受控错误 | Content-Length／chunked／multipart、边界和部分读取、代理限额一致性、可配置覆盖及413等响应 |
| C53／S1 | 对照Pipeline.via/setContainer与withinTransaction链式配置职责，保留typed pipe但修正可保持的执行时机 | 配置时不执行、then触发、连接选择、异常回滚、嵌套管道和顺序；上游PHP动态method不适用部分单列 |
| C54／S4B | 补RateLimiter.resetAttempts/retriesLeft/cleanRateLimiterKey，沿现有计数和清理实现 | key清洗、剩余次数边界、窗口过期、重置及多客户端并发；Redis/database/file受影响路径实际验证 |

现有测试入口、原始锚点、188条方法子项关联及当前状态详见[统一任务清单](framework-parity-data-2026-11-22.json)。测试路径是实施时复用入口，不是本轮已执行结果；不存在的旧测试名明确标为待核实／新增。

### 按功能验收

| 功能簇 | 必要验证 |
| --- | --- |
| 基础类型／宏／管道／并发 | 公共消费示例、空值／错误类型、序列化还原、回调顺序、状态复位、事务实际执行时机、取消与任务清理；宏检查每个目标类而非全仓同名 |
| Validation／Testing | 每条规则成功和失败、缺失／null／空值／类型转换、数组通配与依赖、消息替换／三语、bail／停止顺序；所有断言既能正确通过也能对错误输入失败；捕获限额和超时可观察 |
| Query／ORM／分页 | PostgreSQL18、MySQL8.4、SQLite的SQL执行、绑定顺序、空结果和错误、事务回滚、scope／事件／quiet／touch、关系聚合、游标和分页边界；至少覆盖真实应用消费入口 |
| HTTP／文件／图像 | 跳转／头／TLS配置与失败、分块大响应流式落盘及内存证据、中途断连和取消、句柄／路径sink、跨盘失败／恢复、图像尺寸／动画和无效输入；不声称不同编解码器逐像素一致 |
| 身份／Session／缓存／Hash | 条件登录拒绝、策略发现／错误状态、守卫复位、并行请求与worker无状态串扰、锁owner／恢复／过期／强制释放、限流计数、哈希旧高成本值；共享缓存覆盖Redis8／database／file，database覆盖三库 |
| Events／Queue／Bus／通知等 | 容器真实解析、事务后执行与回滚、失败存储及重试／重复、链连接和队列传播、邮件实例清理、通知读未读关系、日志channel内省；可用本地协议测试与真实供应商结果分列 |
| Reverb／扩展包 | 真实协议客户端signin成功／拒绝／重连及状态隔离；包发现／Provider／迁移／Artisan／Worker／HTTP生成应用入口，禁用可选包的默认应用也能工作 |
| BCP 47／扩展与文档 | 按独立方案覆盖所有消费者、旧值冲突与数据迁移；数据库注释实读表／字段和状态值；微信三入口和QQ协议／配置回归；三语内容、目录、链接、子目录部署、构建和浏览器检查 |

## R适配逐项处置

下列是核对任务，不是对现状的新增豁免。所有可保留的上游原名和行为仍应实现。

| 编号 | 主阶段 | 处置与证据要求 |
| --- | --- | --- |
| R01 | S0/S6 | Cargo／模块／二进制对应目录与命令映射，核对打包后正式入口 |
| R02 | S1/S6 | 编译型注册保留装配顺序，生成应用验证配置／包／迁移／Seeder／命令 |
| R03 | S1 | 类型化容器解析、注入／作用域／失败与释放映射，不模拟PHP任意反射 |
| R04 | S5 | Cargo包发现、features／禁用包／重复注册与缓存生命周期 |
| R05 | 全阶段 | 每个Result／Future／Option记录上游异常／可空语义与执行时机 |
| R06 | S3 | 模型元数据、关系与引导映射，不以静态类型豁免scope／事件职责 |
| R07 | S3 | SQLx／TDS底层句柄适配，实际三库事务测试；PDO专用入口注明替代 |
| R08 | S1/S6 | Blade表达式支持矩阵，逐项辨别可实现能力与PHP代码执行边界 |
| R09 | S1/S6 | directive职责、view:cache、表达式／块预算和失败时机，补消费用例 |
| R10 | S4B | 单Redis客户端适配，核对原名、连接配置和Redis8实际行为 |
| R11 | S4B/S6 | 保留常驻进程请求／任务隔离；复验Config、Locale、Facade清理 |
| R12 | S4C | Worker取消、派生任务生命周期及关停边界，不将future取消说成进程终止 |
| R13 | S0/S6 | 日期／时区／年份／数据版本与消费者，列不等价输入并验证常用途径 |
| R14 | S2 | Cargo TestApp与typed断言适配，补可保留的原名和真实失败断言 |

## X扩展逐项处置

| 编号 | 主阶段 | 开发任务与保留边界 |
| --- | --- | --- |
| X01 | S3/S6 | 保留多语言数据库注释，验收表／字段／枚举说明与配置选语，扩展新语言不改核心分支 |
| X02 | S6 | BCP 47本地迁移已有实现与验收，复核影响及部署剩余；不恢复旧下划线公开标准 |
| X03 | S5 | 保留微信网站扫码，核对web配置、state、回调和账户绑定 |
| X04 | S5 | 保留公众号网页授权，核对scope／state／回调与权限拒绝 |
| X05 | S5 | 保留mini_app独立code2session，核对code失败、会话密钥边界和身份归属 |
| X06 | S5 | 保留QQ驱动，核对state／token／openid与撤销失败 |
| X07 | 全阶段 | 遵守OpenRust品牌／中文规范，不改协议、外部标识或删许可 |
| X08 | 全阶段 | 沿用工具链／数据库／缓存／构建管理规范，不引入工具链文件 |
| X09 | S6 | 核对派生数据库名、63字节约束及空值／非法名称；对照上游默认值并记录现有差异和变更影响，不自行搬迁开发数据 |
| X10 | S6 | 逐个核对额外app键的调用方，保留必要原生入口，额外策略明确配置归属 |
| X11 | S6 | 保留时区／算法可配置能力，核对默认值及错误输入与加密旧数据影响 |
| X12 | S6 | 核对APP_URL缺省推导及正式URL／代理／链接行为，明确与骨架默认差异 |
| X13 | S6 | 保留当前首页语言功能，按BCP 47方案把浏览器匹配与Translator分开 |
| X14 | S6 | 核对staticDisk装配、目录穿越与不存在文件，明确原生服务职责 |
| X15 | S4C | 保留SMS／Outbox／幂等恢复，核对事务与Worker；不额外引入业务队列表 |
| X16 | S6 | 评估将sms_deliveries迁移归属所属Provider，处理已有迁移记录，不删除功能或用户表 |
| X17 | S6 | 保留gRPC独立入口，核对可选装配／关闭／错误与关停 |
| X18 | S5 | 保留Pay微信／支付宝支付，明确直连支持范围，真实商户验收另列 |
| X19 | S5 | 保留OIDC RP／OP／SSO，明确与Socialite／Passport职责及持久化边界 |
| X20 | S5/S6 | 保留Settings；复验受影响的语言／缓存／加密，不重开已完成底座 |
| X21 | S5/S6 | 保留数据库翻译；BCP 47涉及JSON键／冲突／缓存／发布／旧值迁移 |
| X22 | S5 | 保留Activitylog，核对脱敏、主体与事务，不混为框架核心默认能力 |
| X23 | S3/S5 | 保留原生搜索，与Scout驱动分别登记、实际数据库验收 |
| X24 | S0/S8 | 记录本地patch来源／许可／上游状态；有等价上游API后再移除并回归，不盲升依赖 |

X09—X24的存在不证明均由用户明确要求，不将历史默认差异直接解释为已获用户确认的永久例外。执行者先核对现行决定和消费者；可按规范修正装配与契约，涉及无依据的产品选择或破坏性迁移保留明确待决项。

## 19个包的独立任务

依[包清单（audit_tables.package_coverage）](framework-parity-data-2026-11-22.json)逐包建立基线；已有映射可复用。缺少固定包来源时先补来源，不以Framework版本冒充各包版本。

| 包 | 核对重点 | 实际代码／测试入口及完成条件 |
| --- | --- | --- |
| framework | 38模块、全部候选与内置Sanctum，不能只看C清单 | `vendor/openrust-framework/`；现有tests入口：api_resources、api_response、api_throttling、application_locale；全部38模块、类型／方法／helper裁决、C/R/X实现及内置Sanctum实际入口；不以19包清点取代API核对 |
| package-discovery | 编译期发现、features、Provider顺序、生成应用 | `vendor/openrust-package-discovery/`；按实际Cargo清单定位或新增消费测试；别名／features／禁用包／Provider顺序／重复发现／生成manifest及配置缓存；独立生成应用实际启动 |
| fortify | actions／路由／view、Session；保留偶发Storage失败调查，定位前不宣布修复 | `vendor/openrust-fortify/`；现有tests入口：accounts_http、auth_http、email_verification_http、features；登录／注册／验证／重置／TOTP与Session真实HTTP；复现一次Storage失败的连接／事务证据，未定位仍列调查 |
| socialite | 官方驱动对照、OAuth1/2接口、微信三入口／QQ、state和账户归属 | `vendor/openrust-socialite/`；现有tests入口：china、docs_example、drivers、facebook；官方驱动全集映射、OAuth1/2 state与token流程、微信三入口／QQ配置和身份隔离、真实本地账号绑定；供应商联调另列 |
| passport | 授权流程、模型扩展、token生命周期、退出／撤销 | `vendor/openrust-passport/`；现有tests入口：authorization_code、client、client_contracts、client_lookup；各已承诺grant/token/revoke/client模型扩展、授权浏览器流程、状态／错误及SQL持久化；不以单grant证明全集 |
| passkeys | WebAuthn、凭据格式与升级边界；真实设备验收单列 | `vendor/openrust-passkeys/`；现有tests入口：aaguids、ceremony_driver、configuration、contracts；真实本地WebAuthn协议、challenge一次性／origin／RP校验与账户归属；PHP凭据格式不直接迁移，真机另列 |
| reverb | 完整signin、协议状态、TLS支持范围及真实客户端 | `vendor/openrust-reverb/`；现有tests入口：channels、client_options、laravel_user_auth、signatures；真实协议客户端signin／拒绝／断连重连／身份隔离、TLS与广播受影响路径；HTTP签名端点不是完整验收 |
| cashier | 两厂商行为、Paddle客户绑定策略、JSON／SDK类型／PDF差异及已有映射 | `vendor/openrust-cashier/`；现有tests入口：callback_http、persistence、protocol、provider；逐厂商订阅变更／退款／重复乱序通知与HTTP失败；Paddle客户归属、JSON类型、SDK/PDF未提供明确保留差异 |
| horizon | worker／指标／保留期／队列状态、原生面板接口，不将外观相似当完整等价 | `vendor/openrust-horizon/`；现有tests入口：configuration、installation、options、runtime；真实worker队列状态／指标／保留与清理，Redis实际消费、控制台和面板浏览器；UI和指标不同逐项列出 |
| pulse | 采集／存储／卡片／布局接口，原生面板与Livewire边界 | `vendor/openrust-pulse/`；现有tests入口：cache、concerns、provider、redis_ingest；真实采集器与存储、缓冲／聚合／保留、卡片与布局扩展、桌面手机面板；Livewire机制与原生替代分列 |
| telescope | watcher事件字段、source／callstack、Query／Gate过滤、multipart和Redis捕获范围 | `vendor/openrust-telescope/`；现有tests入口：custom_storage、entries、installation、provider；实际watcher事件／字段／存储／清理、Query/Gate过滤、multipart与Redis捕获、面板HTTP；缺source/callstack不伪填 |
| pail | 日志解析、Artisan、终端输出、信号与多平台 | `vendor/openrust-pail/`；现有tests入口：auth_timing、capture、command、files；真实终端日志解析／过滤／格式、文件轮换／信号退出、错误和受支持平台；终端格式不同说明 |
| pennant | typed scope、发现、缓存／持久化／事件 | `vendor/openrust-pennant/`；现有tests入口：auth、events、features、provider；不同scope、批量查询、持久化／缓存／事件与发现；并发任务隔离，官方对应接口逐项消费 |
| scout | CollectionEngine及官方外部驱动缺口，自定义Engine不能冒充内置全集 | `vendor/openrust-scout/`；现有tests入口：integration；模型同步／搜索／分页、CollectionEngine、失败传播／自定义Engine；Algolia/Meilisearch/Typesense内置缺口逐个列出 |
| pay | X18，签名、回调幂等／乱序和错误恢复 | `vendor/openrust-pay/`；现有tests入口：callback_http、failures、notifications、protocol；APIv3／RSA2签名、本地回调重复乱序／失败恢复／退款，商户真实授权与资金结果边界明确 |
| oidc | X19，RP／OP／SSO、认证策略与撤销边界 | `vendor/openrust-oidc/`；现有tests入口：flow、sso；RP与OP的发现／授权／令牌／claims／撤销／会话，SSO跨应用隔离；真实IdP与本地协议分列 |
| settings | X20，组／加密／请求任务缓存与可选装配 | `vendor/openrust-settings/`；现有tests入口：process、provider、runtime、settings；组属性类型／默认／加密／保存／请求任务缓存、可选Provider／应用覆盖／配置缓存；不重开已完成后台底座 |
| localization-database | X21，文件覆盖／缺表错误／reload／BCP 47数据 | `vendor/openrust-localization-database/`；现有tests入口：database_loader；三库language_lines、文件覆盖／精确locale／缺表／reload、BCP47旧新键冲突／回滚／重跑；真实旧环境操作另授权 |
| activitylog | X22，事件、主体、脱敏、清理及事务 | `vendor/openrust-activitylog/`；现有tests入口：activitylog、provider、support；actor/subject、事件／事务、脱敏／清理、包启用与禁用；文档公开消费，不默认注册示例业务 |

## E生态逐项处置

以下均保留在差异清单内。排序建议不构成用户批准的排除项或默认豁免；未实现继续保持未提供／待开发状态，只有具体职责有依据时才能判不适用。跨语言能力缺口不能直接写“不适用”；PHP专用运行时／工具则给真实替代，不创建同名空实现。未立项的可选能力不阻塞核心修复，但仍是未提供的边界。

| 编号 | 建议处理顺序／任务 |
| --- | --- |
| E01 MongoDB | 可选驱动后续任务：BSON／查询／模型／迁移职责及成熟Rust驱动调研，未立项前明确不支持 |
| E02 Vite | S7优先：入口manifest／开发服务器／生产资源／Blade消费／部署路径；复用Vite产物格式 |
| E03 入门套件 | E02/E04后续：选定真实模板与认证流程再实施，不将Fortify无界面认证当UI完成 |
| E04 前端 | 与E02联动，明确Vue／React／Inertia各自范围；没有实现仍保留缺口 |
| E05 Agent开发 | 与E06/E07分别调查职责和需求，保留独立可选任务，不凭外部HTTP调用声称框架SDK |
| E06 MCP | 可选包后续：协议版本、传输、发现、认证及官方兼容测试，复用成熟协议库 |
| E07 AI SDK 与模型网关 | [Laravel AI + Sub2API + DeepSeek Harness 开发计划](laravel-ai-sdk.md)。对外优先交付 [Sub2API 式自托管网关](laravel-ai-sdk.md#sub2api-兼容接入与模型网关)，包括上游账号池、模型路由、下游 Key 与用量管理。发布配置提供[八家连接预设及可覆盖的官方 URL](laravel-ai-sdk.md#首批供应商预设)，默认连接与模型显式选择，支持动态发现。已完成非流式文本首批。见 [E07 契约与验收账本](../audits/ai/README.md)。余下成员级核对、实现及联合验收推进中。 |
| E08 Boost | 工具后续：与E05/E06区分，调查Rust开发指引生成与工具安装实际需求 |
| E09 Head | 可选页面能力后续：复核固定官方包来源与职责，布局标签不当独立包等价 |
| E10 Dusk | PHP包不直接移植；记录成熟浏览器测试方案及真实应用用例，WebDriver封装能力仍单列缺口 |
| E11 Envoy | 可选部署任务后续，现有Process／Concurrency不是远程任务DSL；不在本计划擅自部署 |
| E12 Pint | PHP格式化职责不适用Rust；用rustfmt／Clippy验证，明确不是Pint实现 |
| E13 Mix | 旧资源构建兼容按需求后续，优先E02；明确mix manifest／helper未提供 |
| E14 Folio | 可选页面路由后续；核对路由发现／命名／中间件和编译型映射 |
| E15 Octane | PHP运行时适配器不适用Rust；复验原生常驻服务作用域／热状态／关停，可保留的管理接口另列 |
| E16 Sail | 优先复核已有Docker／Compose的启动与持久化；不为同名包装命令造额外层 |
| E17 Prompts | S7优先：按官方输入／选择／密码／验证／取消／非TTY列完整矩阵，复用现有Artisan及终端库 |
| E18 Valet | 可选本地DNS／TLS工具后续；监听服务与反向代理不是Valet完整替代 |
| E19 Homestead | PHP虚拟机镜像不直接移植；说明现有容器方案，VM供应能力仍未提供 |

## 执行与验收规则

- 所有临时源码、日志、构建和生成应用均在项目根 `target/tmp/`，传递项目内 `TMPDIR`；Cargo在完整独立源码快照和按工作流复用的独占 `CARGO_TARGET_DIR` 中执行。快照必须含当前WIP和生成输入，不能只归档HEAD遗漏未提交修复。
- Rust使用 `cargo +1.94.0`，会间接运行Cargo的夹具传递 `RUSTUP_TOOLCHAIN=1.94.0`。先从实际Cargo清单和测试读取target／变量名，再执行定向测试、fmt和严格Clippy；不编造测试名、不将缺变量跳过计为通过。测试须证明公开行为，避免只镜像实现。
- 共享SQL：PostgreSQL18＋MySQL8（现有夹具8.4）＋SQLite；共享缓存：Redis8＋database＋file，database覆盖三库。使用现有 `tests/postgres_acceptance.py`、`tests/mysql_acceptance.py` 及实际测试的URL／REQUIRE变量，使用隔离库、专属Redis和临时文件，保留开发数据与数据卷。日常验收环境不等于把默认骨架DB驱动改掉。
- 正式应用入口、CLI、worker及必要生成应用按受影响范围验证；默认应用不提前装配可选业务包。开发者文档三语同步；涉及站点时运行现有内容检查、文档构建和浏览器验收。内部计划本身无需Rust构建或文档站构建。
- 新大构建和阶段边界检查磁盘。可用空间≤32 GB（31,250,000 KiB）按规范停新增构建，协调现有构建安全退出、核对归属并取得Cargo锁，自动清理本项目全部编译产物；保留锁inode、源码／WIP／日志／下载／独立交付物／数据库／数据卷。不得整体删除根target，不全局关闭增量或固定低并发。
- L01—L22已有修复和独立复核记录先重新核对，避免按旧报告重做或回退；历史9/9等结果不代表当前源码重新通过。Fortify偶发Session失败保留原失败证据，未找到根因不写“彻底修复”。
- 微信／QQ／OIDC／Passkeys真机、支付、实际投递、AWS、托管广播及正式HTTPS仍受当前待办中的外部条件约束；本地协议／容器／虚拟设备结果单列。Windows共享文件系统os error87仍未完成验收，需可构建的项目内原生文件系统环境。
- 外部阻塞先记录原因和恢复条件，继续其余可执行任务。发布、数据破坏、提交、推送、tag、Release或部署不由本计划授予额外授权。

### 可直接复用的验收入口

以下是已核对存在的命令／目标，不是本轮执行记录。全部在完整隔离源码快照中运行，提前设置项目内TMPDIR、工作流独占CARGO_TARGET_DIR和RUSTUP_TOOLCHAIN=1.94.0；按当前功能／feature／真实环境筛选，不在活跃工作树启动构建。

```sh
cargo +1.94.0 fmt --all --check
cargo +1.94.0 clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo +1.94.0 test --locked -p openrust --test application_skeleton
cargo +1.94.0 test --locked -p openrust-framework --test locale_bcp47
cargo +1.94.0 test --locked -p openrust-framework --test laravel_alignment_validation
```

root `schema_comments` 已有PG真实用例 `all_builtin_migrations_write_localized_comments_on_postgres`，读取 `OPENRUST_TEST_POSTGRES_URL`／`OPENRUST_REQUIRE_POSTGRES`；MySQL实际分支读取 `OPENRUST_TEST_MYSQL_URL`／`OPENRUST_REQUIRE_MYSQL`。可由现有夹具运行目标，但需确认测试实际执行了服务分支：

```sh
python3 -B tests/postgres_acceptance.py -- cargo +1.94.0 test --locked -p openrust --test schema_comments all_builtin_migrations_write_localized_comments_on_postgres -- --exact
python3 -B tests/mysql_acceptance.py -- cargo +1.94.0 test --locked -p openrust --test schema_comments builtin_migrations_run_on_mysql_and_sqlite -- --exact
```

其他测试的URL／REQUIRE须从所属测试真实读取处映射，不能将上述变量套用于所有模块；其余三库／缓存行为按主矩阵定向补验。多用例复用同一容器也必须隔离表／数据库，异步等待关闭与回收，不能固定test-threads=1掩盖共享表冲突。

涉及开发者站点时，在快照运行 `node docs/tests/check_content.mjs`、`npm --prefix docs run build`，以及文档维护指南中的真实浏览器检查；本次内部计划未改站点，不运行无关构建。

## 交付条件

- [ ] C01—C54每组及每条展开API均有当前源码裁决、实现／适配依据及验收结果；77条规则与其余现有规则分别说明。
- [ ] 38模块、19包、全部公开声明／类型／helper／线索均有去向，新发现缺口已纳入同一账本；未裁决项如实列出，不宣称全量对齐。
- [ ] R01—R14、X01—X24、E01—E19全部有处置与证据，用户额外功能保留，BCP 47与默认装配有完整消费者验收。
- [ ] 受影响的三库／三缓存、真实应用入口、失败恢复及文档检查有实际记录；外部条件与Windows矩阵明确列为未验收。
- [ ] 最终表分别列已验证等价、必要Rust适配、保留扩展、未提供能力、外部阻塞和未完成任务。保留实际差异，不用整体百分比或“全部1:1”替代证据。
- [ ] 记录修改范围、实际测试、未验证范围和资源收尾；按用户当次授权决定是否提交／推送，本轮计划不包含Git写操作。

<a id="requirements"></a>

## 对话要求与开发任务对照

2026-11-22 重做。依据本对话中用户逐条发来的要求、当前项目规范、固定上游以及现存实现／验收记录整理。本文是计划的需求依据，不表示重新执行了框架验收。原审计保留不动；当前源码优先于旧快照。

### 对话要求逐项落实

引文摘录用户原意；连续的“处理好／继续”合并到对应功能，历史的“提交”只属于当时批次。本轮授权为重做开发计划和提示词，不扩为框架开发、数据操作或Git提交。

| 编号 | 对话要求 | 必须落实的工作与不得遗漏的边界 | 任务对应 |
| --- | --- | --- | --- |
| U01 | 继续指定对话未完成的任务；“中途不停止，直至开发完成” | 按当前交接核对旧任务结论；已有实现、待实现、待真实条件分别交接。遇单项外部阻塞继续其他工作，不能把“有记录”当完成 | Q01、Q02、全部C/R/X/E |
| U02 | “都处理好了吗？还有遗漏的吗？”“目前还剩下哪些工作没有处理？” | 建立逐项可追溯清单，收尾列真实剩余；同名方法、历史测试通过不证明整体完成 | Q02、各阶段交付条件 |
| U03 | jobs／job_*过多、复杂；“像laravel靠齐”“按照laravel优秀的机制实现” | 保留标准jobs、job_batches、failed_jobs；不恢复已删除的额外队列恢复账本、辅助表和专有恢复命令。SMS自己的Outbox职责单独处理，不能借队列简化误删业务能力 | Q05、C31、C51、X15、X16；[队列既有记录](../audits/queue-laravel-schema.md) |
| U04 | 指定dee8ae7fb；删除根rust-toolchain.toml，同步文档，保留rust-version | 已移除则保持；核对生成器、Docker、CI、README及子进程工具链，不增加另一份固定工具链文件 | X08、Q01、Q05 |
| U05 | 日常环境Rust1.94＋PostgreSQL18＋Redis8；此前提到MySQL切换 | 按最新规范采用Rust1.94.0，日常共享SQL验PG18／MySQL8.4／SQLite，共享缓存验Redis8／database／file。不能用旧“仅MySQL”或“仅PG”缩小验收；不因此改默认骨架DB或搬迁开发数据 | X08、R07、R10；[最新规范](../conventions.md#日常数据库与缓存验收) |
| U06 | 创建表和字段缺少注释，直接打开数据库难阅读 | 盘点根迁移、包迁移、发布模板和生成应用；PG／MySQL实读注释，SQLite说明不保存注释的边界 | X01、S3/S6 |
| U07 | “直接简单点，例如用户表、用户名、邮箱、手机号、状态” | 注释简短、准确，不塞设计文档或冗长解释。不存在的字段不为示例新增；状态值取真实代码 | X01 |
| U08 | “状态0开启1关闭”，开发者一看就懂 | 枚举／状态注释明确值与含义；不能把字符串SMS状态伪写成0／1。时间、JSON、哈希等有必要的存储含义简明标注 | X01、X15 |
| U09 | 三语默认根据配置，后续扩语言，原设计“不科学” | 复用现有Translator、FileLoader与分组资源；新增语言增加资源文件，不改核心switch／固定三语结构；回退／缺键／损坏资源在DDL前失败或沿既定契约返回 | X01、X02、C34、C38 |
| U10 | 迁移名称、内容、结构、API尽量1:1 | 上游三条初始迁移对应users/cache/jobs，jobs迁移包含标准三表；文件名和顺序、正向／回滚／pretend／ledger核对。已有库迁移历史另有维护边界，不删表重建 | X01、X16、Q05、S3/S6 |
| U11 | 反复要求联网调研GitHub热门项目和Laravel生态，避免重复造轮子和过度设计 | 每簇先查固定源码和现存实现、旧版，再调研成熟生态及Rust库；记录版本／提交、实际可复用内容与许可；不能只留一句“以后调研” | 全任务；下文来源与复用表 |
| U12 | “我让你额外加入的，都可以按照这种方式进行处理” | U11适用于所有扩展及后续改造；使用成熟内部机制优先，不为对齐再造并行Manager／配置层／新DSL | X01—X24、S5/S7 |
| U13 | 微信、QQ“能接入吗”；两种微信入口都需要 | 网站扫码与公众号授权分别实现，不能只做一种。保留Socialite授权／state／错误和用户映射职责，账号绑定由应用决定 | X03、X04、X06、Socialite包 |
| U14 | “微信小程序登录支持吗？”“需要接入” | 独立code2session，不把小程序当浏览器OAuth；会话密钥不回传为公开身份凭据，真实设备和供应商联调单列 | X05、Socialite包 |
| U15 | 三种微信“不能都放在wechat中吗”；QQ独立qq；“按照你的建议处理好” | 保持services.wechat.web／official_account／mini_app和wechat公开模块归组，保留weixinweb／weixin／qq驱动名；凭据、回调和账户命名空间隔离 | X03—X06；[归组记录](../audits/api-s01/wechat.md) |
| U16 | 编译产物不停增长，找出规定为何没生效、避免再发生 | 盘点实际产物／进程／环境传递／锁／复用路径／退出收尾，找到能验证的原因并修复实际入口；不能仅加一条规范或宣称已清理 | Q03、X08 |
| U17 | 对“关闭增量、并发3”指出“反向优化、负增益” | 保留Cargo正常并发、增量、IDE调试和热缓存；禁止全局关闭增量、固定低并发或每批冷编译；确有单命令资源约束须有实测原因 | Q03、X08 |
| U18 | “请现在阅读项目相关文档，务必掌握本项目知识” | 实施前读指引／规范／交接／现行计划，按当前HEAD与WIP重建事实；阅读摘要不能替代当前记录 | Q01 |
| U19 | 从头到尾审计，与Laravel是否1:1；“所有不是1:1，包括自己说的额外改动，都列出来” | 覆盖38核心模块、19包、类型／方法／helper、默认骨架和运行入口；C/R/X/E全部保留。用户额外功能也是差异，保留功能但不能从结果表消失 | Q02、C01—C54、R01—R14、X01—X24、E01—E19 |
| U20 | “给我提示词，我发给AI Agent处理” | 交付完整可复制提示词，写清任务、顺序、文件、验收、状态与剩余；不能只让Agent再写计划 | 提示词已交付，2026-11-23按用户要求删除失效文件；后续直接接续本文与统一数据 |
| U21 | “Agent已经处理完成，请核实一下”“你帮我处理好” | 验收核对实际代码及运行结果，不采信完成口号；历史L01—L22不机械重开，当前失败定位后再修 | Q01、Q02、S8；[独立复核](../audits/laravel-fixes-verification-2026-11-22.md) |
| U22 | 代码与文档尽量不要Laravel／Goravel品牌，先方案，后“改好并提交” | 延续已批准品牌规范，对项目自有代码、提示、Cargo元数据、README、生成模板与三语正文逐项核对。来源／许可／外部包和协议保留；不能改契约来消除关键词 | Q04、X07、S6/S8 |
| U23 | 历次“提交” | 历史授权有批次范围；本轮未再次要求提交。计划与未来提示词不扩大暂存／提交／推送／发布权限 | 全阶段Git边界 |
| U24 | “清理构建产物” | 历次清理结果是历史事实；当前不因重做计划再清理。真正开发时按现行磁盘停线、归属与Cargo锁清理，保留源码、WIP、日志、下载、交付和数据 | Q03、X08 |
| U25 | “根据资料和建议，整理成开发计划记录下来，然后给我提示词” | 落盘具体任务，逐项包含问题／实现要求／依赖／代码入口／验收／状态；同步待办入口。计划不得把未实现写成完成 | 本文与统一JSON数据；提示词曾交付，现按用户要求移除 |
| U26 | “按照要求重做，不要偷工减料” | 纠正旧计划过期BCP 47状态；用116项可执行主任务、77条规则子任务和原始188行方法映射约束覆盖；现行状态、历史证据、未执行验证分开写 | 本次重做与文件一致性检查 |

### 并行对话已进入现行规范的决定

当前源码HEAD为 `8277bdb4a4d8a5156780ea8fc959a140d7bc56c6`。本轮首次读取时已有middleware配置／三语文档及api_throttling测试在途；随后又看到请求语言解析及欢迎页等协作者改动。这些均不是本轮修改，实施者每次开始须重新读取实时状态。

BCP 47已由 `02fdc4ce8` 实施，后续 `24563cc34` 修正欢迎页回退；依据当前源码及[本地验收记录](../audits/03-07/locale-bcp47-2026-11-22.md)，资源与文档已迁至 `zh-Hans`／`zh-Hant`。原审计C38关于旧输出的描述是历史快照，不能继续作为当前未实现事实。当前残留边界为ICU支持范围、其他部署环境自有数据／旧载荷升级以及真实目标／Windows验收，详见[待办](../todo.md)。本次仅核对代码及记录，没有重跑该批测试。

本地完成不等于与上游语言标识字面一致。BCP 47为现行用户要求的有意差异，仍保留在C38／X02／R11对应映射中，不回退目录、不制造旧URL别名。新发现的控制器trait及中间件在途改动也进入Q01增量范围，不能只比较旧HEAD。

### 本次实际调研与复用

2026-11-22本次重做通过HTTPS实际读取下列固定官方／项目源文件；未使用浮动最新版。浏览工具未返回可读正文，改用只读HTTPS取得源码。只记录读到的事实，不将调研当运行验收。

| 来源 | 本次核对内容 | 采用方式与边界 |
| --- | --- | --- |
| [Framework Blueprint固定源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Schema/Blueprint.php) | 存在comment($comment)表注释入口 | 继续使用既有.comment与Translator；不新增注释国际化Manager或固定三语参数 |
| [PostgresGrammar固定源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Schema/Grammars/PostgresGrammar.php) | compileComment／compileTableComment分别处理列／表 | 对照现有PG注释生成、转义及变更；MySQL和SQLite沿各自grammar验证 |
| [应用jobs迁移固定源码](https://github.com/laravel/laravel/blob/06d016a364a37430eec9cbc52209adce3d7667ce/database/migrations/0001_01_01_000002_create_jobs_table.php) | 同一迁移创建jobs、job_batches、failed_jobs | 维持标准三表；不重引已删辅助恢复表／专有命令 |
| [PendingRequest固定源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Client/PendingRequest.php) | sink($to)公开入口与传输配置职责 | C27沿已有传输链补真正流式消费，不用先全缓冲再写路径冒充sink |
| [SocialiteProviders Weixin](https://github.com/SocialiteProviders/WeChat/blob/e61ce5d0f0ebf1c1ff57c6645815985203538908/Provider.php) | 实际读取授权、令牌和用户映射源码 | 复用现有Socialite驱动，保留weixin名和公众号职责 |
| [SocialiteProviders WeixinWeb](https://github.com/SocialiteProviders/WeChat-Web/blob/8b19355caf083bc092c7b25fe1189ae0744dbfbf/Provider.php) | 实际读取网站扫码驱动 | 网站与公众号配置归组但不合并凭据和scope |
| [SocialiteProviders QQ](https://github.com/SocialiteProviders/QQ/blob/b2b3652ef74f49d6eb0ba9804cfe118511a6c467/Provider.php) | 实际读取QQ令牌／OpenID／用户映射 | 沿用qq，不新建统一Tencent协议或自动账户合并 |
| [laravel-wechat配置固定源码](https://github.com/overtrue/laravel-wechat/blob/133828b7950acceff9b11deb442b65a9cf203292/config/easywechat.php) | 核对实际easywechat.php，包含official_account配置及open_platform／mini_app注释模板 | 借鉴按应用类型分组及明确可选入口；不将注释模板说成默认启用，web分组继续是本项目批准适配 |
| [EasyWeChat MiniApp Utils](https://github.com/w7corp/easywechat/blob/ba8022698a613e37b10ed1e4db604c5a96af0a63/src/MiniApp/Utils.php) | codeToSession(string $code)；本次取得源码SHA256与既有PHP参考校验一致 | 保留已有miniApp().codeToSession，复用HTTP与错误处理，不造浏览器OAuth适配 |

EasyWeChat源码本次校验SHA256为 `de24fde19d0210fcd1fdb22462111b1d60d591deef299ae8cbaec7d9fa500f21`，与仓内 `vendor/openrust-socialite/tests/reference/mini_app.php` 的固定来源校验相同。上表依赖许可由现有[腾讯记录](../audits/api-s01/tencent.md)、[小程序记录](../audits/api-s01/mini-app.md)提供，实施时引入／修改依赖仍需核对实际版本许可。

`overtrue/laravel-wechat`最初两个猜测路径返回404；随后实际查询固定提交的Git树，定位并读取真正的 `config/easywechat.php`（6652字节），核对分组与可选模板。集中配置的已批准决定另见[项目归组记录](../audits/api-s01/wechat.md)。`services.wechat.web`是本项目批准的适配，不宣称Laravel原生默认即如此。

数据库多语言注释的既有调研指出：translation-loader用于翻译来源，translatable用于业务数据，sql-commenter用于查询追踪，均不是必须引入的数据库元数据多语言机制，见[注释既有调研](../audits/schema-comments.md)。保留现有成熟组合，避免为满足“复用”增加无必要依赖。该生态结论引用既有调研，本次没有重新认证这些包全部API。

### 计划交付的核对边界

- 已重新读取用户所发对话、现行指引／规范／交接／待办、固定基线、审计分类表、相关源文件及历史验收；完整大表通过程序读取，候选未逐条做当前语义复验。
- 已补工作项、规则子任务、需求对照和提示词，并检查编号、依赖、路径和状态；不以计划整理冒充完成框架修复。
- 116项为任务分解数量，不是独立缺陷总数或对齐率。77条规则属于C07；188条方法属于对应C组；10229行是历史未裁决声明，不是已确认缺陷。

<a id="plan-review"></a>

## 计划重做核对记录

2026-11-22。范围：按用户发送的完整对话要求重做开发计划与Agent提示词。仅修改内部计划、工作项和待办，未进行框架开发、数据库操作、构建清理、Git暂存／提交／推送。

### 已实际执行的核对

| 检查 | 实际结果 |
| --- | --- |
| 对话需求 | 26条U编号已对应具体任务和保留决定；历史Git授权不跨批次沿用 |
| 当前事实 | 读取HEAD `8277bdb4a4d8a5156780ea8fc959a140d7bc56c6`、WIP及现行指引／规范／交接／待办；未覆盖其他协作者的中间件／语言解析／欢迎页在途改动 |
| BCP 47状态 | 已读取当前实现、提交与本地验收记录；纠正旧计划“尚未实施”，保留与固定上游不同的用户标准及实际环境升级边界；本轮未重跑相关测试 |
| 主任务覆盖 | C54＋R14＋X24＋E19＋Q5共116行，唯一、无缺编号；每条有具体修改要求、完成条件、现状、关系／实现／验收三个独立字段 |
| 依赖 | 全部引用可解析到主任务、无自依赖、无循环；Q02逐项裁决贯穿开发，不以一万行审查全部写完作为先修明显缺口的前置条件 |
| 校验子任务 | 77条C07-V编号与原validation-rules.csv缺失项逐条一致、无重复；其余现有规则和typed Rule对象仍需语义复核 |
| API关联 | 原confirmed-api-gaps.csv的188行全部关联到所属C工作项的类型与方法；未将关联等同当前已修复 |
| 审计输入 | 通过CSV实际读取原始10550声明／1651类型／120 helper线索／163文档线索／38模块／19包，数量与snapshot一致；并未逐条重新证明当前语义 |
| 测试与路径 | 声明为现有的所有测试路径实际存在；新增能力未虚构现有target；计划示例命令来自真实Cargo包、测试与URL／REQUIRE读取处 |
| 文档结构 | 新计划／提示词／需求对照相对链接存在，围栏闭合，C/R/X/E主表编号完整，未勾选未执行开发；git diff --check通过 |
| 联网调研 | 实际HTTPS读取固定Blueprint／PostgresGrammar／jobs迁移／PendingRequest、三种SocialiteProviders驱动、EasyWeChat MiniApp与laravel-wechat配置；后者经固定Git树定位正确路径；依据与采用边界见需求对照 |
| Git | git diff --cached --stat为空；本轮未暂存、提交、推送 |

### 未执行和不得推导的结论

未启动Rust测试／Clippy／构建、数据库／缓存服务、浏览器或真实供应商验收。本次的编号／依赖／链接检查不能作为116项功能完成、当前全仓API通过或Laravel字面1:1的证据。

外部服务、实际部署自有数据升级和Windows仍按当前待办记录条件。116项是主任务分解数量，77条规则及188行方法是子项与关联，不能累加计算缺陷或换算对齐率。

临时编写脚本保存在项目 `target/tmp/parity-plan-redo-20261122/`，没有在项目外创建临时文件，没有为计划整理启动无关构建或清理缓存。

### 本次文件合并

按用户要求，本批交接材料合并为开发计划、统一任务清单和完整Agent提示词三个文件。需求对照、调研及既有计划核对全文并入本文；规则子任务与主任务合并，保留全部原字段值和稳定编号。原始审计正文全文并入下方历史附录，14张表及快照合并到统一数据文件；其他主题文档仍作为既有来源引用。此次只调整文件组织和引用，未执行框架开发、功能验收或Git提交。

<a id="consolidation"></a>

## 审计与计划整体合并核对

2026-11-22：此前只合并计划材料，遗漏16个原始审计文件。本次将整批19个文件收敛为3个：本文、统一JSON数据、完整Agent提示词。旧审计目录和旧任务CSV移除；历史正文只调整标题层级和链接，历史结论不改写为当前事实。

2026-11-23：按用户要求删除已无用途的独立Agent提示词，并清理现行入口引用；以上三文件描述保留为历史整理事实。当前任务尚未全部完成，本文和统一JSON继续作为接续入口，任务及验收全部完成后统一归档。

统一JSON使用`columns`与`rows`保存表格：第n个单元格对应`columns[n]`，字段顺序、空字符串、原始行序和全部字段值均保留。`work_items`包含193条任务；`audit_snapshot`保存原JSON快照；`audit_tables`包含14张审计表；`audit_reviews`预留后续逐条契约裁决，不改写历史表。任务实施状态仍在`work_items`中维护。

已将写入后重新读取的数据与全部原始表及快照逐项比较：14张审计表共26449行、193条任务、快照对象全部一致；主任务116项、规则子任务77项、编号唯一、父项存在、依赖可解析且无环。审计正文整段保留，仅调整标题层级与数据文件链接；删除旧文件前再次检查来源未被并发修改。此次仅整理材料，未进行框架开发或运行时验收，未暂存、提交或推送。

<a id="historical-audit"></a>

## 原始审计全文（历史快照）

以下为原审计正文，所有“当前”均指该审计快照时点；表格与快照链接现在指向统一JSON的对应数据集。不得将历史静态清点当作本次全量语义验证。

## 当前框架与固定上游的全仓差异审计（2026-11-22）

**当前不能认定为 Laravel 1:1 对齐。** 本报告将缺失能力、接口缺口、语言适配、主动扩展和验收空白分别列出；用户确认要增加的能力同样属于相对固定上游的差异，但不因此建议删除。

### 基线与审计边界

- 框架：Laravel Framework v13.40.0，`1449bf241017087fbd38c118ecaabef3f6797fdc`。
- 默认应用：v13.11.0，`06d016a364a37430eec9cbc52209adce3d7667ce`；不能把应用版本误写成13.40.0。
- 本地：`d4a40d7f46e708e6e2b12dee3033148042984638`，另有并行协作者未提交的语言／模板／配置改动。最后观察到的文件状态与SHA256见 [snapshot.json（audit_snapshot）](framework-parity-data-2026-11-22.json)；工作区仍可能继续变化，本报告不代表后续改动。
- 使用项目既有的固定上游完整源码和来源记录（`target/tmp/laravel-code-audit-20261121/provenance.json`）。本次在线打开固定GitHub页面未取得可读正文；结论依据本地固定源码，未改用浮动最新版。
- 不改生产代码，不运行生成／迁移／构建／测试，不暂存、不提交、不推送。只生成内部审计交付文件；不干扰其他Agent。

扫描器使用正则提取显式public声明和每文件主类型，非PHP／Rust AST，也不解析继承、trait展开或宏生成。Rust名称索引包括非public方法和其他包，仅用于候选过滤；候选之外也可能存在所属类型／可见性错误。

**“全量”在本轮指全仓文件和声明清点，不代表已逐条证明所有方法、参数及输入组合的语义等价。** 未完成逐条裁决的候选完整保留，不能把它们全部说成缺陷，也不能声称已找齐一切行为差异。方法在其他类同名、trait、宏和Facade转发都会影响扫描结果。

### 总量与可交接清单

清点固定上游 **1746 个PHP文件**、本地 **1393 个Rust源文件**；提取 **10550 处公开方法声明**，不是去重API数。原名候选 **2948 处**；明确分组登记 **54 组**，其中选定原名缺口展开 **188 行**；内置字符串规则缺失 **77 项**。另列 **14 类运行时适配**、**24 项项目额外设计**、**19 项生态边界**。这些表有交叉，不能相加当作独立缺陷总数。逐声明裁决队列中 **321 行**关联已确认组，**10229 行**仍待契约裁决；这些数字不是对齐率。

| 文件 | 用途 |
|---|---|
| [confirmed-differences.csv（audit_tables.confirmed_differences）](framework-parity-data-2026-11-22.json) | 本文C清单：明确差异、影响、代码锚点、处理建议 |
| [confirmed-api-gaps.csv（audit_tables.confirmed_api_gaps）](framework-parity-data-2026-11-22.json) | 选定缺失原名逐方法展开，保留所属类型及上游行号 |
| [validation-rules.csv（audit_tables.validation_rules）](framework-parity-data-2026-11-22.json) | 固定ValidatesAttributes内全部validateX规则的存在性核对，逐项列出缺失字符串规则 |
| [project-additions.csv（audit_tables.project_additions）](framework-parity-data-2026-11-22.json) | 用户额外要求与项目现有扩展，区分来源可信度 |
| [runtime-adaptations.csv（audit_tables.runtime_adaptations）](framework-parity-data-2026-11-22.json) | 语言、运行时和输入限制的对应关系 |
| [ecosystem-boundaries.csv（audit_tables.ecosystem_boundaries）](framework-parity-data-2026-11-22.json) | 已声明未提供／部分提供的生态能力 |
| [api-inventory.csv（audit_tables.api_inventory）](framework-parity-data-2026-11-22.json) | 全部公开方法声明；名称存在不证明类型、签名和语义等价 |
| [api-review-queue.csv（audit_tables.api_review_queue）](framework-parity-data-2026-11-22.json) | 每一处声明的人工裁决状态与已确认差异组；其余明确标待核对 |
| [api-candidates.csv（audit_tables.api_candidates）](framework-parity-data-2026-11-22.json) | 全部原名缺失候选；未人工裁决行不能直接安排“修复缺陷” |
| [helper-inventory.csv（audit_tables.helper_inventory）](framework-parity-data-2026-11-22.json) | 非主类型文件内的具名function线索；含匿名类方法，所属入口仍需裁决 |
| [type-inventory.csv（audit_tables.type_inventory）](framework-parity-data-2026-11-22.json) | 全部PHP类型清点，弥补方法名碰巧同名造成的漏查；同名类型仍需命名空间对应 |
| [module-coverage.csv（audit_tables.module_coverage）](framework-parity-data-2026-11-22.json) | 全部38个Illuminate模块的覆盖／候选计数 |
| [package-coverage.csv（audit_tables.package_coverage）](framework-parity-data-2026-11-22.json) | 全部19个本地包；生态包不能用framework核心API表代替审计 |
| [documented-boundary-clues.csv（audit_tables.documented_boundary_clues）](framework-parity-data-2026-11-22.json) | 文档全部限制关键词线索；存在“限制”字样不自动证明与上游有差异 |

### 已确认的核心差异

P1表示优先处理明显能力／协议／资源行为缺口；P2表示迁移兼容缺口。不是本轮实测故障严重度。原名缺失并不必然表示SQL或底层功能无法通过其他方法实现。

| 编号 | 性质 | 优先级 | 范围 | 当前差异 | 影响／边界 | 本地证据 | 上游示例证据 | 处理建议 |
|---|---|---|---|---|---|---|---|---|
| C01 | 能力缺口 | P1 | JsonSchema | 整个 JsonSchema 类型构造／反序列化体系无对应模块；并非只有 anyOf 三个名字缺失 | 无法按原API创建／还原 JSON Schema | [vendor/openrust-framework/src/lib.rs:21](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/lib.rs:21) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/JsonSchema/JsonSchemaTypeFactory.php:8](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/JsonSchema/JsonSchemaTypeFactory.php:8) | 补齐原名和契约，并补成功／失败对照测试 |
| C02 | 占位实现 | P1 | Support / ViewErrorBag | 导出的 ViewErrorBag 只有私有占位字段，无 hasBag/getBag/getBags/put/count 等实现 | 命名错误包不能作为上游 ViewErrorBag 直接使用 | [vendor/openrust-framework/src/support/view_error_bag.rs:2](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/support/view_error_bag.rs:2) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Support/ViewErrorBag.php:12](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Support/ViewErrorBag.php:12) | 补齐原名和契约，并补成功／失败对照测试 |
| C03 | 接口及签名缺口 | P2 | Support / MessageBag | 仅 add/get/first/len/is_empty/messages；first/get 无 key/format 的完整重载，缺 keys/merge/has/hasAny/all/unique/forget/format 等 | 不是完整可替换的错误消息容器 | [vendor/openrust-framework/src/support/message_bag.rs:5](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/support/message_bag.rs:5) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Support/MessageBag.php:170](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Support/MessageBag.php:170) | 补齐原名和契约，并补成功／失败对照测试 |
| C04 | 接口缺口 | P2 | Support / Lottery | 只提供 odds/choose，缺 winner/loser 回调及 alwaysWin/alwaysLose/fix/sequence 等测试控制 | 不能迁移完整概率回调及测试机制 | [vendor/openrust-framework/src/support/lottery.rs:22](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/support/lottery.rs:22) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Support/Lottery.php:85](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Support/Lottery.php:85) | 补齐原名和契约，并补成功／失败对照测试 |
| C05 | 机制差异 | P2 | Macroable | 只有 ResponseFactory 等局部宏注册；没有通用 Macroable trait 和 PHP 任意成员动态转发 | 不能把一个类存在 macro 名称当成 Collection/Str/Request 等均支持宏 | [vendor/openrust-framework/src/http/response_factory.rs:41](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/response_factory.rs:41) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Macroable/Traits/Macroable.php:12](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Macroable/Traits/Macroable.php:12) | 逐类建立宏支持矩阵；按 Rust 能力提供明确调用入口，不伪造任意动态方法 |
| C06 | 能力及语言适配 | P2 | Concurrency | 仅 process/sync，无 fork；任务须显式 Registry 注册并序列化输入，不能直接传任意闭包到子进程 | 驱动名和任务输入方式不完全相同 | [vendor/openrust-framework/src/concurrency/facade.rs:74](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/concurrency/facade.rs:74) |  | 明确记录 fork 适用边界；保留编译型注册并验收生命周期 |
| C07 | 能力缺口 | P1 | Validation / 规则全集 | 内置字符串规则只有已列 parser 分支；缺失的规则逐项列入 validation-rules.csv | alpha/ip/json/digits/decimal/gt/gte/required_with/prohibited 等会返回 InvalidRule，翻译消息存在不等于支持规则 | [vendor/openrust-framework/src/validation/rule.rs:114](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/validation/rule.rs:114) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Validation/Concerns/ValidatesAttributes.php:45](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Validation/Concerns/ValidatesAttributes.php:45) | 补齐原名和契约，并补成功／失败对照测试 |
| C08 | 接口缺口 | P2 | Validation / Factory | 缺隐式规则、依赖规则、消息替换器及 unvalidated array keys 策略原名入口 | Rule::custom 不等同扩展 Factory 的完整机制 | [vendor/openrust-framework/src/validation/factory.rs:9](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/validation/factory.rs:9) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Validation/Factory.php:212](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Validation/Factory.php:212) | 补齐原名和契约，并补成功／失败对照测试 |
| C09 | 接口缺口 | P2 | Validation / Validator | 缺规则／值／译器／异常运行期重设入口 | 复杂动态校验不能按原 API 迁移 | [vendor/openrust-framework/src/validation/validator.rs:16](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/validation/validator.rs:16) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Validation/Validator.php:1263](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Validation/Validator.php:1263) | 补齐原名和契约，并补成功／失败对照测试 |
| C10 | 额外限制 | P2 | Validation / 输入硬限制 | 1024字段、路径1024字节、展开4096、输入20MiB、深度64、匹配预算1Mi步；单字段规则64条、规则字符串4096字节 | 增加了框架级可观察拒绝条件，并非 PHP 配置的同一组限制 | [vendor/openrust-framework/src/validation/path.rs:5](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/validation/path.rs:5) |  | 逐项评估默认值和可配置性；记录与上游输入边界的差异 |
| C11 | 接口缺口 | P2 | Testing / 正文与状态断言 | 缺 assertSee/SeeText/SeeInOrder/DontSee 及 client/server error 原名入口 | 常规 HTTP 测试迁移需重写断言 | [vendor/openrust-framework/src/testing/response.rs:15](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/testing/response.rs:15) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:713](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:713) | 补齐原名和契约，并补成功／失败对照测试 |
| C12 | 接口缺口 | P2 | Testing / JSON 断言 | 缺 assertJson/count/fragment/missing/path集合及严格结构等接口 | 现有 ExactJson/JsonPath/JsonStructure 不能覆盖上游全部断言 | [vendor/openrust-framework/src/testing/response.rs:40](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/testing/response.rs:40) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:854](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:854) | 补齐原名和契约，并补成功／失败对照测试 |
| C13 | 接口缺口 | P2 | Testing / Session和验证断言 | 缺 Session 错误包、输入闪存、valid/invalid 等断言 | 不能把 assertSessionHas 与 assertJsonValidationErrors 视为完整测试能力 | [vendor/openrust-framework/src/testing/response.rs:117](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/testing/response.rs:117) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:1704](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:1704) | 补齐原名和契约，并补成功／失败对照测试 |
| C14 | 接口缺口 | P2 | Testing / 跳转头Cookie视图流断言 | 缺跳转 route/action、header缺失、Cookie过期、view及streamed等断言 | API全集未实现 | [vendor/openrust-framework/src/testing/response.rs:106](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/testing/response.rs:106) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:295](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Testing/TestResponse.php:295) | 补齐原名和契约，并补成功／失败对照测试 |
| C15 | 额外限制 | P2 | Testing / 捕获行为 | 测试响应捕获最多1MiB、五秒，测试入口为 Rust TestApp/Cargo | 长请求／大正文的测试结果和原测试体系不相同 | [docs/zh_CN/testing/http-tests.md:22](/Users/Home/Codes/Rust/openrust/docs/zh_CN/testing/http-tests.md:22) |  | 保留传输测试替代入口；评估可配置捕获限制 |
| C16 | 接口缺口 | P2 | Query / from 与 join | 缺 fromRaw/joinWhere/leftJoinWhere/rightJoinWhere 原名 | 可用其他SQL构造不代表该入口已对齐 | [vendor/openrust-framework/src/database/query/builder.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/query/builder.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:390](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:390) | 补齐原名和契约，并补成功／失败对照测试 |
| C17 | 接口缺口 | P2 | Query / 条件 | 缺 binary/raw integer/row values 及 orWhereAll/Any/None 原名 | 条件构造 API 不齐 | [vendor/openrust-framework/src/database/query/builder.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/query/builder.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:1322](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:1322) | 补齐原名和契约，并补成功／失败对照测试 |
| C18 | 接口缺口 | P2 | Query / having | 缺 havingNull/NotNull/NotBetween/嵌套 having 等原名 | 聚合条件链式接口不齐 | [vendor/openrust-framework/src/database/query/builder.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/query/builder.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:2839](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:2839) | 补齐原名和契约，并补成功／失败对照测试 |
| C19 | 接口缺口 | P2 | Query / 排序分页执行 | 缺 inRandomOrder/forPageBeforeId/AfterId/reorderDesc/rawValue/existsOr/doesntExistOr 原名 | 需按其他路径编写，调用和返回契约未等价 | [vendor/openrust-framework/src/database/query/builder.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/query/builder.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:3144](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:3144) | 补齐原名和契约，并补成功／失败对照测试 |
| C20 | 接口缺口 | P2 | Query / bindings | 缺 getRawBindings/setBindings/addBinding/mergeBindings 原名 | 底层查询扩展接入不一致 | [vendor/openrust-framework/src/database/query/builder.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/query/builder.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:4715](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Query/Builder.php:4715) | 补齐原名和契约，并补成功／失败对照测试 |
| C21 | 接口缺口 | P2 | Eloquent / Scope与Builder | 缺动态全局scope及builder替换相关原名 | 静态 globalScopes 元数据可以实现部分职责，但不是同一调用契约 | [vendor/openrust-framework/src/database/eloquent/model.rs:52](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/eloquent/model.rs:52) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Builder.php:202](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Builder.php:202) | 补齐原名和契约，并补成功／失败对照测试 |
| C22 | 接口缺口 | P2 | Eloquent / 主键与结果接口 | 缺 whereKeyNot/orWhereKey/orWhereKeyNot/soleValue/valueOrFail 原名 | 查询便利接口和失败返回契约不齐 | [vendor/openrust-framework/src/database/eloquent/builder.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/eloquent/builder.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Builder.php:311](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Builder.php:311) | 补齐原名和契约，并补成功／失败对照测试 |
| C23 | 接口缺口 | P2 | Eloquent / strict与touch策略 | 缺 shouldBeStrict/preventSilentlyDiscardingAttributes/preventAccessingMissingAttributes/withoutTouching 等原名 | 已支持 preventsLazyLoading 不等于全部严格模式 | [vendor/openrust-framework/src/database/eloquent/model.rs:33](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/eloquent/model.rs:33) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Model.php:585](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Model.php:585) | 补齐原名和契约，并补成功／失败对照测试 |
| C24 | 接口缺口 | P2 | Eloquent / 保存删除变体 | 缺 updateOrFail/updateQuietly/saveOrIgnore/saveOrFail/deleteOrFail 原名 | Result 风格可能承载错误，但方法变体及事务职责不能自动认为相同 | [vendor/openrust-framework/src/database/eloquent/model.rs:33](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/eloquent/model.rs:33) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Model.php:1200](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Model.php:1200) | 补齐原名和契约，并补成功／失败对照测试 |
| C25 | 接口缺口 | P2 | Eloquent / 关系聚合 | 缺 loadMorphMax/Min/Sum/Avg 原名 | 多态关系聚合入口不全 | [vendor/openrust-framework/src/database/eloquent/model.rs:33](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/eloquent/model.rs:33) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Model.php:1063](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Database/Eloquent/Model.php:1063) | 补齐原名和契约，并补成功／失败对照测试 |
| C26 | 接口缺口 | P2 | Http Client / 配置便利入口 | 缺 withUserAgent/withNtlmAuth/withoutVerifying 原名 | withHeader 可设置 User-Agent，不能由此声称该原名接口存在；NTLM/TLS策略需另外核对底层替代 | [vendor/openrust-framework/src/http/client/pending_request.rs:79](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/client/pending_request.rs:79) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Http/Client/PendingRequest.php:551](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Http/Client/PendingRequest.php:551) | 补齐原名和契约，并补成功／失败对照测试 |
| C27 | 行为及签名差异 | P1 | Http Client / sink | 先完成响应体缓冲，再 tokio::fs::write 到路径；非传输中的流式落盘 | 大文件内存、失败中间状态、文件句柄sink输入均不等价；默认body_limit为usize::MAX，不是固定小容量上限 | [vendor/openrust-framework/src/http/client/pending_request.rs:542](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/client/pending_request.rs:542) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Http/Client/PendingRequest.php:630](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Http/Client/PendingRequest.php:630) | 沿用现有传输链实现真正流式sink并补大文件／中断验收 |
| C28 | 接口缺口 | P2 | Routing / URL入口 | 缺 secureAsset/assetFrom/getDefaultParameters/useOrigin/useAssetOrigin 原名 | 已有相对签名 SignatureMode，不重开相对签名缺失；这里仅列其他缺口 | [vendor/openrust-framework/src/routing/url_generator.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/routing/url_generator.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Routing/UrlGenerator.php:300](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Routing/UrlGenerator.php:300) | 补齐原名和契约，并补成功／失败对照测试 |
| C29 | 接口缺口 | P2 | Http Request / resolver入口 | 缺 getUserResolver/getRouteResolver/setRouteResolver 原名 | Request::user 已存在；不能把用户读取已支持与可替换resolver等同 | [vendor/openrust-framework/src/http/request.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/request.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Http/Request.php:735](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Http/Request.php:735) | 补齐原名和契约，并补成功／失败对照测试 |
| C30 | 接口缺口 | P2 | Events / 扩展入口 | 缺 hasWildcardListeners/setQueueResolver/setTransactionManagerResolver/getRawListeners 原名 | 监听器内省及注入接口不同 | [vendor/openrust-framework/src/events/dispatcher.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/events/dispatcher.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Events/Dispatcher.php:187](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Events/Dispatcher.php:187) | 补齐原名和契约，并补成功／失败对照测试 |
| C31 | 驱动缺口 | P2 | Queue / 失败存储 | 只装配 null/database-uuids，缺数字ID database、file、dynamodb failed provider | 对应 queue.failed.driver 无法直接配置使用 | [vendor/openrust-framework/src/queue/queue_service_provider.rs:63](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/queue/queue_service_provider.rs:63) |  | 补齐原名和契约，并补成功／失败对照测试 |
| C32 | 接口缺口 | P2 | Process / fake断言 | 缺 assertRanInOrder/assertNotRan/assertNothingRan 原名 | 进程模拟断言未完整移植 | [vendor/openrust-framework/src/process/factory.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/process/factory.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Process/Factory.php:226](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Process/Factory.php:226) | 补齐原名和契约，并补成功／失败对照测试 |
| C33 | 接口缺口 | P2 | Mail / Manager | 缺 forgetMailers 原名 | 已有邮件原名修复不代表Manager全部入口完成 | [vendor/openrust-framework/src/mail/mail_manager.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/mail/mail_manager.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Mail/MailManager.php:631](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Mail/MailManager.php:631) | 补齐原名和契约，并补成功／失败对照测试 |
| C34 | 接口缺口 | P2 | Translation / 扩展接口 | 缺 getSelector/setSelector/getLoader 原名 | 自定义复数选择器及Loader读取入口不齐；getLocale/setLocale已修复 | [vendor/openrust-framework/src/translation/translator.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/translation/translator.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Translation/Translator.php:518](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Translation/Translator.php:518) | 补齐原名和契约，并补成功／失败对照测试 |
| C35 | 接口及驱动适配 | P2 | Image / 驱动及转换 | 使用原生 image 驱动和固定 Transformation enum；无 transformUsing/usingGd/usingImagick；水平垂直翻转用 flipHorizontally/Vertically，缺 flop 原名 | 基本图像能力存在；驱动、转换扩展及部分命名不1:1 | [vendor/openrust-framework/src/image/instance.rs:116](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/image/instance.rs:116) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Image/ImageManager.php:142](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Image/ImageManager.php:142) | 补齐原名和契约，并补成功／失败对照测试 |
| C36 | 额外限制与行为适配 | P2 | Image / 输入限制 | 输入32MiB、每边16384、单图2400万像素，动画1024帧／9600万总像素；JXL零延迟归一1ms | 增加固定运行边界；像素／色彩／动画语义需按驱动逐项对比 | [docs/zh_CN/digging-deeper/images.md:29](/Users/Home/Codes/Rust/openrust/docs/zh_CN/digging-deeper/images.md:29) |  | 保留必要防护并明确配置和兼容边界，不能宣称所有编解码逐像素等价 |
| C37 | 已验收 | P1 | Reverb / 用户登录 | `pusher:signin`、套接字身份及定向投递已接通 | HTTP／Artisan／Echo、HTTPS 及两节点 Redis 实测拒绝、篡改、重放、隔离和重连 | [验收记录](../audits/08-02/README.md#user-sign-in) |  | 托管实例另按发布条件查验 |
| C38 | 额外行为 | P2 | Translation / 语言标识 | LanguageIdentifier规范化语言，zh-Hans归并zh_CN、zh-Hant归并zh_TW并输出下划线；上游保留传入locale，不做此ICU强制规范化 | 语言目录、返回值、事件、空值／非法标签拒绝行为不同；BCP47迁移尚是并行计划，不能提前写成已完成 | [vendor/openrust-framework/src/translation/locale.rs:25](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/translation/locale.rs:25) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Translation/Translator.php:576](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Translation/Translator.php:576) | 按当前语言标识决策处理，保留上游调用行为映射和目录迁移证据 |
| C39 | 接口缺口 | P2 | Pagination / 静态resolver接口 | 通过PageOptions和当前请求取得分页数据；缺currentPathResolver/currentPageResolver/queryStringResolver等原名 | 可分页不等于兼容全部全局resolver定制接口 | [vendor/openrust-framework/src/pagination/mod.rs:33](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/pagination/mod.rs:33) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Pagination/AbstractPaginator.php:511](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Pagination/AbstractPaginator.php:511) | 补齐原名和契约，并补成功／失败对照测试 |
| C40 | 原名未保留 | P2 | Cache / Lock契约命名 | Lock公开契约为force_release/current_owner；LockProvider为restore_lock，未给出全部对应camelCase入口 | Facade::restoreLock已存在，但拿到Box<dyn Lock>不能调用上游forceRelease；功能存在而名称不齐 | [vendor/openrust-framework/src/contracts/cache/lock.rs:11](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/contracts/cache/lock.rs:11) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Contracts/Cache/Lock.php:45](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Contracts/Cache/Lock.php:45) | 在现有trait统一原名／兼容映射，并回归所有锁后端，不另造锁实现 |
| C41 | 额外限制 | P2 | Hashing / 执行上限 | 默认ExecutionLimits限制bcrypt成本16、Argon内存262144KiB/时间10/线程4 | 可拒绝上游允许生成或校验的高成本哈希；与默认成本相同并不代表可接受输入域相同 | [vendor/openrust-framework/src/hashing/driver.rs:56](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/hashing/driver.rs:56) |  | 核对生成／校验限制是否可配置，保留资源防护并明确高成本旧哈希迁移边界 |
| C42 | 接口缺口 | P2 | Hashing / 参数setter | 缺Bcrypt.setRounds和Argon.setMemory/setTime/setThreads原名；使用配置或HashOptions | 改变哈希成本的调用方式不同 | [vendor/openrust-framework/src/hashing/driver.rs:17](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/hashing/driver.rs:17) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Hashing/BcryptHasher.php:157](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Hashing/BcryptHasher.php:157) | 补齐原名和契约，并补成功／失败对照测试 |
| C43 | 能力及接口缺口 | P2 | Filesystem / File与原生工具类 | 有Storage/FilesystemAdapter，没有对应Filesystem工具类及File Facade完整入口 | sharedGet/replaceInFile/relativeLink/copyDirectory/cleanDirectory等本地文件工具不能按原入口使用，Rust std::fs并非相同框架API | [vendor/openrust-framework/src/filesystem/mod.rs:17](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/filesystem/mod.rs:17) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Filesystem/Filesystem.php:17](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Filesystem/Filesystem.php:17) | 补齐原名和契约，并补成功／失败对照测试 |
| C44 | 接口缺口 | P2 | Filesystem / Adapter断言与跨盘 | 缺assertExists/assertMissing/assertDirectoryEmpty/assertEmpty/fileMissing/directoryMissing/copyToDisk/moveToDisk原名 | Storage主体可用，但常用磁盘测试／便利操作不齐 | [vendor/openrust-framework/src/filesystem/filesystem_adapter.rs:22](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/filesystem/filesystem_adapter.rs:22) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Filesystem/FilesystemAdapter.php:131](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Filesystem/FilesystemAdapter.php:131) | 补齐原名和契约，并补成功／失败对照测试 |
| C45 | 接口缺口 | P2 | Auth / Gate与Response | Gate无getPolicyFor/guessPolicyNamesUsing/resolvePolicy原名；Response无withStatus/asNotFound修改入口 | 已有typed policy注册和denyWithStatus/denyAsNotFound，调用和动态策略发现不等价 | [vendor/openrust-framework/src/auth/access/gate.rs:160](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/auth/access/gate.rs:160) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Auth/Access/Gate.php:653](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Auth/Access/Gate.php:653) | 补齐原名和契约，并补成功／失败对照测试 |
| C46 | 接口缺口 | P2 | Auth / SessionGuard其余API | 缺attemptWhen/getLastAttempted/setRememberDuration/getSession/getRequest/getTimebox原名 | 已有attempt与登录主流程不能代表全部条件登录／内省／运行期策略接口 | [vendor/openrust-framework/src/auth/session_guard.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/auth/session_guard.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Auth/SessionGuard.php:470](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Auth/SessionGuard.php:470) | 补齐原名和契约，并补成功／失败对照测试 |
| C47 | 接口缺口 | P2 | Auth / Manager其余API | 缺resolveUsersUsing/hasResolvedGuards/forgetGuards原名 | 请求隔离缓存存在，但不能按上游接口配置用户解析器及清除守卫缓存 | [vendor/openrust-framework/src/auth/auth_manager.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/auth/auth_manager.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Auth/AuthManager.php:260](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Auth/AuthManager.php:260) | 补齐原名和契约，并补成功／失败对照测试 |
| C48 | 接口缺口 | P2 | Notifications / Manager与关系入口 | 缺ChannelManager.deliversVia/deliverVia和readNotifications/unreadNotifications等原名 | 已有通知发送、数据库通知及typed关系不等于原API全集 | [vendor/openrust-framework/src/notifications/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/notifications/mod.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Notifications/ChannelManager.php:168](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Notifications/ChannelManager.php:168) | 补齐原名和契约，并补成功／失败对照测试 |
| C49 | 接口及后端适配 | P2 | Log / 原生日志访问 | 缺Logger.getLogger及LogManager.getChannels原名 | 底层非Monolog，无法直接返回PHP对象；已解析channel的内省接口仍需明确映射 | [vendor/openrust-framework/src/log/log_manager.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/log/log_manager.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Log/LogManager.php:691](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Log/LogManager.php:691) | 区分PHP后端不适用与可提供的channel内省，记录typed对应接口 |
| C50 | 接口缺口 | P2 | Session / Manager与handler入口 | 缺shouldBlock/blockDriver/defaultRouteBlockLockSeconds/defaultRouteBlockWaitSeconds/getSessionConfig原名 | Session阻塞能力已实现；这里是其公开配置读取接口缺口，不能误报为不支持锁 | [vendor/openrust-framework/src/session/session_manager.rs:97](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/session/session_manager.rs:97) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Session/SessionManager.php:230](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Session/SessionManager.php:230) | 补齐原名和契约，并补成功／失败对照测试 |
| C51 | 接口缺口 | P2 | Bus / Queueable入口 | 缺allOnConnection/allOnQueue/withoutDelay/beforeCommit/withDeduplicator原名 | 现有typed Job/Options/Chain有部分对应职责；链级传播和调用兼容仍须建立映射 | [vendor/openrust-framework/src/bus/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/bus/mod.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Bus/Queueable.php:172](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Bus/Queueable.php:172) | 补齐原名和契约，并补成功／失败对照测试 |
| C52 | 额外限制 | P2 | Http Request / 固定解析限制 | 请求正文8MiB、文本字段1MiB、字段1024的原生固定限制 | 独立于PHP.ini post_max_size/upload_max_filesize/max_input_vars和前置服务器；分块正文也受原生读取上限限制 | [vendor/openrust-framework/src/http/request/input.rs:15](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/request/input.rs:15) |  | 建立可配置请求限制与反向代理对应关系；逐项记录同上游输入域的差异 |
| C53 | 签名及生命周期差异 | P2 | Pipeline / 调用方式 | 没有via(method)与setContainer；只接收typed回调；withinTransaction接受connection和destination并立即执行，上游则设置事务选项后继续链式then | 即使方法同名，参数、返回类型与执行时机仍不同；全局同名方法扫描会漏掉这一类 | [vendor/openrust-framework/src/pipeline.rs:117](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/pipeline.rs:117) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Pipeline/Pipeline.php:265](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Pipeline/Pipeline.php:265) | 明确区分编译型pipe表达方式与可保留的链式事务装配职责，并补对照消费示例 |
| C54 | 接口缺口 | P2 | Cache / RateLimiter便利接口 | 缺resetAttempts/retriesLeft/cleanRateLimiterKey原名 | 已有清理／剩余次数逻辑不能替代所有原名入口 | [vendor/openrust-framework/src/cache/rate_limiter.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/cache/rate_limiter.rs:1) | [target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Cache/RateLimiter.php:216](/Users/Home/Codes/Rust/openrust/target/tmp/laravel-code-audit-20261121/laravel-framework/src/Illuminate/Cache/RateLimiter.php:216) | 补齐原名和契约，并补成功／失败对照测试 |

#### 缺失的内置字符串验证规则（逐项）

`accepted_if`、`declined`、`declined_if`、`active_url`、`ascii`、`before`、`before_or_equal`、`after`、`after_or_equal`、`alpha`、`alpha_dash`、`alpha_num`、`array_keys`、`list`、`required_array_keys`、`contains`、`doesnt_contain`、`date_format`、`date_equals`、`decimal`、`different`、`digits`、`digits_between`、`distinct`、`filled`、`gt`、`lt`、`gte`、`lte`、`lowercase`、`uppercase`、`hex_color`、`in_array`、`in_array_keys`、`ip`、`ipv4`、`ipv6`、`mac_address`、`json`、`max_digits`、`min_digits`、`missing`、`missing_if`、`missing_unless`、`missing_with`、`missing_with_all`、`multiple_of`、`not_in`、`present_if`、`present_unless`、`present_with`、`present_with_all`、`not_regex`、`required_if_accepted`、`required_if_declined`、`prohibited`、`prohibited_if`、`prohibited_if_accepted`、`prohibited_if_declined`、`prohibited_unless`、`prohibits`、`exclude`、`exclude_unless`、`required_unless`、`exclude_with`、`exclude_without`、`required_with`、`required_with_all`、`required_without`、`required_without_all`、`same`、`starts_with`、`doesnt_start_with`、`ends_with`、`doesnt_end_with`、`timezone`、`ulid`。

本表只覆盖固定 `ValidatesAttributes` 的内置字符串规则；`current_password`、Password／Enum等对象规则需另查对应对象实现，不能因不在该trait里判缺失。`integer`浮点转换、`regex`布尔／null等已修复项不重新列缺陷；完整选项、PCRE修饰符、日期自然语言和PHP类型转换仍须差分验证。

### 语言与运行时适配（同样不是字面1:1）

| 编号 | 范围 | 差异 | 证据 |
|---|---|---|---|
| R01 | 运行时与目录 | Cargo/模块/可执行文件替代 PHP/Composer/autoload；文件 .rs 与模块 mod.rs 不是PHP文件1:1文本翻译 | [Cargo.toml:1](/Users/Home/Codes/Rust/openrust/Cargo.toml:1) |
| R02 | 启动装配 | 显式 withConfig/withPackages/withMigrations/withSeeders/withCommands 注册；编译型入口替代PHP运行时发现 | [bootstrap/app.rs:13](/Users/Home/Codes/Rust/openrust/bootstrap/app.rs:13) |
| R03 | 容器与反射 | 类型化 binding/Arc/descriptor/异步解析，非PHP Reflection 任意类型和构造器自动注入 | [vendor/openrust-framework/src/container/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/container/mod.rs:1) |
| R04 | 包发现 | Cargo编译期发现和features替代Composer动态包扫描 | [vendor/openrust-package-discovery/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-package-discovery/src/lib.rs:1) |
| R05 | 异步与异常 | I/O为Future/Result，所有权借用、泛型及Option表达可空与失败；签名不逐字1:1 | [vendor/openrust-framework/src/contracts/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/contracts/mod.rs:1) |
| R06 | ORM模型 | static ModelMetadata/ModelState/显式trait关系取代PHP动态属性、trait引导、任意方法与可变模型配置 | [vendor/openrust-framework/src/database/eloquent/model.rs:33](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/eloquent/model.rs:33) |
| R07 | 数据库驱动 | SQLx/TDS取代PDO，底层连接及事务句柄不同；PDO入口列候选而非机械补壳 | [vendor/openrust-framework/src/database/connection.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/connection.rs:1) |
| R08 | Blade表达式 | 仅受支持的表达式树；任意函数/静态方法/对象方法、引用别名、未注册@php/@use不支持 | [docs/zh_CN/the-basics/blade.md:585](/Users/Home/Codes/Rust/openrust/docs/zh_CN/the-basics/blade.md:585) |
| R09 | Blade扩展与缓存 | directive回调接收求值后的数据而非生成PHP源码；view:cache解析所有分支；表达式深度48，块嵌套有独立预算 | [vendor/openrust-framework/src/view/compilers/template/expressions.rs:58](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/view/compilers/template/expressions.rs:58) |
| R10 | Redis | 单Rust客户端替代 Predis/phpredis 双PHP连接器，扩展/清除原名已存在 | [vendor/openrust-framework/src/redis/redis_manager.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/redis/redis_manager.rs:1) |
| R11 | 作用域 | 常驻进程按请求／任务隔离Locale、Facade等状态，不能套用PHP进程级全局可变状态 | [vendor/openrust-framework/src/config/repository.rs:28](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/config/repository.rs:28) |
| R12 | Worker超时 | 超时取消 Rust future；future外自行启动的工作须自行管理，不等同杀死PHP Worker | [docs/zh_CN/digging-deeper/queues.md:922](/Users/Home/Codes/Rust/openrust/docs/zh_CN/digging-deeper/queues.md:922) |
| R13 | 日期时区 | Jiff原生值/内置IANA2025b；原生年份−9999至9999，不能认定任意PHP/Carbon值及系统时区更新等价 | [docs/zh_CN/digging-deeper/helpers.md:127](/Users/Home/Codes/Rust/openrust/docs/zh_CN/digging-deeper/helpers.md:127) |
| R14 | HTTP测试 | Cargo TestApp、typed HeaderMap/StatusCode/JSON结构替代PHP TestCase/动态断言DSL | [vendor/openrust-framework/src/testing/response.rs:6](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/testing/response.rs:6) |

### 项目额外改动（包含用户明确要求）

“本对话用户明确要求”仅用于当前对话可以追溯的要求；没有证据的扩展不擅自归因给用户。已接受不等于相对上游不存在差异。

| 编号 | 范围 | 额外设计 | 来源 | 证据 | 建议 |
|---|---|---|---|---|---|
| X01 | 数据库注释国际化 | 默认迁移新增表／字段／枚举值说明，经 schema 翻译键解析，随配置语言执行；固定骨架无此默认行为 | 本对话用户明确要求 | [database/migrations/2026_11_21_000000_create_sms_deliveries_table.rs:18](/Users/Home/Codes/Rust/openrust/database/migrations/2026_11_21_000000_create_sms_deliveries_table.rs:18) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X02 | 三语与可扩展语言 | 随项目提供 en/zh_CN/zh_TW 的schema等资源及三语文档，非上游默认资源集合 | 本对话用户明确要求 | [lang/zh_CN/schema.json:1](/Users/Home/Codes/Rust/openrust/lang/zh_CN/schema.json:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X03 | 微信网站扫码 | 增加 weixinweb，配置归 services.wechat.web | 本对话用户明确要求 | [vendor/openrust-socialite/src/manager.rs:60](/Users/Home/Codes/Rust/openrust/vendor/openrust-socialite/src/manager.rs:60) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X04 | 微信公众号网页授权 | 增加 weixin，配置归 services.wechat.official_account | 本对话用户明确要求 | [vendor/openrust-socialite/src/manager.rs:59](/Users/Home/Codes/Rust/openrust/vendor/openrust-socialite/src/manager.rs:59) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X05 | 微信小程序 | 独立 miniApp/code2session 登录，配置归 services.wechat.mini_app；不是浏览器OAuth驱动 | 本对话用户明确要求 | [vendor/openrust-socialite/src/manager.rs:36](/Users/Home/Codes/Rust/openrust/vendor/openrust-socialite/src/manager.rs:36) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X06 | QQ登录 | 增加 qq 驱动；原生Socialite默认驱动集合之外 | 本对话用户明确要求 | [vendor/openrust-socialite/src/two/qq_provider.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-socialite/src/two/qq_provider.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X07 | 品牌与中文规范 | 公开代码／文档以OpenRust为主体；简体中文提示／注释／配置组块说明，不逐字保留上游品牌及英文文案 | 本对话用户明确要求 | [.agents/project/conventions.md:71](/Users/Home/Codes/Rust/openrust/.agents/project/conventions.md:71) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X08 | 工具链管理 | 删除rust-toolchain.toml，仅保留Cargo rust-version；本项目日常Rust1.94、数据库／Redis验收及构建清理规范 | 本对话用户明确要求 | [Cargo.toml:5](/Users/Home/Codes/Rust/openrust/Cargo.toml:5) | 工程约定，不作为运行时缺陷；保留配置／文档一致性 |
| X09 | 默认数据库名 | 未配置DB_DATABASE时由APP_NAME归一、去前导数字并限制63字节；上游骨架各SQL连接为固定默认名 | 项目现有扩展；本次不推定由用户明确要求 | [config/database.rs:154](/Users/Home/Codes/Rust/openrust/config/database.rs:154) | 明确默认值差异；是否恢复上游语义由后续任务决定 |
| X10 | 应用配置额外键 | version/host/port/prefer_app_url/frontend_url/disabled_runners/public_path；增加APP_VERSION/HOST/PORT/PUBLIC_PATH及FRONTEND_URL | 项目现有扩展；本次不推定由用户明确要求 | [config/app.rs:44](/Users/Home/Codes/Rust/openrust/config/app.rs:44) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X11 | 可配置时区与算法 | APP_TIMEZONE/APP_CIPHER；固定应用骨架timeZone=UTC、cipher=AES-256-CBC是字面默认，不读取这两个环境变量 | 项目现有扩展；本次不推定由用户明确要求 | [config/app.rs:82](/Users/Home/Codes/Rust/openrust/config/app.rs:82) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X12 | 公开URL缺省值 | 缺APP_URL时按监听地址／8000推导http://localhost:8000；上游骨架默认http://localhost | 项目现有扩展；本次不推定由用户明确要求 | [config/app.rs:148](/Users/Home/Codes/Rust/openrust/config/app.rs:148) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X13 | 默认首页语言策略 | 默认全局SetLocale协商浏览器语言，并由WelcomeController输出三语首页；非上游骨架默认welcome模板路由 | 项目现有扩展；本次不推定由用户明确要求 | [bootstrap/app.rs:26](/Users/Home/Codes/Rust/openrust/bootstrap/app.rs:26) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X14 | 静态网站磁盘 | 根web路由默认staticDisk(web/public)，原生静态服务和磁盘配置替代前置Web服务器部分职责 | 项目现有扩展；本次不推定由用户明确要求 | [routes/web.rs:7](/Users/Home/Codes/Rust/openrust/routes/web.rs:7) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X15 | SMS Manager | 统一多厂商短信Manager/Outbox/幂等提交、状态恢复和worker处理；非Laravel核心统一SmsManager | 项目现有扩展；本次不推定由用户明确要求 | [vendor/openrust-framework/src/notifications/sms/sms_manager.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/notifications/sms/sms_manager.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X16 | 默认sms_deliveries表 | 根应用自动扫描的迁移新增sms_deliveries，启用迁移即出现；上游默认应用无此表 | 项目现有扩展；本次不推定由用户明确要求 | [build.rs:19](/Users/Home/Codes/Rust/openrust/build.rs:19) | 应评估把可选扩展的表迁移移到其Provider；不直接删除用户功能 |
| X17 | gRPC | 独立tonic服务／客户端、config/grpc.rs和路由装配，非Laravel核心模块 | 项目现有扩展；本次不推定由用户明确要求 | [config/grpc.rs:1](/Users/Home/Codes/Rust/openrust/config/grpc.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X18 | 微信／支付宝支付 | 原生pay包的直连商户支付，不是Laravel核心能力，亦非完整Yansongda SDK | 项目现有扩展；本次不推定由用户明确要求 | [vendor/openrust-pay/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-pay/src/lib.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X19 | OIDC RP/OP/SSO | 独立oidc包，职责超出Socialite与Passport核心移植范围 | 项目现有扩展；本次不推定由用户明确要求 | [vendor/openrust-oidc/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-oidc/src/lib.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X20 | 动态设置 | Spatie启发的typed group数据库设置；每组256属性/1MiB、请求任务缓存，不是Laravel核心Config | 项目现有扩展；本次不推定由用户明确要求 | [vendor/openrust-settings/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-settings/src/lib.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X21 | 数据库翻译 | Spatie translation-loader启发的language_lines及显式DatabaseLoader；不是核心默认文件Loader | 项目现有扩展；本次不推定由用户明确要求 | [vendor/openrust-localization-database/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-localization-database/src/lib.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X22 | 操作审计 | Spatie activitylog启发的activitylog包及可选属性脱敏，不是Laravel核心组件 | 项目现有扩展；本次不推定由用户明确要求 | [vendor/openrust-activitylog/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-activitylog/src/lib.rs:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X23 | 额外搜索入口 | 框架原生数据库全文搜索接口，与Scout CollectionEngine及官方外部驱动集合分别存在 | 项目现有扩展；本次不推定由用户明确要求 | [docs/zh_CN/digging-deeper/search.md:1](/Users/Home/Codes/Rust/openrust/docs/zh_CN/digging-deeper/search.md:1) | 保留并在扩展边界标明，不计入核心1:1完成度 |
| X24 | 本地依赖补丁 | pcre2、sqlx及图像等本地patch仅为Rust依赖兼容／能力补足；与PHP供应链不同 | 项目现有扩展；本次不推定由用户明确要求 | [Cargo.toml:21](/Users/Home/Codes/Rust/openrust/Cargo.toml:21) | 保留并在扩展边界标明，不计入核心1:1完成度 |

### 生态缺失／部分支持（不是全部属于框架核心）

如Pint、Octane等依赖PHP运行时的工具，可以采用Rust替代；这仍然需要列入差异清单，但不能统称为核心代码缺陷。

| 编号 | 范围 | 现状 | 文档证据 |
|---|---|---|---|
| E01 | MongoDB | **当前源码未提供。** 当前数据库层没有 MongoDB 驱动、BSON 查询构造器或 MongoDB Eloquent 适配器。SQL Eloquent API 不代表支持 MongoDB。 | [docs/zh_CN/database/mongodb.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/database/mongodb.md:5) |
| E02 | 资源构建／Vite | **部分原生支持。** Blade 支持文档所述的 @fonts 消费 version 1 Vite 字体 manifest。尚未提供完整 Vite 集成、JavaScript／CSS 入口 manifest 解析器或前端开发服务器生命周期。 | [docs/zh_CN/the-basics/vite.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/the-basics/vite.md:5) |
| E03 | 入门套件 | **当前源码未提供。** 尚未提供现成套件 UI、控制台页面或 React／Vue／Livewire 套件。原生 init 向导与 Fortify 提供应用装配和无界面认证，页面由应用自行实现。 | [docs/zh_CN/getting-started/starter-kits.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/getting-started/starter-kits.md:5) |
| E04 | 前端 | **部分原生支持。** 已有服务端 Blade 视图、公共文件与 JSON 响应。当前源码没有 Vue／React 应用脚手架、Inertia 适配器或前端包管理工作流。 | [docs/zh_CN/getting-started/frontend.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/getting-started/frontend.md:5) |
| E05 | Agent 开发 | **未提供。** OpenRust 没有框架 AI agent 运行时或 AI 服务安装器。应用可通过自身代码集成外部 AI 服务。 | [docs/zh_CN/getting-started/ai.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/getting-started/ai.md:5) |
| E06 | MCP | **当前源码未提供。** 尚未提供 MCP 服务端／客户端传输、工具发现或 MCP 认证层。 | [docs/zh_CN/ai/mcp.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/ai/mcp.md:5) |
| E07 | AI SDK | **部分原生支持。** 可选 AI SDK 已提供两个非流式文本协议、具名 Provider、Agent 和文本 Fake。流式、工具、其他能力和对外网关待验收。 | [AI SDK](../../../docs/zh-Hans/ai/ai-sdk.md) |
| E08 | Boost | **当前源码未提供。** 尚未提供 Boost 集成、自动生成 agent 指引或工具安装命令。 | [docs/zh_CN/ai/boost.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/ai/boost.md:5) |
| E09 | Head | **当前源码未提供。** 尚未提供独立 Head 包或 Head 服务 API。页面 head 标记可在 Blade 布局与组件中编写。 | [docs/zh_CN/packages/head.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/head.md:5) |
| E10 | 浏览器测试／Dusk | **未提供。** OpenRust 没有 Dusk 包、WebDriver 管理器或 `dusk` Artisan 命令。可使用外部浏览器测试工具测试正在运行的应用。 | [docs/zh_CN/packages/dusk.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/dusk.md:5) |
| E11 | Envoy | **当前源码未提供。** 尚未提供 Envoy 任务文件解析器或远程部署命令。原生进程与并发服务可执行应用自己的命令，不是 Envoy 任务运行时。 | [docs/zh_CN/packages/envoy.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/envoy.md:5) |
| E12 | Pint | **当前源码未提供。** Rust 源码使用 rustfmt 格式化并通过 Clippy 检查。尚未提供 Pint 可执行文件、PHP 格式化器或 pint Artisan 命令。 | [docs/zh_CN/packages/pint.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/pint.md:5) |
| E13 | Mix | **当前源码未提供。** 尚未提供 Mix／Webpack 集成、mix helper 或 Mix manifest 读取器。应用可使用自己的工具构建资源并从 public 目录提供。 | [docs/zh_CN/packages/mix.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/mix.md:5) |
| E14 | Folio | **当前源码未提供。** 尚未提供 Folio 文件页面路由器。使用原生路由层显式注册路由并渲染 Blade 视图。 | [docs/zh_CN/packages/folio.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/folio.md:5) |
| E15 | Octane | **当前源码未提供。** OpenRust 通过主应用进程启动原生 Rust HTTP 服务。尚未提供 Octane 包、Swoole／RoadRunner 适配器或 octane 命令。 | [docs/zh_CN/packages/octane.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/octane.md:5) |
| E16 | Sail | **当前源码未提供。** 仓库提供 Docker／Compose 部署文件，没有 Sail 包装器或 sail 命令。请按实际容器装配与持久化存储说明使用。 | [docs/zh_CN/packages/sail.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/sail.md:5) |
| E17 | Prompts | **部分原生支持。** 原生控制台输入、确认、选项与秘密输入见 Artisan。尚未提供完整 Laravel Prompts 移植或独立 Prompts 包。 | [docs/zh_CN/packages/prompts.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/prompts.md:5) |
| E18 | Valet | **当前源码未提供。** 尚未提供 Valet DNS／TLS 守护进程、站点 parking 集成或 valet 命令。使用原生应用监听器或自行配置反向代理。 | [docs/zh_CN/packages/valet.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/valet.md:5) |
| E19 | Homestead | **当前源码未提供。** 尚未提供 Homestead 虚拟机镜像、Vagrant 配置或虚拟机供应命令。 | [docs/zh_CN/packages/homestead.md:5](/Users/Home/Codes/Rust/openrust/docs/zh_CN/packages/homestead.md:5) |

### 全部核心模块覆盖表

每行均进入文件／类型／方法声明清点。候选为0也不能证明同名API、签名、状态生命周期和错误行为已经全部等价。

| 模块 | 方法声明数 | 原名缺失候选 | 裁决边界 | 本地入口 |
|---|---|---|---|---|
| Auth | 257 | 49 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/auth/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/auth/mod.rs:1) |
| Broadcasting | 108 | 24 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/broadcasting/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/broadcasting/mod.rs:1) |
| Bus | 158 | 36 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/bus/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/bus/mod.rs:1) |
| Cache | 448 | 38 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/cache/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/cache/mod.rs:1) |
| Collections | 494 | 1 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/support/collection.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/support/collection.rs:1) |
| Concurrency | 17 | 6 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/concurrency/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/concurrency/mod.rs:1) |
| Conditionable | 7 | 1 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/support/collection.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/support/collection.rs:1) |
| Config | 18 | 0 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/config/repository.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/config/repository.rs:1) |
| Console | 301 | 94 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/console/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/console/mod.rs:1) |
| Container | 94 | 4 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/container/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/container/mod.rs:1) |
| Contracts | 569 | 62 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/contracts/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/contracts/mod.rs:1) |
| Cookie | 24 | 0 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/cookie/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/cookie/mod.rs:1) |
| Database | 2277 | 891 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/database/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/database/mod.rs:1) |
| Encryption | 14 | 0 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/encryption/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/encryption/mod.rs:1) |
| Events | 52 | 12 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/events/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/events/mod.rs:1) |
| Filesystem | 173 | 42 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/filesystem/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/filesystem/mod.rs:1) |
| Foundation | 861 | 331 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/foundation/application.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/foundation/application.rs:1) |
| Hashing | 29 | 4 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/hashing/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/hashing/mod.rs:1) |
| Http | 521 | 107 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/http/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/mod.rs:1) |
| Image | 80 | 8 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/image/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/image/mod.rs:1) |
| JsonSchema | 46 | 4 | 确认整模块缺失 | [vendor/openrust-framework/src/lib.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/lib.rs:1) |
| Log | 89 | 4 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/log/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/log/mod.rs:1) |
| Macroable | 6 | 0 | 动态宏覆盖存在机制差异 | [vendor/openrust-framework/src/http/response_factory.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/http/response_factory.rs:1) |
| Mail | 228 | 42 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/mail/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/mail/mod.rs:1) |
| Notifications | 95 | 11 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/notifications/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/notifications/mod.rs:1) |
| Pagination | 142 | 17 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/pagination/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/pagination/mod.rs:1) |
| Pipeline | 18 | 2 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/pipeline.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/pipeline.rs:1) |
| Process | 133 | 15 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/process/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/process/mod.rs:1) |
| Queue | 540 | 146 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/queue/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/queue/mod.rs:1) |
| Redis | 106 | 41 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/redis/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/redis/mod.rs:1) |
| Reflection | 7 | 7 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/container/class_descriptor.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/container/class_descriptor.rs:1) |
| Routing | 415 | 171 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/routing/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/routing/mod.rs:1) |
| Session | 149 | 29 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/session/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/session/mod.rs:1) |
| Support | 901 | 184 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/support/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/support/mod.rs:1) |
| Testing | 281 | 177 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/testing/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/testing/mod.rs:1) |
| Translation | 50 | 9 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/translation/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/translation/mod.rs:1) |
| Validation | 563 | 266 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/validation/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/validation/mod.rs:1) |
| View | 279 | 113 | 已有对应实现；原名及类型全量清点完成，语义全集未认证 | [vendor/openrust-framework/src/view/mod.rs:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/src/view/mod.rs:1) |

### 全部本地包覆盖表

下表逐包登记边界，不将历史测试日志冒充本轮重新验收；包级全部官方PHP源码／SDK接口尚未逐条映射。

| 包 | 本次登记的差异／待核对范围 | 包入口 |
|---|---|---|
| activitylog | X22；单独生态包。typed身份／事件而非PHP模型反射；见包来源与现有审计。 | [vendor/openrust-activitylog/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-activitylog/Cargo.toml:1) |
| cashier | Paddle客户绑定、厂商JSON返回、无PHP SDK类型／PDF渲染器，参见cashier-api-mapping；属于明确差异。 | [vendor/openrust-cashier/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-cashier/Cargo.toml:1) |
| fortify | 原生动作／路由／View callbacks；Passkeys凭据JSON不能跨PHP/Rust直接复用；真实服务和偶发Session失败仍有验收边界。 | [vendor/openrust-fortify/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-fortify/Cargo.toml:1) |
| framework | 本文38个核心模块及C/R/X清单；含内置可选Sanctum。 | [vendor/openrust-framework/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-framework/Cargo.toml:1) |
| horizon | 原生面板；近期索引1000、元数据retention及统计定义见文档，未证明官方面板/指标API全集等价。Redis Cluster限制本身不自动算与上游不同。 | [vendor/openrust-horizon/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-horizon/Cargo.toml:1) |
| oidc | X19；独立扩展，不冒充Laravel核心模块。 | [vendor/openrust-oidc/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-oidc/Cargo.toml:1) |
| package-discovery | R04；Cargo编译期发现，不是Composer动态加载。 | [vendor/openrust-package-discovery/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-package-discovery/Cargo.toml:1) |
| pail | 原生Rust日志／Artisan入口；未做官方全部终端输出及平台适配逐项对照。 | [vendor/openrust-pail/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-pail/Cargo.toml:1) |
| passkeys | 成熟WebAuthn库；凭据存储格式与PHP不同，真机验收未完成。 | [vendor/openrust-passkeys/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-passkeys/Cargo.toml:1) |
| passport | 原生OAuth服务端／typed模型与Result；未重验所有授权流程、模型扩展和官方接口全集。 | [vendor/openrust-passport/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-passport/Cargo.toml:1) |
| pay | X18；微信APIv3/支付宝RSA2直连范围；不等同全厂商SDK。 | [vendor/openrust-pay/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-pay/Cargo.toml:1) |
| pennant | typed scope与Cargo服务发现；已有参考夹具不等于完整官方API全集对照。 | [vendor/openrust-pennant/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-pennant/Cargo.toml:1) |
| pulse | 原生HTML/JS面板替代Livewire组件，自定义卡片/布局接口不同。 | [vendor/openrust-pulse/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-pulse/Cargo.toml:1) |
| reverb | C37完整signin缺口；原生服务实现，TLS verify子集不等同Guzzle所有选项。 | [vendor/openrust-reverb/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-reverb/Cargo.toml:1) |
| scout | 内置CollectionEngine；没有内置Algolia/Meilisearch/Typesense官方驱动等价全集，允许自定义Engine。 | [vendor/openrust-scout/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-scout/Cargo.toml:1) |
| settings | X20；Spatie参考范围，非核心Config。 | [vendor/openrust-settings/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-settings/Cargo.toml:1) |
| socialite | X03–X06；请求借用、OAuth1/2显式enum分派、统一异步redirect，签名不同。 | [vendor/openrust-socialite/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-socialite/Cargo.toml:1) |
| telescope | 原生面板；source/callstack可为空、Query/Gate源码过滤缺失、multipart元数据和部分Redis操作不捕获。 | [vendor/openrust-telescope/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-telescope/Cargo.toml:1) |
| localization-database | X21；缺表明确失败和显式reload，非完整翻译后台或模型字段翻译方案。 | [vendor/openrust-localization-database/Cargo.toml:1](/Users/Home/Codes/Rust/openrust/vendor/openrust-localization-database/Cargo.toml:1) |

### 不能误报为差异的项目

- `jobs`、`job_batches`、`failed_jobs`三张表本身就是固定应用骨架的队列机制；它们不是额外设计。本次新增默认表关注的是`sms_deliveries`。
- 默认数据库配置仍是`sqlite`，不把日常PostgreSQL／MySQL验收环境误写成框架缺省驱动。应用显式环境变量会覆盖缺省值。
- API路径或`expectsJson`决定异常JSON渲染，在固定应用bootstrap也存在，不能误报为本项目独有。
- L01–L22旧缺口已经有修复／复核记录；本次列的是剩余全集缺口。Cookie／slug、邮件sendNow、认证契约、runNextJob、URL forceScheme、翻译getLocale等不凭旧报告重开。
- `Image`已存在于固定Framework13.40.0中，不能把整个图像功能算作项目独有扩展。
- Horizon不支持Redis Cluster不能仅据本地文档判定与上游不同，需比较相同上游版本和部署要求。
- 三语言资源不是语言数量上限；新增资源仍可扩展。数据库注释是在迁移执行时写入数据库，不会因为运行中的APP_LOCALE改变而自动多语切换既有物理注释。

### 尚未完成的认证范围与后续Agent闭合标准

1. **API逐项裁决仍未完成。** 全部原名缺失候选需结合最新CSV统计处理；947处PHP魔术方法需要映射；其余“名称出现”也不能直接判通过。此轮给出完整队列，没有把全部候选伪装成已经人工证实的错误。
2. **签名和默认值全集未完成。** 对每个公开API继续核对所属类／trait／Facade、重载／参数／返回值／同步异步／默认值／异常，不限于上面选定组；同时核对框架helpers、配置全集、全部Artisan参数与输出、生成文件和默认应用装配。
3. **行为全集未完成。** Query／Schema全部方言、ORM全部关系和生命周期、事务并发、缓存锁、Session、请求解析、Blade语义、日期/时区、验证消息、加密与序列化、集合比较、邮件MIME、队列故障恢复等没有在本轮全部差分运行。已有测试通过只能作为对应输入证据。
4. **生态包全集未完成。** 19个本地包须各自固定对应版本并做类／API／配置／协议／面板／命令映射；Cashier的既有API映射不能代替全部Stripe/Paddle SDK兼容。
5. **外部目标和平台。** 真实支付／OAuth与微信QQ小程序／设备Passkeys／SMTP短信／AWS商业服务、正式HTTPS及Windows最终矩阵，仍按当前todo记录等待条件；这是未验范围，不直接等同源码实现错误。Fortify偶发Session失败没有可靠根因，不写成已修复。
6. **交付与复核。** 每条候选裁决为“同名已有”“等价Rust映射”“确认缺口”“用户额外要求”“不适用”或“待证据”，给源码和正反测试。对额外功能先隔离可选装配边界，不擅自删除。修复时遵守项目TMPDIR／独占Cargo target／正常增量并发及32GB停线清理规则。

因此，本报告可以用于安排下一轮Agent核对和修复，**不能作为“所有偏差均已找齐／全框架已1:1验收”的认证**。本轮没有运行Cargo测试，没有提交或推送。
### Windows 视图断言闭包（2026-11-27）

`TestResponse::assert_view_has_where` 对应固定 `assertViewHas` 的闭包分支。点号路径使用现有视图数据路径解析，缺失键和显式空值都传入 `ViewValue::Null`。当前应用真实响应覆盖条件通过、失败和非视图时不执行闭包。Windows x64、Rust 1.95.0 的 `test_response_metadata` 7 项、同目标严格 Clippy、改动文件格式、三语站点及浏览器检查 12 项通过。模型身份比较和其余断言继续逐项核对。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)
`TestResponse::assert_json_path_where` 使用同一 JSON 点路径和空值语义，对应 `AssertableJsonString::assertPath` 的闭包分支。以 `305642cf8` 为基线，Windows x64、Rust 1.95.0 的 `test_response_assertions` 9 项、同目标严格 Clippy、改动文件格式、三语站点及浏览器 12 组通过。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php)
`TestResponse::assert_session_has_where` 与 `assert_session_has_input_where` 对应固定 Session 与闪存输入的闭包分支。真实会话覆盖已存在值、显式空值、缺失键、谓词失败及后续请求仍能读取闪存。以 `b5237ba17` 为基线，Windows x64、Rust 1.95.0 的 `test_response_assertions` 9 项、同目标严格 Clippy、改动文件格式、三语站点及浏览器 12 组通过。

`TestResponse::json_at` 与 `collect` 对应固定响应的路径读取和集合转换，复用已有有序 `Collection::from_value`。实际 HTTP 消费者覆盖对象键序、数组、标量、缺失、空值与无效 JSON。以 `c133f0346` 为基线，Windows x64、Rust 1.95.0 的 `test_response_assertions` 10 项、同目标严格 Clippy、改动文件格式、三语站点及浏览器 12 组通过。

`TestResponse::get_cookie` 对应固定响应的首个同名 Cookie 读取。真实 HTTP 响应覆盖百分号解码、路径、域、安全属性、SameSite、Partitioned、缺失、框架密文和无效密文。PHP 对象反序列化与不可从响应头推断的原始标志留在兼容边界。以 `fa9e5e8d7` 为基线，Windows x64、Rust 1.95.0 的 `test_response_metadata` 7 项、同目标严格 Clippy、改动文件格式、三语站点及浏览器 12 组通过。

`TestResponse::from_base_response` 捕获独立构造的框架响应，保留状态、响应头和原始响应类型。Rust 入口异步读取正文，与 `TestApp` 共用捕获限额及超时。以 `fcbcf7350` 为基线，Windows x64、Rust 1.95.0 的 `test_response_metadata` 和 `test_response_assertions` 共 18 项通过，包括流类型、内容、限额与超时。两目标严格 Clippy、格式、三语站点及浏览器 12 组通过。

Windows 上对照固定 `validateDateFormat` 和本机 PHP 8.2.9。输入包含 NUL 时 PHP 抛出 `ValueError`，固定规则返回失败。Rust 规则在解析格式前拒绝该输入。验证覆盖 NUL、格式候选回退、无效日期和 PHP 数字字符串比较。Windows x64、Rust 1.95.0 的 `validation_scalars` 6 项、同目标严格 Clippy 和改动文件格式通过。

查询构建器的 `sole` 与 `sole_value` 读取至多两行并区分无记录与多条记录。现有投影保留列顺序，`sole_value` 返回首列，包括 SQL NULL。Windows x64、Rust 1.95.0 的同一定向用例在 SQLite、隔离 PostgreSQL 18.7、隔离 MySQL 8.4.13 分别通过。同目标严格 Clippy、改动文件格式、三语站点与浏览器 12 组通过。[固定查询构建器](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

查询构建器 `find_or` 对应固定主键查找的回调分支。Rust 用 `FindOr` 保留记录与回调值的类型，现有选择列、查询错误和回调错误按原执行路径处理。SQLite、隔离 PostgreSQL 18.7、隔离 MySQL 8.4.13 各通过命中、未命中、回调错误和查询错误。Windows x64、Rust 1.95.0 同目标严格 Clippy、格式、三语站点与浏览器 12 组通过。

查询构建器 `get_columns`、`get_limit`、`get_offset` 暴露当前选择列、行数限制和偏移。固定上游在有联合查询时读取外层分页，未设置时返回空值。Rust 保留显式列名和原始表达式的顺序。Windows x64、Rust 1.95.0 的 `database_query` 定向用例、同目标严格 Clippy 和改动文件格式通过。

查询构建器的 `implode` 复用列读取，按结果顺序拼接字符串。SQLite、隔离 PostgreSQL 18.7 和隔离 MySQL 8.4.13 的同一用例均覆盖空值、结果顺序、空分隔符和无记录。Windows x64、Rust 1.95.0 同目标严格 Clippy、格式、三语站点与浏览器 12 组通过。

`new_query` 在原连接或事务上构造空查询，重置选择列、过滤条件和分页。SQLite、隔离 PostgreSQL 18.7、隔离 MySQL 8.4.13 各验证空查询状态和未提交写入的事务可见性。Windows x64、Rust 1.95.0 的同目标严格 Clippy 与改动文件格式通过。

`get_count_for_pagination` 开放分页计数，复用现有查询状态恢复，并支持指定单列及移除列别名。SQLite、隔离 PostgreSQL 18.7、隔离 MySQL 8.4.13 分别验证普通计数、非空列计数、分组计数和后续分页仍有效。Windows x64、Rust 1.95.0 的同目标严格 Clippy 与改动文件格式通过。多列计数及联合查询内层分页的差异待继续核对。

普通联合查询的分页计数保留首个子查询的排序、绑定和分页，只清除联合查询外层分页。SQLite、隔离 PostgreSQL 18.7、隔离 MySQL 8.4.13 均验证计数及后续原分页结果。同目标严格 Clippy 与改动文件格式通过。

Eloquent `first_or` 和 `find_or` 使用类型化 `FindOr` 返回模型或异步回调结果。SQLite、隔离 PostgreSQL 18.7 和隔离 MySQL 8.4.13 各验证模型访问器、全局作用域和回调失败的实际行为。Windows x64、Rust 1.95.0 的同目标严格 Clippy 与改动文件格式通过。

分组或 HAVING 的联表分页计数在未指定投影时选取主表列，复用固定框架的计数语义并保留原始查询投影。以 `b60148aef` 为基线，SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 均通过同一真实计数用例，覆盖别名主表和非空列计数。Windows x64、Rust 1.95.0 的同目标严格 Clippy 和逐文件格式检查通过。

查询构建器公开 `aggregate` 与 `numeric_aggregate`。前者保留驱动原值，后者将数值文本转换为整数或浮点数，并将空聚合结果转换为零。以 `0d271d975` 为基线，Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 实测整数和小数聚合、空结果、无效名称及非数值结果。同目标严格 Clippy 与格式检查通过。当前入口接受一个列标识，复合列及表达式继续核对。

通用聚合接受带绑定的 `Expression`，并通过 `aggregate_columns` 和 `numeric_aggregate_columns` 接受多项参数。以 `a00a8d5a0` 为基线，Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 验证表达式参数在查询条件之前绑定，以及多参数聚合结果。同目标严格 Clippy 与格式检查通过。

分页计数接受带参数的 `Expression` 及 `get_count_for_pagination_columns` 列表入口。以 `48151b282` 为基线，在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 实测普通和联合计数的表达式绑定顺序与原查询状态恢复。同目标严格 Clippy 和格式检查通过。测试使用单个绑定表达式，各方言多列 COUNT 语义另验。

带 DISTINCT 的普通分页计数按指定列去重，保留限定列名。以 `1d179d423` 为基线，在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证联表重复行和空值，MySQL 另验双列 DISTINCT。相关目标严格 Clippy 与格式检查通过。

`clone_query` 与 `clone_without_bindings` 复用查询快照，并借用原事务执行副本。以 `40ef8d48b` 为基线，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证副本清空目标绑定、重新绑定后读取同一事务的未提交记录、原查询的绑定仍有效，以及未知类别返回错误。严格 Clippy 与改动文件格式检查通过。

`clone_without` 通过 `QueryProperty` 清除副本的指定查询子句和分页属性。以 `3a588244b` 为基线，SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 验证清除 WHERE 后保留原绑定、通过 `clone_without_bindings` 去除参数后查询可执行，以及原事务查询仍有效。相关目标严格 Clippy 与格式检查通过。

`clean_bindings` 按原顺序提取普通参数，表达式仍由各自的 SQL 子句处理。以 `277c827b7` 为基线，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 实测混合输入中过滤表达式后重新绑定并执行查询。同目标严格 Clippy 与格式检查通过。

固定提交 `2add56e21` 的 `database_query` 在 Windows x64、Rust 1.95.0 使用 PostgreSQL 18.7 和 MySQL 8.4.13 的隔离验收脚本分别通过 24 项。同一目标也执行本地 SQLite 用例。SQL Server、PgBouncer 等额外环境依赖的分支按夹具条件等待验证。日志位于 `target/tmp/controllers-win/query-regression-*.log`。

`TestResponse::assert_session_missing_where` 补齐固定 `assertSessionMissing` 的条件分支。以 `66f1d3c34` 为基线，真实会话验证存在或缺失字段的条件通过与失败，缺失值传入 `Value::Null`。Windows x64、Rust 1.95.0 的断言目标 10 项、严格 Clippy、格式、三语构建及浏览器 12 组通过。

`TestResponse` 增加正文、响应头和会话快照诊断输出，可写入标准输出或调用者提供的 writer。以 `c250c91c5` 为基线，Windows x64、Rust 1.95.0 的 10 项真实响应断言测试验证 JSON 路径、原始正文、响应头和会话键选择，同目标严格 Clippy 及逐文件格式检查通过。终止脚本的 dd 系列继续单列。

`TestResponse` 的 `dd_body`、`dd_json`、`dd_headers` 和 `dd_session` 返回框架既有的 `HttpError::DumpAndDie`，通过错误传播终止当前测试操作。以 `4a8d739d1` 为基线，Windows x64、Rust 1.95.0 的 10 项真实响应断言测试通过，覆盖正文、JSON 路径、响应头与会话诊断。相关目标严格 Clippy 与逐文件格式检查通过。

固定 Windows x64 隔离快照以 `5cbc7aba1` 为基线，通过 Rust 1.95.0 的全工作区严格 Clippy。修正两处固定握手回调诊断、平台限定的 Cloud 与 Passport 测试代码、Validation 测试分支和环境文件 ACL 夹具。AI Live、Cloud、环境文件、HTTP WebSocket 和 Validation 共 48 项实际测试通过。Passport 安装用例通过编译检查，完整生成安装流程仍单列。逐文件格式通过，全仓格式运行仍遇到 Windows 206。此次另对固定 `5cbc7aba1` 复验 PostgreSQL 18.7 与 PgBouncer 1.26.1 的事务池实际查询，关闭具名语句跟踪，使用独立直连库与池化库并完成容器和网络回收。日志位于 `target/tmp/controllers-win/windows-clippy-*.log`、`windows-full-clippy-*.log` 和 `windows-pgbouncer.log`。

Windows 工作区格式复验基于 `88e7cf323`，修正残留的两处格式差异后 29 个工作区包全部通过。逐包使用 `cargo fmt -p <包名> --check`，其中框架包通过 Cargo 元数据列出 388 个目标入口，由同版本 Rustfmt 每批检查 25 个入口。该方式避开一次性调用的 Windows 206。

以 069b3ac7f 为基线，补齐 TestResponse 的 JSON 结构可选数据。普通和严格两种断言新增 with_data 入口，复用原有字段核对。空数据选用响应正文，空结构检查正文可解码为数组或对象。Windows x64 与 Rust 1.95.0 的 test_response_assertions 10 项及同目标严格 Clippy 通过，真实应用覆盖显式嵌套数据、空结构、响应正文回退失败。固定上游见 [TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php) 与 [AssertableJsonString](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php)。

以 9e58799e8 为基线，补齐 Eloquent Model 的 qualify_column 和 qualify_columns。列名按模型表限定，原有表限定名保留，Column::Raw 中的表达式和绑定按原顺序传入查询。Builder 复用标识符限定逻辑并继续使用自己的表别名。固定上游为 [Model](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php)。Windows x64 与 Rust 1.95.0 的 eloquent_models 在 SQLite 和隔离 MySQL 8.4.13 上共通过 3 项，包含真实查询投影及绑定读取。同目标严格 Clippy 与逐文件格式检查通过。

固定 c43fa212d 的 Windows x64 / Rust 1.95.0 已复验 C23 与 C25 的既有消费者。eloquent_strictness 覆盖严格属性和懒加载策略、应用隔离、按类型抑制 touch、嵌套、错误、panic 和并行任务。eloquent_morph_aggregates 在 SQLite 核对 load_morph_max/min/sum/avg、scope、别名、空目标和失败后的已加载关系。两个测试目标各通过 1 项。此记录裁决这批已有入口，其他数据库和其余声明继续按队列核对。

以 8073b7d5e 为基线，实现 Model::on_write_connection。它从模型常规查询出发，通过现有写连接选择保留模型配置。Windows x64 / Rust 1.95.0 的 db_facade_reads_sqlite_through_real_http_and_artisan 定向用例通过。原生 HTTP 消费者对比 SQLite 两份库文件，模型常规查询读取 170，指定写连接读取 18。同目标严格 Clippy 和逐文件格式检查通过。固定上游见 [Model](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php)。

以 48fb29c01 为基线补齐 Model::new_from_builder。复用原始属性水合，保留原值快照和现有转换，使用指定连接或原模型连接派发 retrieved。Model 列名限定使用实例表名。Windows x64 与 Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 实测覆盖原值、状态、连接选择和独立应用事件。锁定读取仍由原测试验证事务上下文，直接水合用例验证独立事件无事务。定向严格 Clippy 和格式检查通过。[固定上游 Model](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php)

更正 c43fa212d 的 MySQL 证据。早先包装器只注入通用变量，Eloquent 用例实际需专用变量，原日志的 MySQL 通过数含空跑。本批显式映射连接并启用 OPENRUST_REQUIRE_ELOQUENT_MYSQL，真实 MySQL 的 eloquent_events 和 eloquent_models 各通过 1 项，后者复验带参数的模型列投影。当前列投影也通过 SQLite 定向复验。

5faf28123 的隔离快照在 Windows x64 与 Rust 1.95.0 复验 Validation。validation_scalars 6 项通过，覆盖固定 PHP 标量规则、空值与必填调度、日期格式空字节、数字错误和参数。validation_regex_tutorial 2 项通过，覆盖固定 PHP 修饰符、未知旗标和真实 HTTP 的 regex/not_regex。更广的自然语言日期、全部 PCRE 选项及补丁迁移继续单列。

以 0e6f3c373 为基线，修正 Validation 的 PCRE 分隔符扫描。首个未转义闭合分隔符结束正文，成对分隔符计算嵌套并跳过转义字符，拒绝 NUL 分隔符。原生 PHP 7.4.3 执行 8 个边界案例，扫描流程对照 [PHP 8.5 PCRE 实现](https://github.com/php/php-src/blob/PHP-8.5/ext/pcre/php_pcre.c)。Windows x64 与 Rust 1.95.0 的 validation_regex_tutorial、validation_scalars 合计 8 项和严格 Clippy、格式检查通过。完整 PCRE 选项对照与迁移仍在待办。

以 c2030f44e 为基线，把 Validation 的 PHP 修饰符直接交给 PCRE2 的编译选项。正文开头的 (*UTF) 和 (*CRLF) 保留原位置，/u 禁用逐代码单元匹配。Windows x64 与 Rust 1.95.0 的 validation_regex_tutorial 和 validation_scalars 共通过 8 项，覆盖起始指令、锚定、UTF 限制、原语料与真实 HTTP。定向严格 Clippy、格式检查通过。[PHP 8.5 选项映射](https://github.com/php/php-src/blob/PHP-8.5/ext/pcre/php_pcre.c)

以 9254abfab 为基线，按 PHP 8.5.12 允许正则分隔符后的 CR 和 LF，并验证 CRLF 后的修饰符生效。Windows x64 与 Rust 1.95.0 的 validation_regex_tutorial 和 validation_scalars 共通过 8 项，严格 Clippy 和格式检查通过。[固定 PHP 8.5.12](https://github.com/php/php-src/blob/php-8.5.12/ext/pcre/php_pcre.c#L686)

以 fb2a2fb89 为基线，修正 date 验证规则对日期分量的检查。先独立校验解析得到的年月日，再确认完整表达式可以求值，允许合法的 24:00 跨日。以原生 PHP 8.2.9 对照 ISO 周、年月、非法日期、相对词、闰秒、时间边界、NUL 和时间戳。Windows x64 与 Rust 1.95.0 的标量和流式验证规则目标共通过 10 项，包含真实 HTTP。定向严格 Clippy 与格式检查通过。[固定 Laravel date 验证规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L583)

以 136633640 为基线补齐 Query Builder 的 dump_raw_sql 与可写入指定输出的入口。沿用 to_raw_sql 处理绑定和转义，输出后仍可执行同一查询。Windows x64、Rust 1.95.0 的 SQLite 实测核对含引号的绑定值并查询原记录。定向严格 Clippy 和格式检查通过。[固定 Query Builder dumpRawSql](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4972)

以 04002a7a2 为基线补齐 dd_raw_sql。Rust 通过返回 DatabaseError::DumpAndDie 并用 `?` 传播来终止当前操作。HTTP 使用已有调试响应返回 500 和原始 SQL，Artisan 使用已有调试输出写入 SQL 并返回退出码 1。Windows x64、Rust 1.95.0 和 SQLite 的 database_query 定向用例核对带引号的绑定值，database_sql 定向用例通过真实 TCP 请求和独立 Artisan 进程核对输出与状态。普通 dump 和 dd 仍待裁决。[固定 Query Builder ddRawSql](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4994)

以 ed8e36ccd 为基线补齐普通 dump 和 dd。查询构造器在同一次编译中取得 SQL 模板和绑定值。dump_with 用 Rust Debug 切片接收上游的可变附加参数，dump_to 支持指定输出，dd 复用上一批的终止诊断。Windows x64 与 Rust 1.95.0 的 SQLite 定向用例验证占位符、带引号的独立绑定、附加上下文及同一查询执行成功。该目标严格 Clippy 与逐文件 Rustfmt 检查通过。[固定 Query Builder dump 和 dd](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L4956)

以 ab6bef0ee 为基线补齐 for_nested_where 和 add_nested_where_query。内层构造器继承 FROM、连接和 SQL 语法，用于构造条件组，由外层执行器运行。合并保留 WHERE 的显式绑定覆盖和后续追加值，支持 AND／OR，空条件组直接跳过。Windows x64 与 Rust 1.95.0 的 database_query、query_bindings 和 query_parity 共通过 32 项，严格 Clippy 通过。新增 SQLite 用例核对别名、谓词顺序、分组绑定和事务回滚。query_parity 的专用 PostgreSQL 用例按其标注跳过。[固定 Query Builder 嵌套条件](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L2140)

在 a804467a6 上补验 Windows x64 原生 query_parity。项目 PostgreSQL 夹具启动隔离的实际 18.7 实例，显式映射 OPENRUST_TEST_QUERY_URL 并启用 OPENRUST_REQUIRE_QUERY，使用 --include-ignored 执行全部 5 项。包含 PostgreSQL 专用推断绑定、分组查询及实际数据库子查询，全部通过。新增事务用例的直接覆盖为 SQLite。日志位于 target/tmp/eloquent-hydration-win/query-nested-where-postgres.log。

以 17b469c2a 为基线扩展嵌套 WHERE 的事务回归。在 Windows x64、Rust 1.95.0 上分别连接 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13，三库均通过完整 SQL、WHERE 绑定顺序、事务内读取与回滚后的空表断言。两种外部数据库使用项目隔离夹具并显式选择驱动。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-nested-where-matrix-*。

以 1db12d95b 为基线补齐 add_where_exists_query 和 where_exists_with。四个已存在的 EXISTS 入口复用同一实现，闭包入口从外层连接的空构造器建立子查询。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均实际执行相关子查询，验证 OR NOT EXISTS、AND EXISTS、绑定顺序及事务内读取。定向严格 Clippy、Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-exists-retry-*。[固定 Query Builder EXISTS](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L2204)

以 b07096efe 为基线补齐右侧标量子查询的闭包入口 where_sub_with 和 OR 入口 or_where_sub。两个入口沿用现有的连接核对、运算符验证和绑定处理。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均在同一事务内执行相关 MAX 子查询，返回预期行并保持外层和子查询参数顺序。定向严格 Clippy 和 Rustfmt 通过。左侧标量子查询对应独立的 where 分支，仍待补齐。日志位于 target/tmp/eloquent-hydration-win/query-scalar-sub-*。[固定 Query Builder whereSub](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L2174)

以 69b36142c 为基线补齐左侧标量子查询的预构造及闭包入口。调用者可传入绑定值或明确标记的 Expression；空值使用 IS NULL 或 IS NOT NULL，空值安全等号沿用语法层的方言映射。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 均通过相关聚合、空值、表达式参数及事务回归。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-left-sub-*。SQL Server 方言的空值安全比较尚无实机结果。[固定 Query Builder where](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L931)

以 7e1d1c011 为基线增加 SQL Server 空值安全比较回归。Windows x64 与 Rust 1.95.0 已验证生成的相关子查询语句以及两个占位符的绑定顺序和次数，严格 Clippy 和 Rustfmt 通过。实机分支使用既有 OPENRUST_TEST_SQL_SERVER_URL 及 OPENRUST_REQUIRE_SQL_SERVER 入口。本机无该连接变量及现成镜像，Docker 数据盘可用约 32.4 GB，接近 32 GB 停线，因此待提供隔离 TLS 连接或镜像存储空间后执行实机分支。日志位于 target/tmp/eloquent-hydration-win/query-left-sub-sqlserver-*。

以 83a84c2a6 为基线补齐 IN／NOT IN 子查询的 OR 入口及闭包入口。沿用已有连接核对和参数处理，Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 均实际执行 OR IN 和 OR NOT IN，核对事务内的结果和参数顺序。定向严格 Clippy、Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-in-sub-*。[固定 Query Builder whereIn](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L1479)

以 5e0c34d0a 为基线补齐空值安全比较的表达式入口 where_null_safe_equals_operands。表达式中的绑定按左右顺序各加入一次，调用者可以选择 AND 或 OR。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均实际执行双表达式与空值比较，验证结果及绑定顺序。定向严格 Clippy 与 Rustfmt 通过。SQL Server 表达式分支仍待实机验证。日志位于 target/tmp/eloquent-hydration-win/query-null-operands-*。[固定 Query Builder whereNullSafeEquals](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L1443)

以 7534335aa 为基线补齐 Query Builder 的 today、before today、after today 和两种包含今天的日期比较及其 OR 入口。每次调用从应用时钟取得一次日期，并按列顺序复用。Windows x64、Rust 1.95.0 实测将 UTC 3 月 8 日 18:00 冻结为上海 3 月 9 日，通过 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 核对结果、绑定和 NULL 行。首次 PostgreSQL 实测失败，补充服务端推断 DATE 参数的类型化编码后通过。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-today-date-*。当前时刻的过去及未来查询为独立分支，仍待补齐。[固定日期条件 trait](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsWhereDateClauses.php#L127)

以 5538910fe 为基线补齐相对当前时刻的过去、未来及含当前时刻的比较和对应 OR 入口。每次调用冻结一次应用时钟，采用默认 SQL 日期格式的秒级绑定，沿用普通比较和方言参数编码。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证应用时区、早一秒、等值、晚一秒和 NULL，以及多列 AND、OR 的行结果和绑定顺序。定向严格 Clippy、Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-now-*。Eloquent 直接入口及其他作用域仍待核对。[固定日期条件 trait](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsWhereDateClauses.php#L16)

以 7ec702cca 为基线将相对日期和时刻条件接入 Eloquent Builder。两类构造器共享条件方法及应用时钟绑定，Eloquent 保留可变链式接口和全局作用域。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 均通过 Query Builder 定向复验和 Eloquent 作用域测试。Eloquent 用例核对默认软删除作用域排除记录，移除作用域后同一日期与时刻条件返回该记录。两个测试目标严格 Clippy、Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-relative-date-* 与 query-date-shared-*。

以 e9ff40269 为基线实现 Model::without_relations 和 Model::unset_relations。复制入口要求模型实现 Clone，以保留模型自己的字段。两个入口均清除实例关系缓存并解除批量自动加载关联。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 关系测试通过，覆盖源模型及同批模型保留关系、副本保留主键和连接、序列化与队列不再枚举已清关系、重新读取关系及清理新缓存。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-unset-relations-*。[固定关系契约](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Concerns/HasRelationships.php#L1177)

以 164a24255 为基线补验 Model::fresh 和 Model::refresh 的写连接。Windows x64 和 Rust 1.95.0 通过真实 HTTP 使用两份 SQLite 库，同一主键在读库和写库上具有不同标记。两种刷新都按原主键读写库。fresh 返回新模型并保留源实例尚未保存的主键修改，refresh 更新源实例并同步原始属性快照。现有同场景 Artisan 用例、定向严格 Clippy、Rustfmt 均通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-refresh-primary-*。[固定模型刷新契约](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php#L2142)

以 ef18612e5 为基线补齐模型实例查询构造入口。常规查询使用当前模型的连接、表和转换。不同入口分别控制默认预加载、关联计数、全部全局作用域和具名作用域。Windows x64、Rust 1.95.0 的 SQLite 关系及作用域、MySQL 8.4.13 关系及作用域、PostgreSQL 18.7 作用域实测通过。两目标严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-query-constructors-*。[固定模型查询构造器](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php#L1917)

以 b8a6470ed 为基线补齐从现有模型构造独立实例的 new_instance_like。复制当前表、绑定连接和实例转换规则，按常规规则批量赋值，可指定 exists。Windows x64、Rust 1.95.0 的 SQLite 和实际 MySQL 8.4.13 生命周期用例通过，验证新实例未加载关系、原始快照为空、布尔转换保留、存在状态可指定，并实际插入新记录。直接实测使用模型默认表。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-instance-final-*。[固定模型构造契约](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php#L790)

以 6e851277f 为基线补验模型自定义表。实例可用 set_table 指定静态表名，实例查询及水合保留该表，fresh 返回的模型可以继续向归档表保存。Windows x64、Rust 1.95.0 的 SQLite 与 MySQL 8.4.13 实测验证新实例插入、fresh 后更新、refresh、实例查询 create 及主表记录数。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-instance-table-*。

在 d8413433c 上用 Windows x64 与 Rust 1.95.0 复验 SQLite 和实际 MySQL 8.4.13 的 Eloquent 关系、预加载、事务刷新与自定义中间表场景。两个数据库定向用例及 eloquent_relationships 严格 Clippy 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-instance-table-relations-*。

以 f0ce352fb 为基线修复 Eloquent Collection 的自定义表来源。fresh、to_query 和聚合查询使用同一模型表，混合表集合返回明确错误，避免相同主键串表。重复模型刷新后保留表名和集合顺序。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 定向用例验证分页和游标水合、集合刷新、查询、重复主键及拒绝混合表。严格 Clippy 和 Rustfmt 通过。集合聚合的自定义表分支仍待专项测试。日志位于 target/tmp/eloquent-hydration-win/eloquent-collection-table-retry-*。[固定 Collection 源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Collection.php)

在 b5e8feb4b 上补验自定义表集合的 load_count。测试使用主表中不存在的归档主键，确保聚合从归档表读取，并验证重复主键的每个模型都收到计数。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 均通过，定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-collection-aggregate-table-*。

在 9bdf1eed8 上复验默认表的关系、预加载及集合聚合，Windows x64、Rust 1.95.0 的 SQLite 与真实 MySQL 8.4.13 定向回归和 eloquent_relationships 严格 Clippy 均通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-collection-recheck-*。

在 39b84b824 上补验 PostgreSQL 18.7。Windows x64 与 Rust 1.95.0 通过独立容器实测模型复制、实例表保存与刷新、自定义表分页和游标、集合刷新、混表拒绝和 load_count。验收目标使用通用 TIMESTAMP 列与 PostgreSQL 独立自增序列，SQLite 和 MySQL 8.4.13 同时复验通过。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-custom-table-postgres-*。

以 056c4744d 为基线修复 Eloquent 集合的数据源校验。集合中的模型逐一解析实际连接，允许指向同一连接的已绑定及未绑定实例，拒绝不同连接上的同表同主键。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 均实测通过 to_query 的同源查询及 to_query、fresh 的混合连接拒绝路径。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-collection-connection-*。

在 7e49e9b08 上复验常规 Eloquent 关系、预加载、集合刷新和聚合。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 定向用例及严格 Clippy 均通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-collection-source-regression-*。

以 d63f7b556 为基线补齐 Eloquent Collection 的单键和模型键查找备用值。find_or 与 find_model_or 沿用现有键归一化并复用 FindOr 返回类型，未命中时才调用备用闭包。Windows x64、Rust 1.95.0 的 SQLite 与 MySQL 8.4.13 关系用例通过，覆盖字符串主键命中、闭包调用次数以及不同类型模型按主键查找。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-collection-find-or-*。[固定 Collection 查找契约](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Collection.php#L32)

以 bf46c6556 为基线补齐 Model::destroy 与 Model::force_destroy。通过模型查询选取主键后逐个调用实例删除，保留生命周期事件、全局作用域及成功计数。永久删除包含已软删除行。Windows x64、Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 实测覆盖空列表、重复和不存在主键、监听器取消、软删除与永久删除计数。定向严格 Clippy 和 Rustfmt 通过。PostgreSQL 18.7 通过同目标的自定义表回归，尚未执行批量删除分支。日志位于 target/tmp/eloquent-hydration-win/eloquent-destroy-*。[固定 SoftDeletes 源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/SoftDeletes.php)

在 65092b19a 上用隔离 PostgreSQL 18.7 补验批量删除。Windows x64、Rust 1.95.0 的 model_delete_events_on_postgres 实测通过软删除、永久删除、删除事件、监听器取消及计数，并通过 SQLite、MySQL 8.4.13 同场景复验、定向严格 Clippy 和 Rustfmt。日志位于 target/tmp/eloquent-hydration-win/eloquent-destroy-postgres-*。

以 dc938fdea 为基线增加从借用的 Eloquent 集合转换主键的入口。调用方可直接传入集合，删除查询仍按调用模型的主键重新读取记录并派发生命周期事件。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 定向用例均验证集合永久删除、取消和计数。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-destroy-collection-*。

以 061173263 为基线增加 Eloquent Builder 的 create_or_first。唯一键冲突后保留原有筛选条件，从写连接回查，未命中时返回原错误。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证自定义表的插入、冲突命中和筛选拒绝。双 SQLite 库的真实 HTTP 验证回查读取写库标记。两个测试目标的严格 Clippy 与 Rustfmt 通过。SQL Server 的唯一键识别仍待专项核对。日志位于 target/tmp/eloquent-hydration-win/eloquent-create-or-first-*。[固定 Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

以 75323be32 为基线补齐 Eloquent Builder 的 create_or_restore。允许包含已软删除行并沿用唯一键冲突后的写连接回查，再调用模型的恢复生命周期。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测确认使用原记录主键并派发 Restored。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-create-or-restore-*。[固定 SoftDeletingScope 源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/SoftDeletingScope.php)

以 9ae31bfe3 为基线补齐 first_or_create 和 restore_or_create。前置查找保留构造器的连接、表、作用域及预加载。命中时不计算创建属性，未命中时复用唯一键冲突回查。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测验证已有模型命中、延迟值只求值一次、恢复原主键与 Restored 事件。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-first-or-create-*。

以 e29e96634 为基线补齐 Eloquent Builder 的 update_or_create。已有模型经常规赋值和更新生命周期保存，缺失模型沿用先查后建。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测确认更新保留原主键、刷新可见，创建时延迟值只求值一次并保留自定义表。严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-update-or-create-*。

以 151e4bbd5 为基线补齐 Eloquent Builder 的 increment_or_create，复用关系查询已使用的计数器校验和实例增量写入。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证自定义表中新建计数为 5，已有记录在原主键上改为 7，并同步写入附加属性。严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-increment-or-create-*。

以 c507e349d 为基线补齐 first_or_new 和 find_or_new。命中时返回水合模型，未命中时按当前构造器配置生成待保存实例。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 验证了查找、未保存状态、自定义表及未产生数据库写入。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-model-or-new-*。

以 7f2785c9e 为基线将 SQL Server 的重复键错误 2601 与 2627 纳入统一分类。Windows x64、Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过两个 create_or_first 调用竞争同一主键的回归，只有一个实例标记为新建。定向严格 Clippy 与 Rustfmt 通过。SQL Server 分类已编译并对照官方错误表，实际 SQL Server 回查仍缺 TLS 实例。日志位于 target/tmp/eloquent-hydration-win/eloquent-unique-race-*。[Microsoft SQL Server 错误目录](https://learn.microsoft.com/en-us/sql/relational-databases/errors-events/database-engine-events-and-errors-2000-to-2999?view=sql-server-ver17)

以 4e78391d6 为基线实现 Eloquent Builder 的 to_base。转换时保留默认关联计数并应用全局作用域，再交给底层查询执行。Windows x64、Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 验证关联计数，三库验证全局作用域与 OR 条件分组，PostgreSQL 版本为 18.7。两个测试目标的严格 Clippy、Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-to-base-*。[固定 Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

以 9f16f9214 为基线增加 Eloquent 的 get_models、hydrate 与 eager_load_relations。get_models 运行当前底层查询，调用方可显式应用作用域。hydrate 将原始属性水合并派发检索事件，预加载可独立调用。Windows x64 和 Rust 1.95.0 的 SQLite 与 MySQL 8.4.13 通过水合、原始快照和显式预加载回归，三库通过 get_models 作用域回归，PostgreSQL 为 18.7。两个测试目标严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-hydration-api-*。

以 1b85a96d2 为基线为上游 fromQuery 提供 hydrate_from_sql。该方法沿用连接的 select 和既有模型水合入口，支持具名及位置参数，按传入 SQL 返回结果。Windows x64 和 Rust 1.95.0 的 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 均验证了查询独立于构造器条件与模型作用域、水合后的存在状态与原始属性、空结果及错误传递。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-raw-hydration-*。

以 f5d8041eb 为基线补齐 find_many、find_many_or_fail 与 find_sole。批量查找沿用模型查询、作用域及集合工厂。批量严格查找按固定上游比较去重键数与结果行数，支持省略主键的投影。Windows x64 和 Rust 1.95.0 的 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 通过空列表、作用域过滤、重复键及投影、单项命中和联表多行错误的回归。SQLite 同时运行既有标量回调、键类型与取值套件。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-key-lookup-*。

以 81fc15f36 为基线修复 fill_for_insert 的实例表名继承。固定上游通过 newModelInstance 保留实例表名后生成唯一键。现有三个批量写入入口共用 fill_for_insert。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证唯一键生成读取实例表名，以及 fill_and_insert 写入该表。默认属性、转换、时间戳及其他写入入口的历史验收见五月账本。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-fill-table-*。[历史批量插入验收](../audits/05-04/README.md#eloquent-批量插入准备)

以 249cef813 为基线补齐 Eloquent latest 与 oldest。默认使用模型创建列，普通联表中限定该列所属的模型表。调用方可传入列名或带绑定的查询表达式。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 通过自定义默认列、created_at 回退、显式列、联表同名列及表达式绑定的排序结果验收。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-timestamp-order-*。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

以 bb8796cd1 为基线增加 first_where、except_model 和 except。first_where 复用比较条件和首条查询，两个排除入口分别接收单模型与模型迭代器并复用主键谓词。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证了首条查询的作用域与排序，以及模型排除的单项、多项和空输入。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-filter-lookup-*。

以 3a89dfbfa 为基线增加 first_where_nested，使用原生 Conditions 接收复合条件。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证嵌套 OR 分组与全局作用域和已有显式条件的组合，以及排序后的首条结果。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-nested-first-*。

以 f971fddbc 为基线加入 Eloquent after_query 与 apply_after_query_callbacks。Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证回调在预加载后运行、按注册顺序传递集合、向 first 返回错误，并可过滤游标、重排每个惰性批次、处理显式事务集合。get_models 保留原始水合入口。定向严格 Clippy 与 Rustfmt 通过。分页及 pluck 的回调契约尚待处理。日志位于 target/tmp/eloquent-hydration-win/eloquent-after-query-final-*。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

以 f433caa53 为基线为长度感知分页执行已水合模型集合的查询回调。回调执行后保留查询总数，零总数时跳过回调。Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13、PostgreSQL 18.7 验证过滤第一页后总数正确及零总数路径。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-after-page-*。简单分页、游标分页与 pluck 的回调仍待核对。

以 86f5a6662 为基线接入简单分页查询回调。注册回调时先水合含预读行的完整集合，再执行回调并计算下一页标记。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证回调读取三行并过滤为两行后页面无下一页。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-after-simple-*。游标分页及 pluck 待续。

以 37493bcbe 为基线接入游标分页查询回调。注册回调时先水合并预加载完整取数批次，再用回调输出裁剪页面和计算游标。Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证重排后的页面边界与下一次查询。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-after-cursor-*。pluck 回调待续。

以 19f2abedd 为基线接入 Eloquent 单列 pluck 和 after_pluck。值回调接收转换后的值列表，模型集合回调保持模型类型。Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证带表限定的选择列、转换先于回调、过滤及全局作用域。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-after-pluck-*。键控 pluck 待续。

以 5a749bf3c 为基线增加 pluck_keyed 和 after_keyed_pluck。键控入口复用有序集合及单列转换，重复键保留最后一行的值。SQLite、MySQL 8.4.13、PostgreSQL 18.7 在 Windows x64 和 Rust 1.95.0 下验证重复键、模型转换、回调替换、同列作键及全局作用域。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-keyed-pluck-*。

以 2422b8538 为基线补齐 clone_query 与 on_clone。副本独立修改查询，保留已注册的查询回调。应用非空全局作用域时执行克隆回调，沿用原有的按值查询接口。SQLite、MySQL 8.4.13、PostgreSQL 18.7 在 Windows x64 与 Rust 1.95.0 下验证了副本条件隔离、回调结果、作用域入口及错误传递。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-query-clone-*。

以 46bc1248f 为基线补齐 Eloquent Builder 的 qualify_columns。Rust 入口接收有序列迭代器并返回可直接传给 select 的投影列表。SQLite、MySQL 8.4.13、PostgreSQL 18.7 在 Windows x64 与 Rust 1.95.0 验证未限定列、已限定列及保留参数绑定的表达式投影。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-qualified-columns-*。

以 ceb698ac5 为基线补齐 get_limit、get_offset 与 without_eager_loads。已有 without 接收指定关系名。SQLite、MySQL 8.4.13、PostgreSQL 18.7 在 Windows x64 与 Rust 1.95.0 验证未设置和已设置的查询边界、实际分页位置，以及清空预加载后查询返回的模型状态。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-query-state-*。

以 0321c2941 为基线补齐 Eloquent where_not 和 or_where_not。两个入口使用原生 Conditions 配置单个或复合谓词，沿用底层取反和作用域分组逻辑。Windows x64、Rust 1.95.0 的 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 验证复合 OR 取反及全局作用域分组。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-negated-group-*。

以 e9c6742ba 为基线加入 with_savepoint_if_needed。调用方可传入同连接的活动事务，回调复用 Transaction::transaction 的嵌套保存点。Windows x64 与 Rust 1.95.0 的 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 验证无事务直接返回、保存点错误回滚、成功后外层可读，以及外层继续可用。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-savepoint-*。

以 870be1001 为基线增加 create_or_first_in_transaction。写入使用保存点，唯一键冲突后在同一事务中回查。Windows x64 和 Rust 1.95.0 的 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 验证回查外层事务内未提交记录、继续插入和外层回滚。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-transaction-create-or-first-*。

以 1e79b767a 为基线增加 first_or_create_in_transaction 与 update_or_create_in_transaction。SQLite、MySQL 8.4.13、PostgreSQL 18.7 在 Windows x64 与 Rust 1.95.0 验证同事务内命中、创建属性延迟求值、更新已有记录、创建缺失记录和外层回滚。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-transaction-update-or-create-*。

以 486fa1f69 为基线增加 increment_or_create_in_transaction。复用计数校验、行锁、模型增量转换和同事务回读。SQLite、MySQL 8.4.13、PostgreSQL 18.7 在 Windows x64 与 Rust 1.95.0 验证同一事务内计数从 5 增至 7、模型新建标记，以及外层回滚。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-transaction-counter-*。

以 2317770f5 为基线增加 restore_or_create_in_transaction 与 create_or_restore_in_transaction。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 在 Windows x64 与 Rust 1.95.0 验证查找命中与唯一键冲突两条恢复路径，以及回滚后记录重新被软删除作用域隐藏。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-transaction-restore-*。

以 47a4e4c91 为基线修复事务内唯一键冲突回查的 MySQL 快照问题。MySQL／MariaDB 语法分支在调用方未配置锁时使用共享锁读取当前记录。MySQL 8.4.13 实测先建立快照，再由第二连接提交同键记录，修复前重现回查失败，修复后返回已提交记录。SQLite 与 PostgreSQL 18.7 定向回归、严格 Clippy 与 Rustfmt 通过。MariaDB 独立实例仍待验。日志位于 target/tmp/eloquent-hydration-win/eloquent-mysql-snapshot-*。[MySQL 一致性读取](https://dev.mysql.com/doc/refman/8.4/en/innodb-consistent-read.html)

以 d444ba219 为基线补 MariaDB 实机验收。Windows 原生 MariaDB 11.4.9 通过 TLS 连接独立本地实例，实测隔离级别为 REPEATABLE-READ。用 mariadb 驱动运行事务快照专项，验证第二连接提交后同键冲突能回查。SQLite、MySQL 8.4.13、PostgreSQL 18.7、严格 Clippy 与 Rustfmt 复验通过。MariaDB 实例已正常关停。日志位于 target/tmp/mariadb-native/acceptance.log 和 target/tmp/eloquent-hydration-win/eloquent-native-mariadb-*。[MariaDB Windows ZIP 安装说明](https://mariadb.com/docs/server/server-management/install-and-upgrade-mariadb/installing-mariadb/binary-packages/installing-mariadb-windows-zip-packages)

以 8e0c1ce45 为基线增加 TestResponse::decode_response_json。入口返回引用形式的原生 JSON，复用成功解码的文档，按固定上游拒绝 null、false 及无效正文。既有泛型 json 和 json_at 保留 Rust 的解析行为。Windows x64 与 Rust 1.95.0 的两项 TestResponse 集成目标共 18 项通过，覆盖真实应用普通与流式响应及解码缓存。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-decode-*。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1181)

以 01dcec678 为基线增加 TestResponse::with_exceptions 和 exceptions，附加异常时保留原有共享所有权及顺序。Windows x64、Rust 1.95.0 的三个集成目标共 38 项通过，真实 HTTP 验证可将实际已报告异常附加到响应并取得原类型。严格 Clippy 与 Rustfmt 通过。自动附加请求异常待续。日志位于 target/tmp/eloquent-hydration-win/test-response-exceptions-*。

以 9205da92b 为基线，TestApp 自动将内核请求处理期间框架报告器及异常替身捕获的共享异常附到响应。Windows x64 与 Rust 1.95.0 的两个集成目标共 28 项通过，直接验证默认报告器与异常替身返回原始 HttpError。自定义报告器、正文消费与终止阶段的自动记录另行核对。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-auto-exceptions-*。

以 6eaafb678 为基线将响应异常收集覆盖到正文消费和请求终止。Windows x64、Rust 1.95.0 的两个集成目标共 28 项通过，实际终止回调报告的异常保留在同一个成功响应中。严格 Clippy 与 Rustfmt 通过。自定义报告器和流式正文内报告的专门回归仍待核对。日志位于 target/tmp/eloquent-hydration-win/test-response-lifecycle-exceptions-*。

以 b1b26e70d 为基线补验真实流式正文的异常报告。流生成器通过框架报告器提交共享异常，TestResponse 同时保留完整流内容和原异常。Windows x64 与 Rust 1.95.0 的两个集成目标共 28 项和严格 Clippy、Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-stream-exceptions-*。

以 b88a85f2b 为基线补充 date 规则边界验收。在 Windows 原生 PHP 7.4.3 运行固定 Laravel 规则所用的 strtotime、date_parse 和 checkdate 组合，得到 12 个时区、相对词、紧凑时间、分数秒与周日期的预期结果。Windows x64 与 Rust 1.95.0 的 validation_scalars 7 项、定向严格 Clippy 与 Rustfmt 均通过。日志位于 target/tmp/eloquent-hydration-win/validation-date-supplement-*。

以 cebbf25a9 为基线补验日期比较。固定 Laravel 的 compareDates 按各字段 date_format 构造时间并比较瞬间。Windows 原生 PHP 7.4.3 对照不同字段格式、微秒和跨时区等值，Windows x64 与 Rust 1.95.0 的 validation_scalars 8 项、定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/validation-date-comparisons-*。

以 18b464d11 为基线修复 Validation 的 PCRE 分隔符兼容性。PHP 将分隔符按单字节读取，原生 PHP 7.4.3 验证多字节分隔符被拒绝。保留 ASCII 分隔符内的 UTF-8 表达式。Windows x64 与 Rust 1.95.0 的正则和标量集成目标共 10 项通过，含真实 HTTP，定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/validation-ascii-delimiter-*。[PHP 分隔符解析](https://github.com/php/php-src/blob/PHP-8.5/ext/pcre/php_pcre.c)

以 5d5090960 为基线，TestResponse 状态码精确断言失败时显示最近一次请求报告的异常及其原因。Windows x64 与 Rust 1.95.0 的两个集成目标共 30 项通过，实际 HTTP 500 的断言失败同时包含状态和底层错误。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-status-diagnostic-*。[固定上游响应断言装饰](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponseAssert.php)

以 e485b91cf 为基线增加状态断言失败时的验证诊断。有请求异常时显示该异常，其次从重定向会话或 JSON 错误响应取诊断。Windows x64、Rust 1.95.0 的两个集成目标共 18 项通过，真实应用覆盖会话重定向和 JSON 422。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-validation-diagnostic-*。

以 56184befd 为基线，将请求诊断用于状态范围断言及 JSON 断言的解码错误。Windows x64、Rust 1.95.0 的两个集成目标共 30 项通过，实际 HTTP 500 的成功与客户端错误断言均显示底层异常。严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-group-diagnostic-*。

以 85ae0d1ad 为基线，JSON 路径、条件、精确匹配和会话验证断言统一使用带请求上下文的解码诊断。实际 HTTP 500 捕获的异常附到无效 JSON 响应后，路径断言同时显示解析失败和原错误。Windows x64、Rust 1.95.0 的两个集成目标共 30 项通过，严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-json-diagnostic-*。

以 9f33a164f 为基线复核 JSON 验证断言。实际 HTTP 204 带 application/json 且正文为空时，无验证错误和 assert_valid 均通过。实际 HTTP 422 的消息断言失败时同时显示期望值和返回的验证消息。Windows x64、Rust 1.95.0 的两个集成目标共 19 项通过，严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/test-response-validation-empty-*。[固定上游 JSON 验证断言](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1008)

以 b1dfcd4d1 为基线补验自定义异常报告器。按固定 Laravel 的 MessageLogged 路径，在结构化异常日志成功写出时保留 HTTP 或 SharedException 的原始所有权，并按 TestApp 请求归集。真实路由验证自定义 418 渲染、原始 HttpError 原因和独立请求终止时报告的错误。覆盖范围为 OpenRust 结构化日志，外部独立日志实现由其自身管理。Windows x64、Rust 1.95.0 的 exception_handler_fake 21 项、logging 15 项及严格 Clippy、Rustfmt 均通过。日志位于 target/tmp/eloquent-hydration-win/test-response-custom-reporter-*。[固定上游异常日志监听](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Providers/FoundationServiceProvider.php#L215)

以 4654b8858 为基线对齐普通 DISTINCT 查询的星号分页计数。固定 Laravel 的 Grammar 对布尔 DISTINCT 和 COUNT(*) 直接统计输入行，显式列计数仍按列去重。SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测三行输入的总数为三，查询投影仍返回两个去重结果。同一用例复验联合查询分页、双列 MySQL DISTINCT 和绑定表达式。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-distinct-star-*。[固定上游 Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/Grammar.php#L119)

以 64f33b51f 为基线对齐联合查询和分组查询的 DISTINCT 分页计数。普通 UNION 保留内层分页和查询 DISTINCT。其外层 COUNT(column) 对列去重，COUNT(*) 对联合结果计数。分组和 HAVING 由新的外层查询聚合，内层的 DISTINCT 不传递给外层 COUNT。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测同一夹具的联合列计数为 2，联合星号计数与分组列计数为 3，且原有分页及绑定表达式用例继续通过。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-distinct-union-*。[固定 Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3511) · [固定 Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/Grammar.php#L1159)

以 bff47fbcf 为基线对齐带 HAVING 的聚合入口。按固定 Laravel Grammar，先保留内层投影与 HAVING，再聚合筛选后的行。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测 count 得到两个分组，numeric_aggregate 的绑定表达式排除一个分组后返回 1。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-having-aggregate-*。[固定上游 Grammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/Grammar.php#L55)

以 831dfb934 为基线对齐无分组聚合的排序槽。setAggregate 规则移除首段排序及其参数，联合外层排序仍参与外层限量。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测首段含带参数的排序表达式时，联合外层倒序取一行后 max 返回 3。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-aggregate-inner-order-*。[固定上游 Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3866)

以 91c0e93f0 为基线补齐 Laravel Query Builder 的列级 DISTINCT，Rust 用 distinct_columns 接受列列表和带绑定表达式。聚合使用指定列，PostgreSQL 选择语句使用 DISTINCT ON，SQLite 和 MySQL 选择语句使用普通 DISTINCT。三库实测空值列计数、查询副本重置去重列、绑定表达式聚合及分页计数。PostgreSQL 18.7 实测 DISTINCT ON 返回两组，SQLite 和 MySQL 8.4.13 的整行去重返回三行。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/query-distinct-columns-*。[固定 Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L499) · [固定 PostgresGrammar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Grammars/PostgresGrammar.php#L256)

以 1a7fc81d5 为基线开放 Eloquent Model 查询的 distinct 和 distinct_columns。两种入口委托既有 Query Builder，调用者可以继续选择投影、排序、读取模型或分页。Windows x64、Rust 1.95.0 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 上实测模型查询将四行投影去重为两个租户，按租户列分页的总数为 2。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-distinct-columns-*。[固定 Eloquent 转发约定](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L2188)

以 222d05485 为基线补齐 Eloquent 的 count、min、max、sum、avg、average、aggregate 和 numeric_aggregate 入口，复用应用全局作用域后的底层查询和表达式绑定。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测默认作用域计数、移除作用域、列去重、平均值别名、绑定表达式及空结果求和。Windows x64、Rust 1.95.0 的定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-aggregate-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 8ffaf9cf1 为基线补齐 Eloquent 的 exists、doesnt_exist、exists_or 和 doesnt_exist_or，复用应用全局作用域后的 Query Builder。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测作用域隐藏记录、移除作用域后可见、回调返回值、条件满足时跳过回调以及回调错误传播。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-exists-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 35ca8be59 为基线开放 Eloquent 的 raw_value、implode 和 get_count_for_pagination，计数同时提供列列表和表达式入口。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测查询作用域、标量绑定与空结果、有序拼接、计数列别名及绑定表达式。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-scalar-passthru-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 ee0172f21 为基线开放 Eloquent 的 to_sql、to_raw_sql、get_bindings 和 get_raw_bindings。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测全局作用域的谓词、绑定顺序、分类绑定及去除作用域后的 SQL。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-sql-diagnostics-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 c42d6bbee 为基线开放 Eloquent 的 dump、dump_raw_sql、dd 和 dd_raw_sql。输出和控制流复用底层查询诊断，dump 返回已应用作用域的底层查询。Windows x64、Rust 1.95.0 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测自定义 writer、模板与绑定、原始 SQL、输出后执行查询和两种诊断错误。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-dump-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 a64e319e2 为基线实现 Query Builder 的 explain，并开放 Eloquent 转发。按固定 Laravel 的 ExplainsQueries，使用编译后 SQL 及原参数请求数据库执行计划。SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测带全局作用域和绑定的模型查询返回各自的计划行。Windows x64、Rust 1.95.0 定向严格 Clippy 与 Rustfmt 通过。SQL Server 返回 UnsupportedOperation，待隔离实例上实现并验证 SHOWPLAN 会话状态管理。日志位于 target/tmp/eloquent-hydration-win/eloquent-explain-*。[固定 ExplainsQueries](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/ExplainsQueries.php#L13)

以 d0f3b8dfb 为基线补齐 Eloquent 的 insert、insert_get_id、insert_or_ignore、insert_or_ignore_returning、insert_using 和 insert_or_ignore_using。Windows x64、Rust 1.95.0 在 SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测主键返回、重复键忽略、带绑定的子查询插入和模型作用域。SQLite 与 PostgreSQL 实测冲突忽略后的返回行，MySQL 实测既有 UnsupportedOperation。定向严格 Clippy 与 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-insert-passthru-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 b67de6470 为基线补齐 Eloquent 转发列表中的 get_connection、get_grammar 和 raw，公开当前查询语法的表和列标识符编译。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 实测连接名称、方言标识符与实际查询一致，以及原始表达式上绑定参数后执行模型聚合。定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-query-accessors-*。[固定 Eloquent 转发列表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L102)

以 881916ea6 为基线核对 insert_or_ignore_returning 的输入和写连接状态。SQLite 与 PostgreSQL 18.7 实测空批次、无效返回列和冲突列、全冲突不标记写入、部分插入标记写入，以及事务中返回完整行后成功回滚。MySQL 8.4.13 实测拒绝该入口后写入状态仍为 false。固定上游的 MySQL、MariaDB 和 SQL Server 语法沿用基类拒绝该入口。Windows x64、Rust 1.95.0 的定向严格 Clippy 和 Rustfmt 通过。日志位于 target/tmp/eloquent-hydration-win/eloquent-returning-state-*。[固定 Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3949)

以 ae7e5e49e 为基线在 Windows 原生 MariaDB 11.4.9 完成 Eloquent 转发实测。独立实例要求 TLS，使用两个测试库分别运行插入和作用域验收。确认冲突忽略返回行返回 UnsupportedOperation，写入状态保持 false。生成主键、重复键忽略、子查询插入以及诊断、聚合与分页入口也通过。定向严格 Clippy 与 Rustfmt 通过。实例已关停，日志位于 target/tmp/mariadb-native/returning-acceptance.log 和 scope-acceptance.log。

以 096a59899 为基线复核 TestResponse 的下载断言。固定 Laravel 在指定文件名时检查附件的首个参数，接受等号旁空格及单双引号。Windows x64 与 Rust 1.95.0 在隔离快照通过元数据和正文断言共 20 项。真实 HTTP 覆盖普通附件、参数顺序、扩展文件名、缺失文件名和 inline。日志位于 target/tmp/eloquent-hydration-win/test-response-download-metadata.log。[固定上游 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L379)

以 e32676805 为基线复核 TestResponse 的重定向及流响应断言诊断。实际 HTTP 请求的异常可随重定向状态或流类型断言失败输出，状态判断沿用固定上游。Windows x64、Rust 1.95.0 的 exception_handler_fake、test_response_assertions 和 test_response_metadata 共 41 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-redirect-stream-diagnostic.log。[固定上游 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

以 cdb580231 为基线对齐 TestResponse 的视图混合绑定。整数键指定必须存在的字段，其他键指定字段和值。实际渲染视图覆盖混用两种断言、负整数键、带前导零的字符串键、显式空值和缺失字段。Windows x64 与 Rust 1.95.0 的 test_response_assertions 和 test_response_metadata 共 20 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-view-mixed-bindings.log。[固定上游 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

以 e2ea62bd8 为基线补齐 TestResponse 响应头和 Location 断言的失败诊断。实际 HTTP 500 的响应头存在性、精确值、子串、缺失及 Location 断言失败时均保留原请求异常。Windows x64 与 Rust 1.95.0 的三个集成目标共 41 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-header-diagnostic.log。[固定上游 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

以 ad748e012 为基线补齐 TestResponse 的会话字段和闪存输入缺失列表。Rust 分别使用 assert_session_missing_keys 和 assert_session_missing_inputs。真实会话验证显式空值、缺失字段和列表含现有字段时失败，原闪存消费时点通过回归。Windows x64 与 Rust 1.95.0 的两个集成目标共 20 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-session-missing-lists.log。[固定上游 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

以 7d74d3713 为基线对齐 Query Builder 的越界页查询。固定 Laravel 在总数大于零时始终读取请求页。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测越界页返回空数据且执行一次结果回调，总数为零时跳过取数据。日志为 target/tmp/eloquent-hydration-win/query-out-of-range-paginate*.log。[固定上游 Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

复验整套分页 HTTP 时修正遗留断言。普通 DISTINCT 的 COUNT(*) 总数为 5，第一页投影仍返回两个去重值。Windows x64 的 SQLite 和 MySQL 8.4.13 分页 HTTP 用例通过。日志为 target/tmp/eloquent-hydration-win/query-pagination-sqlite-http.log 和 query-pagination-mysql-http.log。

以 d59c08f9f 为基线对齐长度感知分页的回调顺序。先解析页码，再取得总数、解析页大小、读取数据，最后解析链接路径。Windows x64 与 Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 分页 HTTP 用例验证实际回调次序及原有 Eloquent 分页。日志为 target/tmp/eloquent-hydration-win/query-pagination-resolver-order*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

以 6f7dbbbc3 为基线对齐简单及游标分页回调顺序。先解析页码或游标，随后读取数据，最后解析链接路径。Windows x64 与 Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 分页 HTTP 用例验证两个入口的回调顺序及原有 Eloquent 分页。日志为 target/tmp/eloquent-hydration-win/query-simple-cursor-resolver-order*.log。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php) · [固定 BuildsQueries](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php)

以 0450f3c15 为基线将分页 HTTP 全链路夹具接入 PostgreSQL，MySQL 特有的语句计数按实际驱动选择。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过一个完整用例，覆盖长度感知、简单和游标分页的回调顺序，以及模型、关系和 HTTP 链接。日志为 target/tmp/eloquent-hydration-win/query-pagination-full-*.log。

以 aab64341a 为基线对齐 Eloquent 简单分页的模型读取。用于判断下一页的额外行先参加模型水合、检索事件及关联加载，再由分页器截断。模型回调完成后解析链接路径。补齐长度感知分页器遗漏的模型集合转发。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 完整分页 HTTP 用例均通过。日志为 target/tmp/eloquent-hydration-win/eloquent-simple-pagination-lookahead*.log。[固定 Laravel Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

以 cea582cdd 为基线对齐 Eloquent 游标分页。用于判断下一页的额外行在截断前参加模型水合、检索事件和关联加载。无模型结果回调时使用 SQL 返回的排序值生成游标，以保留水合时移入 Pivot 的投影。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 完整分页 HTTP 用例均通过，覆盖额外行检索失败和 Pivot 往返游标。日志为 target/tmp/eloquent-hydration-win/eloquent-cursor-pagination-lookahead*.log。[固定 Laravel 查询公共行为](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php)

以 fe696bb18 为基线对齐 Eloquent 长度感知分页。模型水合、关联加载和结果回调完成后解析链接路径，继续保留模型集合索引。总数为零时跳过结果回调。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7、MySQL 8.4.13 完整分页 HTTP 用例各一项通过，日志为 target/tmp/eloquent-hydration-win/eloquent-length-pagination-lifecycle*.log。[固定 Laravel Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

以 8dd741095 为基线对齐偏移分页的零页码。Query Builder 和空关系复用查询页码解析，显式传入 0 时从请求解析页码。Windows x64 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 分页 HTTP 用例通过，覆盖长度感知、简单以及空关系分页。日志为 target/tmp/eloquent-hydration-win/query-zero-page-fallback*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 聚合在结果回调后按 `aggregate` 别名读取首行，忽略别名 ASCII 大小写，允许回调保留其他列，空结果返回 `Null`。Windows x64 与 Rust 1.95.0 的 SQLite 查询回归 28 项通过，PostgreSQL 18.7 与 MySQL 8.4.13 各通过一项跨库用例，覆盖混合大小写别名、额外列及清空结果。日志为 target/tmp/eloquent-hydration-win/query-aggregate-result-alias*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 分页总数查询使用独立快照。普通和 UNION 计数执行结果回调并按聚合别名读取总数，回调移除结果时总数为零。分组与 HAVING 计数仅在内层执行查询前回调，页面查询仍保留自己的回调。Windows x64 与 Rust 1.95.0 下 SQLite 查询回归 28 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过一项查询回调用例。三库分页 HTTP 及解析器回归通过，日志为 target/tmp/eloquent-hydration-win/query-pagination-count-callbacks*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 增加 add_nested_having_query，闭包入口共用该实现。合并时保留 HAVING 绑定覆盖及后续追加绑定，跳过空组。Windows 原生 SQLite、PostgreSQL 18.7、MySQL 8.4.13 均验证分组结果、分页总数、无关 WHERE 绑定隔离和 AND／OR 条件。日志为 target/tmp/eloquent-hydration-win/query-nested-having*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 的 value 保留显式投影并读取首行的第一列。未选择列时接受列名或带绑定的表达式，结果回调清空行时返回 Null。Windows x64 与 Rust 1.95.0 下 SQLite 查询回归 28 项通过，PostgreSQL 18.7、MySQL 8.4.13 各通过投影专项用例。日志为 target/tmp/eloquent-hydration-win/query-value-projection*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 的 pluck 与 implode 保留显式投影并按输出列名取值，支持表限定列和 AS 别名。缺失目标列时返回查询错误。Rust 的行结果回调仍在取列前执行。键控取值和取列后回调留待后续裁决。Windows x64 与 Rust 1.95.0 下 SQLite 查询回归 28 项通过，PostgreSQL 18.7、MySQL 8.4.13 各通过投影专项用例。日志为 target/tmp/eloquent-hydration-win/query-pluck-projection*.log。[固定 Laravel Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 增加 pluck_keyed，返回有序集合并复用 Eloquent 的标量键转换。覆盖显式投影、同列用作键和值、数值字符串键、NULL 键和重复键覆盖。Windows x64 与 Rust 1.95.0 下 database_query 28 项与 eloquent_scopes 2 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过键控专项用例。取列后回调仍待裁决。日志为 target/tmp/eloquent-hydration-win/query-pluck-keyed*.log。

Query Builder 对齐取列后的结果回调，提供 after_pluck 与 after_keyed_pluck 两个类型化入口。行回调先执行，非空标量列表或完成重复键覆盖的集合随后按注册顺序进入相应回调。Windows x64 与 Rust 1.95.0 下 database_query 28 项与 eloquent_scopes 2 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 均通过取列回调专项。日志为 target/tmp/eloquent-hydration-win/query-pluck-callbacks*.log。

Eloquent 的 pluck 与 pluck_keyed 保留显式投影，按结果列名读取所选列和键，包含限定列及别名。取值继续进入模型访问器或转换，重复键在模型转换前覆盖。Windows x64 与 Rust 1.95.0 下 database_query 28 项及 eloquent_scopes 2 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过 Eloquent 作用域、取列和转换用例。日志为 target/tmp/eloquent-hydration-win/eloquent-pluck-projection*.log。[固定 Laravel Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

Eloquent 单值入口 value、sole_value 和 value_or_fail 接受列名或带别名的绑定表达式，按输出列名读取模型属性。Windows x64 与 Rust 1.95.0 下 database_query 28 项与 eloquent_scopes 2 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 均通过限定列别名、显式投影、表达式及多模型错误专项。日志为 target/tmp/eloquent-hydration-win/eloquent-value-expressions*.log。[固定 Laravel Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php)

Eloquent 的 value、sole_value 和 value_or_fail 在应用全局 Scope 后补充默认列。显式投影或 Scope 设置的投影优先，沿用模型水合和结果回调。Windows x64 与 Rust 1.95.0 下 database_query 28 项及 eloquent_scopes 2 项通过，PostgreSQL 18.7 与 MySQL 8.4.13 各通过 Scope 投影专项。日志为 target/tmp/eloquent-hydration-win/eloquent-value-scope-projection*.log。

Eloquent 在应用全局作用域后读取模型水合配置。普通模型读取和取列共用该入口，保留作用域设置的类型转换，完整模型读取同时保留预加载关系。Windows x64 与 Rust 1.95.0 下 database_query 28 项及 eloquent_scopes 2 项通过，PostgreSQL 18.7 与 MySQL 8.4.13 各通过作用域水合专项。日志为 target/tmp/eloquent-hydration-win/eloquent-scope-hydration*.log。

扩展全局作用域水合验收至流式游标与长度感知分页。流式游标逐行水合，模型结果回调可读到新转换的属性。分页项应用相同转换并加载作用域声明的关系。Windows x64 与 Rust 1.95.0 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过 eloquent_scopes 专项。日志为 target/tmp/eloquent-hydration-win/eloquent-scope-hydration-consumers*.log。

TestApp 在应用作用域内消费响应正文。修复前，自定义异常报告器在流式正文中调用日志 Facade 返回 FacadeNotSet。修复后，Windows x64 与 Rust 1.95.0 的 exception_handler_fake 21 项及 test_response_capture 3 项通过，确认流内容与原始异常一并保留。日志为 target/tmp/eloquent-hydration-win/test-response-custom-stream-report.log。

TestResponse 的无正文断言、正文精确断言及 JSON 精确断言在值不匹配时附带响应诊断。Windows x64 与 Rust 1.95.0 的 exception_handler_fake 21 项和 test_response_assertions 11 项通过，实际 HTTP 500 验证三种失败均显示原始请求异常。日志为 target/tmp/eloquent-hydration-win/test-response-body-diagnostics.log。

TestResponse 的流式正文和流式 JSON 内容断言在不匹配时附带响应诊断。通过自定义异常报告器验证诊断包含正文消费期间报告的原始异常。Windows x64 与 Rust 1.95.0 的 exception_handler_fake 21 项及 test_response_metadata 9 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-stream-diagnostics.log。

TestResponse 的正文和可见文本包含、排除、顺序断言在失败时附带请求异常，UTF-8 解码错误也包含该诊断。通过真实 HTTP 响应验证六种匹配失败都保留原异常。Windows x64 与 Rust 1.95.0 的 exception_handler_fake 21 项和 test_response_assertions 11 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-text-diagnostics.log。

TestResponse 的 JSON 路径、片段、结构、计数、类型与子集断言在失败时附带请求异常。真实 JSON HTTP 500 响应验证路径、片段、结构和计数的失败诊断。Windows x64 与 Rust 1.95.0 的 exception_handler_fake 21 项与 test_response_assertions 11 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-json-diagnostics.log。

TestResponse 的视图断言及视图数据读取失败时附带响应诊断。真实 HTTP 500 验证非视图入口，实际渲染视图验证视图名、字段值与字段缺失断言保留显式附加的异常。Windows x64 与 Rust 1.95.0 的 exception_handler_fake 21 项与 test_response_metadata 9 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-view-diagnostics.log。

TestResponse 的 Cookie 值、解密、过期和缺失断言失败时附带响应诊断。实际带 Cookie 的 HTTP 响应覆盖七种错误分支，并验证显式附加异常出现在诊断中。Windows x64 与 Rust 1.95.0 的 test_response_metadata 9 项与 test_response_assertions 11 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-cookie-diagnostics.log。

TestResponse 的会话字段、闪存输入和命名错误包断言在匹配失败时附带响应诊断。真实会话验证字段缺失、意外字段、闪存值错误和命名错误包缺项，同时确认后续请求仍可消费闪存。Windows x64 与 Rust 1.95.0 的 test_response_assertions 11 项和 exception_handler_fake 21 项通过。日志为 target/tmp/eloquent-hydration-win/test-response-session-diagnostics.log。

以 `580b31564` 的数值时区修复为准，Windows x64 与 Rust 1.95.0 通过 16 项回归。标量校验通过 9 项，涵盖偏移后固定文本和紧邻时间字段。正则通过 2 项，覆盖 480 条固定样例和实际 HTTP 路径。日期创建和格式匹配通过 5 项，包括 Facade、Factory 和实际 Artisan Worker。日志为 `target/tmp/moderation-win-02f9871d9/validation-offset-regex-regression.log` 与 `validation-offset-date-consumers.log`。

Windows x64 与 Rust 1.95.0 在 `fafd55a25` 隔离快照上复验 `test_response_assertions`，11 项通过。该快照的 TestResponse 断言实现和测试目标与复验时的工作区一致。实际请求覆盖响应体、JSON、状态、头、重定向、会话闪存和命名验证错误包。首次构建触及磁盘停线，守卫持锁清理后从同一快照重新编译。通过日志为 `target/tmp/moderation-win-02f9871d9/test-response-followup-rebuild.log`。

签名重定向断言在地址缺失或无效、签名不通过及路由不匹配时附带响应诊断。真实 HTTP 测试分别篡改签名 URL 和检查不同的路由参数，确认两种失败都显示附加的请求异常。Windows x64 与 Rust 1.95.0 的 `test_response_assertions` 11 项和 `test_response_metadata` 9 项通过。日志为 `target/tmp/moderation-win-02f9871d9/test-response-signed-redirect.log`。

补齐签名重定向断言的底层错误诊断。解析 Location、验证签名及生成或规范化路由失败时，诊断包含底层错误和请求异常。真实 HTTP 响应覆盖无法构造 URI 的 Location 以及签名有效但预期路由未注册两项反例。Windows x64、Rust 1.95.0 的三组响应集成测试共 46 项通过。日志见 `target/tmp/eloquent-raw/signed-redirect-invalid-diagnostic.log`。

普通重定向、回退、命名路由和动作断言共用 URL 生成错误诊断，生成器快照缺失也会显示原响应诊断。真实 HTTP 响应验证未注册的命名路由和控制器动作两项反例，均报告生成失败及附加的请求异常。Windows x64、Rust 1.95.0 的三组响应集成测试共 46 项通过。日志见 `target/tmp/eloquent-raw/redirect-url-diagnostic.log`。

路由分发补齐 `openrust::routing::events::RouteMatched`。已选路由完成原始参数解析后，在执行路由中间件前派发。Rust 事件携带请求、路由元数据与解码参数快照。固定 Laravel 在绑定路由解析器后派发路由和请求对象。旧版未找到对应入口。Windows x64、Rust 1.95.0 的 HTTP 观测与响应元数据目标共 15 项通过，覆盖命中路由、参数解码、404／405 和监听器错误阻止处理器。首轮测试访问了内部属性快照，改用公开读取接口后通过。三语内容检查通过，完整路由对象解析器仍待交付。日志见 `target/tmp/eloquent-raw/route-matched-retry.log`。[固定 Laravel Router](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Routing/Router.php#L810)

路由分发在绑定实际路由时清除上一路由的自定义解析器，防止命名分发继续返回旧参数及元数据。真实 HTTP 在有、无路由缓存时均验证原处理器安装自定义解析器后，目标处理器和 Request 门面读取新路由。沿用请求已有的 `ResolvedRoute` 和 `with_container`。旧版有请求解析器转发，固定 Laravel 在 `runRoute` 替换解析器。Windows x64、Rust 1.95.0 的请求门面、命名路由和 HTTP 观测共 26 项通过。首轮夹具缺少语言配置，补齐后再改用门面的公开请求借用入口，整轮通过。日志见 `target/tmp/eloquent-raw/route-resolver-refresh-final.log`。[固定 Laravel Router](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Routing/Router.php#L808)

用真实 HTTP 复验嵌套命名路由的 `RouteMatched`。启用或停用路由缓存时，入口、中间路由和目标路由均按分发顺序产生事件。事件保留原请求 URI，目标路由携带自己的默认绑定，另一应用的事件记录保持隔离。Windows x64、Rust 1.95.0 的命名路由与 HTTP 观测共 9 项通过。日志见 `target/tmp/eloquent-raw/route-matched-named-cache.log`。

普通匹配请求可通过 `get_route_resolver` 取得当前路由的快照回调。自定义回调优先，无匹配时返回 `None`。旧版已有请求解析器转发，Rust 默认回调持有获取时的路由数据。Windows x64、Rust 1.95.0 的命名路由、请求门面与 HTTP 观测共 26 项通过，覆盖实际 HTTP 的缓存前后、请求实例与门面回调及无匹配请求。三语内容检查通过。日志见 `target/tmp/eloquent-raw/default-route-resolver.log`。[固定 Laravel Request](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Request.php#L760)

Windows x64、Rust 1.95.0 下补验显式和隐式 Eloquent 模型绑定。实际 HTTP 处理器从注入的请求和 Request 门面获取的路由快照均含路由名称、URI、原始参数，以及与请求模型访问器相同的模型实例。模型绑定、命名路由和 HTTP 观测三套集成测试共 11 项通过。日志见 `target/tmp/eloquent-raw/route-resolver-model-binding-final.log`。

HTTP 请求的 `get_user_resolver` 优先返回请求自定义回调，否则返回绑定当前应用认证管理器的异步回调，调用时按传入的守卫名称或该请求选定的守卫取用户。旧版未找到公开入口。Windows x64、Rust 1.95.0 的请求容器属性、Request 门面和认证扩展共 22 项通过。并发 HTTP 用例调用实例和门面返回的回调，核对默认和具名守卫的身份及未知守卫错误。首轮 HTTP 夹具返回 500，补齐应用与回退语言后复跑通过。三语内容检查通过。日志见 `target/tmp/eloquent-raw/default-user-resolver-retry.log`。[固定 Laravel AuthServiceProvider](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Auth/AuthServiceProvider.php#L78)

C47 的 `AuthManager::has_resolved_guards` 和 Auth 门面已接入。固定 Laravel 在成功构造守卫后、查用户之前报告已解析。Rust 守卫借用请求，将构造状态保存在该请求内，并由已有的 `forget_guards` 清理。旧版未找到对应入口。Windows x64、Rust 1.95.0 的认证缓存、认证扩展和请求属性套件共 8 项通过。真实 HTTP 验证构造前后、未知守卫、清理后重建与跨请求隔离，直接 Manager 消费者验证清理幂等，三语内容检查通过。日志见 `target/tmp/eloquent-raw/auth-resolved-guards.log`。C47 的应用级 `resolve_users_using` 及 Request、Gate 和容器消费链仍待核对。[固定 Laravel AuthManager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Auth/AuthManager.php#L285)

C47 已补应用级 `resolve_users_using` 和 `user_resolver`。沿用固定 Laravel 共享 Request、Gate 和 Authenticatable 契约的机制，以及旧版的异步回调。共享回调接收活动请求及可选守卫，Request 自定义回调优先，`should_use` 仅在该请求恢复默认守卫解析。容器采用非单例异步绑定，身份属性保留带类型的访客空值。Windows x64、Rust 1.95.0 四套测试报告 29 项通过，其中 MySQL 和 PostgreSQL 两项缺连接变量跳过实际库访问。真实 HTTP 覆盖两个应用、并发请求、具名守卫、Gate 和容器注入。首轮补齐授权夹具语言配置，随后修正访客属性二次解析。三语内容检查通过。日志见 `target/tmp/eloquent-raw/auth-application-resolver-guest.log`。[固定 Laravel AuthManager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Auth/AuthManager.php#L228) [固定 Laravel AuthServiceProvider](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Auth/AuthServiceProvider.php#L38)

使用 `5a0710b67` 对应的 Windows x64 测试制品完成两项实库复验。PostgreSQL 18.7 和 MySQL 8.4.13 分别在独占容器中通过 HTTP 授权套件，对照访客拒绝、所有者和编辑者权限、并发请求、隐藏资源与控制器授权。每库显式启用连接必填门禁，容器和匿名卷均已回收。跨库用例走默认守卫，自定义应用解析器由上一批独立 HTTP 用例覆盖。日志见 `target/tmp/eloquent-raw/auth-application-resolver-{postgres,mysql}.log`。

C48 的默认通道接口已实现。ChannelManager 与 Notification 门面共享应用级默认通道，初始为 mail。具名查找按显式名称，发送继续使用通知的 via 或 send_now 的显式通道。旧版未找到对应 setter。Windows x64、Rust 1.95.0 定向测试 13 项通过，覆盖两应用隔离、未知通道与后续注册、SQLite 通知存储、真实 HTTP 和 Artisan。首次构建触及磁盘停线，守卫清理后重建。通知存储夹具补齐应用语言配置后通过。三语内容检查通过。数据库通知读与未读关系入口留待接续。日志见 `target/tmp/eloquent-raw/notification-default-channel-final.log`。[固定 Laravel ChannelManager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Notifications/ChannelManager.php#L142)

C48 的数据库通知关系已接入 `DatabaseRoute::notifications`、`read_notifications` 和 `unread_notifications`。沿用现有具名连接、多态接收者约束和可组合查询构造器，按创建时间倒序，使用 read_at 的空值状态筛选。旧版未找到对应入口。Windows x64、Rust 1.95.0 下，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过一项真实 HTTP 与 Artisan 集成测试，覆盖两类接收者主键、读写状态和按创建时间取首条。首轮修正测试中 count 的列参数后三库通过。隔离容器和匿名卷已回收，三语内容检查通过。日志见 `target/tmp/eloquent-raw/notification-relations-{final,pgsql,mysql}.log`。[固定 Laravel HasDatabaseNotifications](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Notifications/HasDatabaseNotifications.php#L11)

C50 补验真实 HTTP 下 Session 门面的五个阻塞配置读取入口。同一用例核对全局开关、锁存储、7 秒租约、零等待及完整会话配置，并验证路由显式阻塞和全局阻塞、同会话并发串行、独立会话、超时及异常释放。Windows x64、Rust 1.95.0 下，原生 array 会话与锁的两种设置通过，MySQL 8.4.13 会话搭配 Redis 8.12.0 锁的独立容器复验通过。容器及匿名卷已回收。配置缓存装载待补验。日志见 `target/tmp/eloquent-raw/session-blocking-{contract,mysql-redis}.log`。

C50 配置缓存补验通过。Windows x64、Rust 1.95.0 下，根应用真实 Artisan 生成并更新包含会话阻塞选项的缓存，源环境修改后新进程仍读取缓存中的 7 秒租约，重新生成后缓存更新为 19 秒。框架 HTTP 夹具独立装载预置缓存，断言不调用源配置加载器，并核对五个门面读取入口、全局锁超时、并发更新和错误释放。两个定向测试通过。首轮修正测试环境写入调用缺少的租约参数。日志见 `target/tmp/eloquent-raw/session-config-cache-final.log`。

C51 的任务链公开 `all_on_connection` 和 `all_on_queue`，沿用已有链默认目标及逐任务覆盖。`PendingChain::without_delay` 和 `Payload::without_delay` 显式设置零延迟，沿用首任务自身延迟优先的规则。旧版未找到对应入口。Windows x64、Rust 1.95.0 下，SQLite 任务链和加入 Redis 8.12.0 的复跑各通过一项 HTTP 与 Artisan Worker 综合测试，覆盖目标覆盖、后继恢复链默认目标、清零及后继延迟。首轮迁移夹具缺少语言配置，补齐后通过。三语内容检查通过。C51 的事务派发和去重回调继续跟踪。日志见 `target/tmp/eloquent-raw/queue-chain-defaults-{final,redis}.log`。[固定 Laravel Queueable](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Bus/Queueable.php#L157)

C51 的事务派发已补 `before_commit` 与 `after_commit`，以及任务链的 `dispatch_in_transaction`。直接派发的显式选项优先于任务载荷。链首任务的显式选项优先于链设置。沿用现有事务回调及同连接数据库队列写入。Windows x64、Rust 1.95.0 的 SQLite 队列定向测试通过，覆盖显式覆盖、提交前事务内可见、回滚清理及提交后派发。首轮构建触及磁盘停线，守卫清理后重跑通过。三语内容检查通过。去重回调仍待接续。日志见 `target/tmp/eloquent-raw/queue-transaction-options-retry.log`。[固定 Laravel Queueable](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Bus/Queueable.php#L211)

C51 已接入 SQS FIFO 的 `Payload::with_deduplicator` 和 `QueueManager::register_deduplicator`。固定 Laravel 将序列化任务和目标队列传给回调。Rust 持久化回调名称，由发布进程的应用注册表解析，单条、批量及链后继共用消息构造入口。空结果沿用现有内容去重规则。旧版未找到对应入口。Windows x64、Rust 1.95.0 的 cloud 套件 8 项通过。本地 SQS HTTP 协议夹具核对回调名称序列化、重发使用相同 ID、空结果省略消息 ID、缺注册报错及标准队列行为。三语内容检查通过。具名回调的跨进程 Worker 复验及托管 SQS FIFO 服务实测仍待补。日志见 `target/tmp/eloquent-raw/queue-deduplicator-cloud.log`。[固定 Laravel SqsQueue](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/SqsQueue.php#L576)

C51 完成具名去重回调的独立 Worker 复验。Windows x64、Rust 1.95.0 下，HTTP 将任务链首项写入 SQLite。独立 Artisan Worker 处理首项并在同一进程调用具名回调，将后继发到 ElasticMQ 1.6.15 的 FIFO 队列。第二个独立 Worker 消费后继并清空队列。首次使用默认测试栈的 Worker 溢出，按正式 Windows 入口的 16 MiB 栈预留重新链接后通过。隔离容器已回收。托管 AWS FIFO 仍待实测。日志见 `target/tmp/eloquent-raw/sqs-fifo-chain-worker-final.log`。

C52 的缓冲正文上限可通过 `app.request_body_limit` 配置，默认应用读取 `APP_REQUEST_BODY_LIMIT`，默认值为 8 MiB。固定 Laravel 从 PHP 的 post_max_size 读取声明正文上限，Rust 同时约束读取到的实际字节。显式流式路由采用自己的上限。三语文档记录 Nginx 对应设置。Windows x64、Rust 1.95.0 的请求正文套件 7 项通过，覆盖应用内核的自定义 Content-Length 拒绝、无声明长度的分块输入边界、提前终止及部分读取。首轮构建触及磁盘停线，经项目守卫清理后重跑通过。三语内容检查通过。字段和文本上限、默认应用环境变量运行验收及真实反向代理复验待续。日志见 `target/tmp/eloquent-raw/request-configurable-body-limit-retry.log`。[固定 Laravel ValidatePostSize](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Http/Middleware/ValidatePostSize.php#L18)

C52 已补查询、URL 编码表单和 multipart 表单的字段数配置，以及 multipart 单个文本字段的字节上限。默认分别为 1024 个字段和 1 MiB，multipart 文件部分计入字段数。PHP 的 max_input_vars 按来源截断多余字段，OpenRust 沿用超限返回 413 的行为。Windows x64、Rust 1.95.0 下，请求正文和查询套件共 11 项通过，应用内核覆盖字段边界、重复键计数及多字节文本。三语内容检查通过。默认应用环境变量和实际反向代理仍待运行验收。日志见 `target/tmp/eloquent-raw/request-configurable-field-limits.log`。[PHP 输入变量限制](https://www.php.net/manual/en/info.configuration.php#ini.max-input-vars)

C52 补验默认应用与实际 Nginx 反向代理。Windows x64、Rust 1.95.0 的根应用通过真实 Artisan 读回三个环境变量，正文上限 1024 字节、字段上限 2 个、multipart 文本上限 4 字节。直连与经 Nginx 1.30.8 各通过七个 HTTP 检查，边界输入返回 200，应用超限返回 JSON 413。额外发送声明 8 MiB 加 1 字节且带 Expect 的请求，Nginx 在收到正文前返回自己的 413。隔离复用项目代理配置，仅改上游地址。默认桥接上的 Docker DNS 不可用，改用独占自定义桥接后通过。日志与复验夹具见 `target/tmp/eloquent-raw/request-limits-nginx-bridge.log` 和 `target/tmp/eloquent-raw/verify-request-limits-nginx.py`。

C53 补齐普通与事务 Pipeline 的 `set_container`。显式容器在执行时提供阶段、终点与收尾回调的应用作用域，事务连接也在该作用域解析。Windows x64、Rust 1.95.0 下，普通及 SQLite 事务管道共 4 项通过，覆盖容器身份、无外层应用门面时的连接解析，以及顺序、回滚和取消。三语内容检查通过。动态方法选择入口 `via` 仍待裁决。日志见 `target/tmp/eloquent-raw/pipeline-container-final.log`。[固定 Laravel Pipeline](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Pipeline/Pipeline.php#L270)

C53 补齐普通和事务 Pipeline 的 `via`。固定基线默认方法名为 handle。Rust 将选定名称传给阶段的 `Next::method`，由阶段分派到编译时已知的方法或返回错误。Windows x64、Rust 1.95.0 下普通及 SQLite 事务管道共 5 项通过，覆盖默认方法、显式方法、未知名称及事务阶段读取。三语内容检查通过。日志见 `target/tmp/eloquent-raw/pipeline-via.log`。[固定 Laravel Pipeline](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Pipeline/Pipeline.php#L103)

C54 补齐 RateLimiter 实例与门面的 `reset_attempts`、`retries_left`、`clean_rate_limiter_key`。计数归零复用入额锁，保留原到期时间。`clear` 清除整个窗口。键清理沿用 Rust 已持久化的 SHA-256 缓存键，区分重音字符及对应的 ASCII 字符。旧版未找到具名入口。Windows x64、Rust 1.95.0 的内存缓存 HTTP 集成测试通过，覆盖计数重置、重复重置、剩余次数下限、时间窗口保留和整窗清除。三语内容检查通过。Redis、数据库、文件存储和并发重置复验待续。日志见 `target/tmp/eloquent-raw/rate-limiter-helpers.log`。[固定 Laravel RateLimiter](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Cache/RateLimiter.php#L196)

C54 补验共享缓存的并发重置与过期。Windows x64、Rust 1.95.0 下，同一 HTTP 内核集成用例在文件缓存、SQLite、PostgreSQL 18.7、MySQL 8.4.13 和 Redis 8.12.0 上各通过一项。两个并发请求中仅一个成功重置，原窗口保持，窗口内重新计数，过期后恢复全部额度。隔离容器及匿名卷已回收。日志见 `target/tmp/eloquent-raw/rate-limiter-reset-{file,sqlite,postgres,mysql,redis}.log`。

Query Builder 的 `numeric_aggregate` 识别数据库返回的带 ASCII 空白数值字符串及科学计数法。Windows PHP 7.4.3 确认固定上游的小数点分流，`2e3` 转为整数 2000，`-2E-1` 转为整数 0，`2.5e1` 转为浮点数 25。SQLite 默认套件 28 项通过，PostgreSQL 18.7 与 MySQL 8.4.13 各通过一项实际聚合回归。日志为 `target/tmp/moderation-win-02f9871d9/query-numeric-aggregate-*.log`。[固定上游 Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3839)

Query Builder 的 `count` 和 `get_count_for_pagination` 共用计数转换，接受驱动或结果回调返回的非负整数字符串，包括首尾 ASCII 空白。空值对应零，负值和小数返回查询错误。Windows 默认查询套件 28 项通过，PostgreSQL 18.7 与 MySQL 8.4.13 各通过一项定向回归。日志为 `target/tmp/moderation-win-02f9871d9/query-count-text-*.log`。

Eloquent 的 pluck 与 pluck_keyed 应用作用域后，底层查询取列回调先处理原始结果，随后执行模型转换及 Eloquent 结果回调。测试覆盖回调替换原始值、带表限定的列、键控结果，以及底层回调出错时终止后续处理。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项与 eloquent_scopes 2 项，真实 PostgreSQL 和 MySQL 各通过 1 项作用域取列用例。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-pluck-base-callbacks-*.log。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1049)

Eloquent 的 pluck 和 pluck_keyed 在作用域生效后取得模型层回调，使作用域注册的回调接收模型转换结果并按注册顺序运行。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项及 eloquent_scopes 2 项。真实 PostgreSQL 和 MySQL 各通过 1 项作用域用例。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-pluck-scope-callbacks-*.log。

Eloquent 常规查询与显式事务从应用作用域后的构造器取得模型集合回调，在检索事件和关联加载后执行。测试覆盖 get、first、value 和 get_in_transaction，并继续验证 get_models 可单独读取原始水合结果。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项及 eloquent_scopes 2 项，真实 PostgreSQL 和 MySQL 各通过 1 项作用域用例。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-model-scope-callbacks-*.log。分页与游标的作用域注册行为另有入口，待复验。

Eloquent 三种分页、流式游标和分批惰性读取均在作用域生效后获取模型集合回调。回归验证总数保持、简单分页预读行参与回调、游标分页采用重排后边界，以及流式过滤和批内重排。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项及 eloquent_scopes 2 项，真实 PostgreSQL 和 MySQL 各通过 1 项作用域用例。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-page-scope-callbacks-*.log。

Eloquent 偏移分批的 chunk、each 和 chunk_map 已从各自的公开入口验证作用域回调。chunk 接收重排后的首批并按返回值停止，each 保留批内索引，chunk_map 按回调后的顺序生成结果。Windows x64、Rust 1.95.0 默认环境通过 eloquent_scopes 2 项，真实 PostgreSQL 和 MySQL 各通过 1 项。日志为 target/tmp/moderation-win-02f9871d9/eloquent-chunk-consumers-*.log。另经固定上游确认，orderedChunkById 以模型结果回调后的集合长度和尾项推进，当前 Rust 入口仍使用模型转换前的查询结果推进。该差异待实现并验收回调过滤、重排和游标列缺失。[固定上游分批实现](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php#L153)

Eloquent 按 ID 分批使用回调处理后的集合长度，并从末项取得下一批的 ID。没有模型回调时继续使用查询投影中的键，供 Pivot 等关系读取。回归覆盖重排、过滤、游标键缺失及提前停止。Windows x64、Rust 1.95.0 的 database_query 28 项、eloquent_scopes 2 项均通过，真实 PostgreSQL 和 MySQL 各通过 1 项作用域分批用例。pagination 14 项通过，另 1 项在 zh-TW 界面文案断言失败。将本批两个源码文件还原至父提交内容后，同一隔离快照复现了相同失败。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-id-chunk-*.log。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php#L153)

分页 HTTP 夹具显式使用英语回退，避免系统语言默认值干扰 zh-TW 的精确标签查找断言。保留 zh-Hant 应用覆盖和 zh-TW 回退两条实际 HTTP 检查。Windows x64、Rust 1.95.0 的 pagination 默认环境 15 项通过，真实 PostgreSQL 和 MySQL 的分页 HTTP 场景各 1 项通过。日志为 target/tmp/moderation-win-02f9871d9/pagination-locale-explicit-*.log。

Eloquent 偏移分批按模型结果回调后的集合长度确定是否继续读取。回归覆盖 chunk、lazy、chunk_map 收到缩短批次后停止。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项、eloquent_scopes 2 项和 pagination 15 项，真实 PostgreSQL 和 MySQL 各通过 1 项作用域分批用例。日志为 target/tmp/moderation-win-02f9871d9/eloquent-offset-callbacks-*.log。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php#L37)

Eloquent 的长度感知分页、简单分页、游标分页和偏移分批按应用作用域后的查询来源生成默认主键排序。测试用作用域改写 SQL 表别名，验证分页顺序、下一页标记、游标键和分批顺序。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项、eloquent_scopes 2 项和 pagination 15 项。真实 PostgreSQL 和 MySQL 各通过 1 项作用域用例。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-scope-pagination-alias-*.log。

Eloquent 按 ID 分批在作用域和底层查询前置回调生效后，用实际查询来源限定默认主键。调用者可显式提供列和输出别名。回归在作用域替换表别名后验证默认键降序惰性读取，以及显式列与输出别名的 each_by_id 索引。Windows x64、Rust 1.95.0 默认环境通过 database_query 28 项、eloquent_scopes 2 项和 pagination 15 项。真实 PostgreSQL 和 MySQL 各通过 1 项作用域用例。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-scope-chunk-alias-*.log。

Precognition 成功断言按固定上游精确比较头字段值，仅接受小写 `true`。真实 HTTP 回归确认旧实现误接受 `TRUE`，修复后拒绝缺失、`false` 和 `TRUE`。Windows x64 与 Rust 1.95.0 的 test_response_assertions 通过 11 项。precognition_http 在隔离 MySQL 8.4.13 下通过 8 项，固定浏览器夹具的专项按定义忽略。日志位于 target/tmp/moderation-win-02f9871d9/test-response-precognition-*.log。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L118)

TestResponse 的 Location 断言区分缺失响应头和无法读作 HTTP 头字段文本的响应头。真实 HTTP 回归复现旧实现把不可读的 Location 当作应用根地址并通过断言。修复后该响应断言失败，真正缺失 Location 时仍沿用固定上游的空字符串回退。Windows x64 与 Rust 1.95.0 的 test_response_metadata 和 test_response_assertions 共通过 20 项。日志位于 target/tmp/moderation-win-02f9871d9/test-response-location-opaque-*.log。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L408)

TestResponse 的响应头值断言按 PHPUnit 标量比较器对 UTF-8 文本执行不区分大小写的比较，子串断言按原始字节匹配。真实 HTTP 覆盖 CAFÉ 与 café、包含不透明字节的字段内仍可匹配文本，以及重复字段使用首值。旧实现复现 UTF-8 值匹配失败。Windows x64 与 Rust 1.95.0 的 test_response_assertions 和 test_response_metadata 共通过 20 项。日志位于 target/tmp/moderation-win-02f9871d9/test-response-header-values-*.log。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L351) 和 [PHPUnit 标量比较器](https://github.com/sebastianbergmann/comparator/blob/7.1.5/src/ScalarComparator.php#L41)。

TestResponse 的下载断言按原始头字节拆分 Content-Disposition，支持首个 filename 参数携带 UTF-8 文件名，失败信息包含已捕获的响应异常。实际 HTTP 响应覆盖中文文件名和既有参数顺序。Windows x64、Rust 1.95.0 的 test_response_metadata 和 test_response_assertions 共 20 项通过。日志位于 target/tmp/moderation-win-02f9871d9/test-response-download-utf8.log。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L422)

TestResponse 的 Cookie 过期属性解析接受等号两侧空白和带双引号的 Expires。真实 HTTP 验证 get_cookie 返回带引号日期的正确过期时间，带空白的 Max-Age 随测试时钟推进由有效变为过期。Windows x64、Rust 1.95.0 的 test_response_metadata 和 test_response_assertions 共通过 20 项。日志位于 target/tmp/moderation-win-02f9871d9/test-response-cookie-attribute.log。[固定上游 Cookie 解析](https://github.com/symfony/http-foundation/blob/v7.4.0/Cookie.php#L34)

TestResponse 的 Cookie 值断言与 get_cookie 共用解码，先移除值外侧空白和成对引号，再执行百分号解码。真实 HTTP 用带引号的 Ada%20Lovelace 验证两处均读取 Ada Lovelace，既有加密 Cookie 和过期断言继续通过。Windows x64 与 Rust 1.95.0 的两个响应集成目标共通过 20 项。日志位于 target/tmp/moderation-win-02f9871d9/test-response-cookie-value.log。[固定上游解析](https://github.com/symfony/http-foundation/blob/v7.4.0/Cookie.php#L46)

TestResponse 的 JSON 验证错误存在性断言接受值为 `null` 的已声明字段。真实 HTTP 覆盖自定义错误包路径、带点字段名、缺失字段和消息断言。指定字段的缺失断言仍按 `isset` 判定，整袋缺失断言仍检查字段数量。基于 `2279795e5` 的锁定源码快照在 Windows x64 与 Rust 1.95.0 下通过 `test_response_assertions` 和 `test_response_metadata` 共 20 项。日志见 `target/tmp/moderation-win-02f9871d9/test-response-json-validation-null-verified.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1080)

TestResponse 的精确验证错误断言检查实际错误包的所有字段键，包括数字键。实际 HTTP 回归中，列出 `email` 和 `0` 时通过，只列出 `email` 时拒绝额外的 `0`。修复前新增反例复现误通过。Windows x64、Rust 1.95.0 下两个响应集成目标共 20 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-numbered-errors-before.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-numbered-errors-verified.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1055)

TestResponse 的 JSON 验证断言按非负十进制索引查找数组错误包。真实 HTTP 覆盖单字段、批量、精确及缺失断言，并验证 `null`、越界索引、前导零和加号。Windows x64、Rust 1.95.0 的 `test_response_assertions` 和 `test_response_metadata` 共 20 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-json-list-errors.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1080)

TestResponse 的批量和精确验证断言接受预期列表中的整数错误字段，统一以十进制字段名查找。真实 HTTP 覆盖对象错误包中的混合字符串与整数、数组错误包中的 `[0, 1]` 及越界反例。Windows x64、Rust 1.95.0 的两个响应集成目标共 20 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-integer-error-selectors.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1020)

TestResponse 新增 `assert_session_has_inputs`，对应 `assertSessionHasInput` 的批量分支。列表检查字段是否存在，对象按键比较预期值，数字键条目可与具名条目混合。真实 HTTP 会话覆盖点路径、缺失字段、错误值和空值，并复验闪存输入在后续请求中的生命周期。Windows x64、Rust 1.95.0 的两个响应集成目标共 20 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-batch-session-input.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1522)

TestResponse 的 Session 错误断言支持列表中的整数错误字段。真实 HTTP 会话覆盖未命名入口和具名错误包入口，验证整数 `0` 命中现有错误，整数 `1` 命中缺失断言，并核对两项反例。Windows x64、Rust 1.95.0 的两个响应集成目标共 20 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-session-integer-errors.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1577)

TestResponse 的 `assert_exact_json` 保留标量根值。Laravel 将实际标量转成单元素数组，Rust 公开入口也接受标量形式的预期值。真实 HTTP 验证根值 `42` 匹配 `[42]` 和 `42`，拒绝空数组和 `43`。Windows x64、Rust 1.95.0 的两个响应集成目标共 21 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-exact-json-scalar.log`。[固定 AssertableJsonString](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L89)

TestResponse 的相似 JSON、片段及通配缺失路径断言也将非空标量根值视作单元素数组。真实 HTTP 回归验证 `42` 匹配 `[42]`，片段缺失断言拒绝 `[42]`，路径 `*` 命中索引 `0`。Windows x64、Rust 1.95.0 的两个响应集成目标共 21 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-json-scalar-assertions.log`。[固定 AssertableJsonString](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L107)

TestResponse 的通配缺失路径断言对齐固定 Laravel 使用的 PCRE 行尾行为。PHP 对照和真实 HTTP 回归均覆盖单个末尾 LF 命中、末尾 CRLF 或连续两个 LF 跳过，以及点分隔的后续路径命中。Windows x64、Rust 1.95.0 的 `test_response_assertions` 和 `test_response_metadata` 共 22 项通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-json-missing-path-lf.log`。[固定 AssertableJsonString](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L208)

TestResponse 的无序 JSON 路径断言逐层按值比较，忽略关联键并保留重复值数量。固定 Laravel 源码、PHP 8.5.12 和 PHPUnit 12.5.8 重跑单路径及批量的 124 条对照，纠正其中两条关联数组预期。Windows x64、Rust 1.95.0 的两个响应集成目标共 23 项通过，覆盖嵌套对象、对象与列表比较、批量入口及重复值反例。PHP 对照位于 `target/tmp/test-response-parity/canonicalizing-oracle.jsonl`，Rust 测试日志位于 `target/tmp/moderation-win-02f9871d9/test-response-json-canonicalizing-associative.log`。混合类型完整排序仍待核对。[固定 AssertableJsonString](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L252) [PHPUnit 12.5.8 使用的数组比较器](https://github.com/sebastianbergmann/comparator/blob/7.1.4/src/ArrayComparator.php#L39)

TestResponse 的无序 JSON 路径断言复用框架的 PHP 默认比较与稳定排序，覆盖数字和数字字符串混排、混合比较不满足传递性、递归排序，以及 PHPUnit 对字符串与数字的宽松比较。两个原始字符串仍逐字比较。PHP 8.5.12 和 PHPUnit 12.5.8 的 7 组混合对照见 `target/tmp/test-response-parity/canonicalizing-mixed-phpunit.jsonl`。Windows x64、Rust 1.95.0 的两个响应集成目标共 24 项通过，含 4 组新增 HTTP 回归，日志在 `target/tmp/moderation-win-02f9871d9/test-response-json-canonicalizing-mixed.log`。[数组比较器](https://github.com/sebastianbergmann/comparator/blob/7.1.4/src/ArrayComparator.php#L39) [标量比较器](https://github.com/sebastianbergmann/comparator/blob/7.1.4/src/ScalarComparator.php#L41)

用固定 Laravel AssertableJsonString、PHP 8.5.12 和 PHPUnit 12.5.8 对照 16 组含布尔值、空值、数字字符串及嵌套集合的无序路径断言。将同一批预期加入实际 HTTP 断言，五组预期失败的反例也符合上游。Windows x64、Rust 1.95.0 的 `test_response_assertions` 34 项通过。对照输出见 `target/tmp/test-response-parity/canonicalizing-boolean-null.jsonl`，Rust 日志见 `target/tmp/eloquent-raw/json-canonical-boolean-null.log`。

TestResponse 的普通和严格 JSON 结构断言遇到通配子项为 `null` 时，从当前层数据继续核对。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 的 6 组对照涵盖当前层和嵌套层、缺失键与标量反例。Windows x64、Rust 1.95.0 的两个响应集成目标共 25 项通过，新增真实 HTTP 回归覆盖普通入口和带显式数据的严格入口。对照和日志分别见 `target/tmp/test-response-parity/structure-wildcard-null-phpunit.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-json-structure-wildcard-null.log`。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L266)

TestResponse 的普通 JSON 结构断言按 PHP 数组键规则转换布尔值、空值和浮点选择器，保留带前导零的字符串键。严格断言保留选择器类型和实际键类型，按 PHP 默认顺序排序后使用 PHPUnit 标量规则比较，再核对实际键是否存在。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 实测 24 项，Windows x64、Rust 1.95.0 响应集成测试共通过 26 项，含 8 组新增 HTTP 用例。对照和日志见 `target/tmp/test-response-parity/structure-field-types-phpunit.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-json-structure-field-types.log`。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php) [PHP 数组键](https://www.php.net/manual/en/function.array-key-exists.php)

TestResponse 的 JSON 结构断言递归进入具名或通配子项时，会先尝试把字符串子项解码为 JSON，再核对子结构。字符串中的 `null` 进入独立子层，原始 JSON 的 `null` 继续使用当前层数据。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 实测 7 组，涵盖有效对象、额外字段、空数组和无效输入。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 27 项。对照和日志见 `target/tmp/test-response-parity/structure-json-string-phpunit.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-json-structure-string-child.log`。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php)

TestResponse 的精确 JSON 断言重建点路径前使用 PHP 的默认稳定键排序。数字键和等值数字字符串点路径保留输入顺序，覆盖顺序与固定 Laravel 一致。PHP 8.5.12 与 PHPUnit 12.5.8 实测 5 组，Windows x64、Rust 1.95.0 的两个响应集成目标共通过 28 项，含 5 组真实 HTTP 回归。对照和日志见 `target/tmp/test-response-parity/exact-json-key-sort-phpunit.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-exact-json-key-sort.log`。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L347)

Arr 的递归排序复用 PHP 默认稳定比较，列表按值、关联数组按键递归排序。相似 JSON、片段和缺失片段断言因此保留比较等值的混合值与键的输入顺序。PHP 8.5.12 与 PHPUnit 12.5.8 核对 4 组相似断言，Windows x64、Rust 1.95.0 的 support_arr、test_response_assertions 和 test_response_metadata 共通过 33 项，覆盖升降序和真实 HTTP。对照与日志见 `target/tmp/test-response-parity/similar-json-regular-sort-phpunit.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-json-recursive-sort.log`。[固定 Arr](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Collections/Arr.php#L1155)

TestResponse 的 JSON 断言共用缓存解码入口。根值为 `null` 或 `false` 时在字段断言和用户谓词执行前报错，`0` 和 `true` 可进入断言。Rust 的泛型 `json()` 继续提供原始 JSON 类型解码。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 30 项，新增真实 HTTP 用例覆盖四种根值。日志见 `target/tmp/moderation-win-02f9871d9/test-response-json-assertion-root-validation.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1273)

TestResponse 的 `json_at`、`collect` 和 JSON 终止诊断沿用固定 Laravel 的响应解码约束。有效响应的缺失路径仍返回空值，集合保留键与顺序，普通 `dump` 仍可输出任意有效 JSON 根值。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 30 项，覆盖标量根值、普通和流式响应及诊断行为。三语文档内容检查通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-json-path-decoding.log`。[固定上游](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

TestResponse 的会话、闪存输入和可序列化视图数据比较复用 PHPUnit 标量比较。数字 `1` 与字符串 `01` 相等，两个原始字符串继续按原文比较，嵌套关联数组仍检查键。PHP 8.5.12 与 PHPUnit 12.5.8 实测 5 组标量和嵌套对照。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 31 项，新增真实 HTTP 会话用例覆盖单字段、批量、闪存输入和缺失断言。证据见 `target/tmp/test-response-parity/session-scalar-phpunit.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-phpunit-scalar-equality.log`。[固定 PHPUnit 比较器](https://github.com/sebastianbergmann/comparator/blob/7.1.4/src/ScalarComparator.php#L41)

TestResponse 的批量会话和闪存输入存在性断言接受整数选择器，使用十进制键查找。PHP 8.5.12 上固定 Laravel Store 验证整数和字符串索引、空值、缺失字段及前导零。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 32 项，含真实 HTTP 会话回归。证据见 `target/tmp/test-response-parity/session-integer-selectors-php.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-session-integer-selectors.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

TestResponse 的 JSON 和 Session 验证消息子串断言接受数字等标量片段，按固定 Laravel 的 Str::contains 规则比较。PHP 8.5.12 实测 6 组，覆盖数字消息、数字片段、候选列表、空字符串与空消息。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 33 项，包含 JSON 与真实 HTTP 会话回归。证据见 `target/tmp/test-response-parity/validation-scalar-fragments-php.jsonl` 和 `target/tmp/moderation-win-02f9871d9/test-response-validation-scalar-fragments.log`。[固定 Str](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Str.php)

TestResponse 新增 `assert_json_with` 和公开 `AssertableJson`，覆盖闭包入口、字段存在与缺失、计数、严格值比较、谓词、嵌套层、首项、逐项及 `etc`。根关联对象和子层验证未检查字段。Rust 谓词接收原始 JSON 值。类型匹配、包含匹配、批量匹配和其余便利入口继续跟踪。固定 Laravel 配合 PHP 8.5.12 和 PHPUnit 12.5.8 通过 4 个对照测试，Windows x64、Rust 1.95.0 两个响应集成目标共通过 34 项，三语文档内容检查通过。日志见 `target/tmp/test-response-parity/fluent-json-phpunit.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-fluent-json.log`。[固定 AssertableJson](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/AssertableJson.php)

AssertableJson 补齐 null、否定、批量值及类型匹配，以及严格包含和谓词包含。PHP 类型名沿用 gettype，包含断言在字段为空或缺失时查询当前层。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 的四项对照通过，数组不匹配反例在上游产生一条诊断格式化警告。Windows x64、Rust 1.95.0 两个响应集成目标共通过 35 项，三语文档内容检查通过。日志见 `target/tmp/test-response-parity/fluent-json-matching-phpunit.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-fluent-json-matching.log`。计数范围及批量存在性等入口继续跟踪。[固定 Matching](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/Concerns/Matching.php)

AssertableJson 补齐数量范围、字段计数、批量存在或缺失以及首项检查。直接字段计数不标记字段，`has_count` 同时标记字段，`has_first` 可先检查总数再进入首项。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 对照通过 4 项，Windows x64、Rust 1.95.0 两个响应集成目标共通过 36 项，三语文档内容检查通过。日志见 `target/tmp/test-response-parity/fluent-json-counts-phpunit.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-fluent-json-counts.log`。[固定 Has](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/Concerns/Has.php)

AssertableJson 增加当前层的字段诊断 `dump`、可捕获输出的 `dump_to`、终止诊断 `dd` 及链式 `tap`。Rust 输出格式为缩进 JSON，`dd` 复用 TestResponse 的诊断错误。真实 HTTP 测试验证嵌套输出、缺失字段输出及输出操作后的额外字段检查。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 37 项，三语文档内容检查通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-fluent-json-diagnostics.log`。[固定 Debugging](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/Concerns/Debugging.php)

AssertableJson 新增 `where_all_type_any`，为每个字段传入类型名切片，沿用单字段入口的精确匹配及已检查字段标记。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 的 2 项对照验证单个类型与列表混用，以及列表中的竖线按字面量处理。Windows x64、Rust 1.95.0 的 `test_response_assertions` 与 `test_response_metadata` 共通过 39 项。三语文档内容及 Rust 格式检查通过。日志见 `target/tmp/test-response-parity/fluent-batch-types-phpunit.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-batch-types.log`。[固定 Matching](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/Concerns/Matching.php#L188)

AssertableJson 的 `where_contains_entry_matching` 将元素值和键传入同一谓词。Rust 使用字符串键，数组索引以十进制表示，标量以键 `0` 参与匹配。固定 Laravel、PHP 8.5.12 和 PHPUnit 12.5.8 的 2 项对照覆盖对象、数组、标量、空值回退及索引错误。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 39 项，三语文档内容及 Rust 格式检查通过。日志见 `target/tmp/test-response-parity/fluent-entry-match-phpunit.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-entry-match.log`。[固定 Matching](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/Concerns/Matching.php#L204)

AssertableJson 增加 `from_value` 和 `from_response`，分别借用独立 JSON 夹具或响应已缓存的 JSON。响应闭包入口复用后者。直接构造的断言层通过 `interacted()` 检查字段覆盖。真 HTTP 与独立夹具用例验证嵌套、标量拒绝、已解码文档复用和额外字段断言。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 38 项，三语文档内容检查通过。日志见 `target/tmp/moderation-win-02f9871d9/test-response-fluent-json-constructors.log`。[固定 AssertableJson](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/Fluent/AssertableJson.php)

AssertableJson 增加 `when`、`unless` 及带备选分支的入口。Rust 使用显式布尔条件和可变借用闭包，字段检查沿用当前层。Laravel 动态代理和任意回调返回值仍是语言适配边界。固定 Laravel、PHP 8.5.12 与 PHPUnit 12.5.8 的两项对照通过。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 39 项，三语文档内容检查通过。日志见 `target/tmp/test-response-parity/fluent-json-conditions-phpunit.log` 和 `target/tmp/moderation-win-02f9871d9/test-response-fluent-json-conditions.log`。[固定 Conditionable](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Conditionable/Traits/Conditionable.php)

TestResponse 的 `assert_header_contains` 复用 `ContentValues` 接受单值或候选列表。按固定 Laravel 的字符串规则，只在首个同名响应头中查找任一非空、区分大小写的候选值。固定 Laravel 的 `Str::contains` 在 PHP 8.5.12 上通过六组对照。Windows x64、Rust 1.95.0 在 `b1cf0e0d6` 快照叠加本批代码后通过 39 项响应集成测试，包含候选列表匹配、空列表、重复同名头和缺失头。三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

TestResponse 的 `assert_view_has_all` 支持整数选择器及同批具名预期值。整数按十进制字段名查找，显式空值仍视为存在，带前导零的字符串字段名按原样查找。固定 Laravel 的 Arr 在 PHP 8.5.12 上通过五组键查找对照。Windows x64、Rust 1.95.0 的两个响应集成目标通过 39 项，真实 HTTP 视图覆盖正负整数、空值、混合绑定、缺失字段和浮点选择器拒绝。三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/view-integer-*.log`。

TestResponse 的 Session 精确错误断言区分数字和数字字符串。正向断言依固定 Laravel 规则将布尔值转成字符串，否定断言直接比较原值。PHP 8.5.12、PHPUnit 12.5.8 与固定 Laravel MessageBag 的对照通过 13 个断言。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 40 项。首轮 HTTP 夹具缺少响应正文，补齐后通过。三语内容检查通过。日志见 `target/tmp/test-response-header-contains/session-error-types-*.log`。

TestResponse 的 Session 精确错误断言按 MessageBag 返回的结构比较。通配字段绑定匹配某一字段完整且有序的格式化消息列表。真实 HTTP 用例覆盖具名错误包、格式化列表、顺序、单条文本和跨字段拼接。固定 Laravel MessageBag 配合 PHP 8.5.12 与 PHPUnit 12.5.8 对照通过 4 个断言。Windows x64、Rust 1.95.0 的两个响应集成目标共通过 41 项，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/session-wildcard-*.log`。

TestResponse 的 JSON 全量无错误断言区分缺失的错误字段与显式空值。空数组、空对象及缺失路径通过，已有字段为标量或空值时给出响应诊断。按字段检查仍以具体错误项为准。本批用固定 Laravel 的 Arr 与 PHP 8.5.12 对照六组嵌套错误字段，并在 Windows x64、Rust 1.95.0 上通过 42 项响应集成测试。证据见 `target/tmp/test-response-header-contains/json-error-bag-*.log`。

TestResponse 的 `streamed_content` 在普通响应或流内容被替换的响应上失败时，使用与其他响应断言相同的诊断，包含已捕获的异常。固定 Laravel 的该入口同样经响应诊断报告类型不符。首次加入 Windows x64 捕获回归时，三个夹具受默认语言配置影响，在读取响应流前失败。为捕获夹具显式配置 BCP 47 语言后，Rust 1.95.0 的三个响应集成目标通过 45 项，包括体积上限、超时取消和后续请求恢复。日志见 `target/tmp/test-response-header-contains/stream-diagnostic-rust.log`。

TestResponse 的 `assert_location` 将合法 UTF-8 的 Location 交给原有 URL 生成器规范化。真实 HTTP 用例验证中文相对路径与应用绝对地址等价、不同中文路径失败、非法 UTF-8 失败及缺失头的空地址回退。Windows x64、Rust 1.95.0 的三个响应集成目标通过 45 项。日志见 `target/tmp/test-response-header-contains/utf8-location-rust.log`。

TestResponse 新增 `assert_json_count_at_segments`，对应固定 Laravel JSON 计数断言的数组路径参数，复用框架路径读取规则。真实 HTTP 用例验证带点字段、通配段、根节点及缺失路径。固定 Laravel 的 `data_get` 在 PHP 8.5.12 上通过五组对照。Windows x64、Rust 1.95.0 的三个响应集成目标共通过 46 项，三语内容检查通过。日志见 `target/tmp/test-response-header-contains/json-count-segments-*.log`。

TestResponse 新增 `json_at_segments`、`assert_json_path_at_segments` 和 `assert_json_path_at_segments_where`，对应固定 Laravel JSON 读取和路径断言的数组参数。沿用上一批验证的路径读取规则。真实 HTTP 用例覆盖带点字段、通配段、缺失路径读取为空值，以及字符串与数字严格区分。Windows x64、Rust 1.95.0 的三个响应集成目标共通过 46 项，三语内容检查通过。日志见 `target/tmp/test-response-header-contains/json-path-segments-rust.log`。

TestResponse 的 `assert_json_path_canonicalizing_at_segments` 对应固定 Laravel `assertPathCanonicalizing` 的数组路径参数，复用已经对照验收的路径读取与比较逻辑。真实 HTTP 用例覆盖带点字段、通配段、列表顺序变化、重复次数及内容差异。Windows x64、Rust 1.95.0 的三个响应集成目标通过 46 项，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/json-canonical-segments-rust.log`。

TestResponse 的 `collect_at_segments` 对应固定 Laravel `collect` 的数组路径参数，复用已验收的路径读取和集合转换。真实 HTTP 用例覆盖带点字段的列表、集合中保留带点键及缺失路径返回空集合。Windows x64、Rust 1.95.0 的三个响应集成目标通过 46 项，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/json-collect-segments-rust.log`。

TestResponse 新增 `assert_json_is_array_at_segments` 和 `assert_json_is_object_at_segments`，对应固定 Laravel 数组和对象断言的数组路径参数。两个入口复用既有路径读取以及列表和关联对象判定。真实 HTTP 用例覆盖带点字段、通配段、根节点、类型不匹配和缺失字段。Windows x64、Rust 1.95.0 的三个响应集成目标通过 46 项，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/json-shape-segments-rust.log`。

TestResponse 的 `dump_at_segments`、`dump_at_segments_to` 和 `dd_json_at_segments` 对应固定 Laravel `dump` 和 `ddJson` 的数组路径参数。HTTP 夹具验证带点字段的值写入输出、缺失路径输出空值，以及终止诊断携带选中的 JSON 值。Windows x64、Rust 1.95.0 的三个响应集成目标通过 46 项，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/json-diagnostic-segments-rust.log`。

Validation 的 ASCII 规则按固定上游接受可打印 ASCII 以及 TAB、LF、CR、0x10 和 0x13，拒绝 NUL、DEL 和非 ASCII 字符。Windows x64、Rust 1.95.0 的标量验证通过 9 项，真实 HTTP 定向验证通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/validation-ascii-*.log。[固定 Laravel 验证规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L159) 和 [portable-ascii 字节范围](https://github.com/voku/portable-ascii/blob/2.0.3/src/voku/helper/ASCII.php#L177)。

Validation 的 ulid 入口复用 Str::is_ulid。Windows x64、Rust 1.95.0 的标量套件通过 10 项，新增用例逐字符核对固定字母表，验证首位上界、长度和非字符串输入。日志位于 target/tmp/moderation-win-02f9871d9/validation-ulid-alphabet.log。[固定上游验证规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L2573) 和 [Symfony ULID](https://github.com/symfony/uid/blob/v7.4.0/Ulid.php#L44)。

Validation 数组规则复核覆盖 array_keys、required_array_keys、in_array_keys、contains 和 doesnt_contain。公开规则入口用 12 组输入验证空值键、数字键、带前导零的键、字面点号键及宽松包含与严格排除。Windows x64、Rust 1.95.0 的标量套件共通过 11 项。日志位于 target/tmp/moderation-win-02f9871d9/validation-array-key-contracts.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L437)

Validation 的 integer 规则补验带符号的零、尾随 NUL、科学计数法和严格模式的有符号 64 位上界。原生 PHP FILTER_VALIDATE_INT 对照确认零和带符号的零通过，尾随 NUL 与科学计数法字符串失败。Rust 公开规则入口确认仅第一个参数决定严格模式。Windows x64 与 Rust 1.95.0 的 alignment_validation 共 9 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-integer-modes.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L1505)

Validation 的 decimal 规则补验九组输入，覆盖小数位精确值与范围、末尾 LF 与 CRLF、科学计数法、零位小数和 JSON 数字转为文本时的尾零。Windows x64、Rust 1.95.0 的 alignment_validation 共 9 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-decimal-lexical.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L651)

Validation 的 same 和 different 补验 10 组依赖字段输入，覆盖缺失与显式空值、严格类型、对象键顺序、多个依赖参数及各通配行的独立字段解析。Windows x64、Rust 1.95.0 的标量套件 12 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-same-different.log。[same](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L2427) 与 [different](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L681)。

Validation 的 different 错误消息补验确认，第二个依赖字段发生冲突时，消息使用首个参数的显示名，与固定 ReplacesAttributes 一致。Windows x64、Rust 1.95.0 的标量套件 12 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-different-message.log。[固定消息替换](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ReplacesAttributes.php#L91)

Validation 的 in_array 在无通配符的依赖路径中按原路径定位候选值，区分转义的字面点号和嵌套字段。公开规则入口覆盖两种路径、各自的反例和常规通配路径。Windows x64、Rust 1.95.0 的 validation_scalars 13 项与 alignment_validation 9 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-in-array-literal.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L1464)

Validation 的 in_array 将转义星号作为字面键。公开规则入口验证星号键可被精确命中，其他候选值在该路径下失败，普通通配符仍可匹配嵌套候选。Windows x64、Rust 1.95.0 通过 validation_scalars 13 项及 alignment_validation 9 项。日志位于 target/tmp/moderation-win-02f9871d9/validation-in-array-literal-star.log。

Validation 的 in_array 复用字段路径展开处理完整通配段与转义键的组合。公开规则入口验证 groups.*.a\.b 命中字面点号字段，以及 groups.*.\* 命中字面星号字段。Windows x64、Rust 1.95.0 的 validation_scalars 与 alignment_validation 共 22 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-in-array-mixed-path.log。

Validation 的 in_array 依赖路径在当前行代入通配索引。两个候选行的回归确认首行通过、次行无法借用首行值；候选路径缺少足够索引时返回 InvalidPath，与固定上游替换参数不足时报错相对应。Windows x64、Rust 1.95.0 的 validation_scalars 共通过 14 项。日志位于 target/tmp/moderation-win-02f9871d9/validation-in-array-row-index.log。[固定上游索引替换](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Validator.php#L792)

Validation 的 distinct 直接展开字段路径，避免扁平化时字面点号键被同名嵌套路径覆盖。回归在同一负载中确认字面键的重复值失败，嵌套路径的不同值通过。Windows x64、Rust 1.95.0 的标量套件 15 项、含真实 HTTP 的流式规则教程套件 3 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-distinct-path.log。[固定上游候选分组](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L890)

Validation 的 distinct:strict,ignore_case 补验混合输入。逐项核对数字、布尔值、Unicode 大小写和尾随换行对应的错误位置。Windows x64、Rust 1.95.0 的 validation_scalars 共 16 项通过。首轮测试代码传入了 MessageBag::has 不接受的引用类型，改用字符串切片后通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-distinct-ignore-case-final.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L856)

带版本参数的 UUID 验证按固定上游编解码器处理无连字符、花括号和 URN 表示，再检查 UUID 版本及变体。nil 与 max 走同一解析路径。无版本参数的规则继续要求标准连字符形式。Windows x64、Rust 1.95.0 的 validation_scalars 17 项及 strings 8 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-uuid-codec.log。[固定验证入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L2585) 与 [UUID 编解码器](https://github.com/ramsey/uuid/blob/4.9.2/src/Codec/StringCodec.php#L96)。

Validation 的 alpha、alpha_dash、alpha_num 使用规则共用 CSV 解析读取首个模式参数。回归确认带引号的 ascii 启用 ASCII 模式，后续字段的 ascii 不改变模式。Windows x64、Rust 1.95.0 的 validation_scalars 18 项与包含真实 HTTP 的 validation_fluent_tutorial 3 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-alphabetic-csv.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L361)

Validation 的 timezone 规则补验 12 组输入，覆盖地域分组、国家筛选、参数的大小写与 CSV 引号、时区标识的大小写，以及兼容别名。America/Coyhaique 用例对应仓内固定 IANA 2025b 数据。Windows x64 与 Rust 1.95.0 的 validation_scalars 共 19 项通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-timezone-groups.log。[固定上游规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L2547)

Validation 的 mac_address、ip、ipv4 和 ipv6 补验 17 组地址格式。MAC 覆盖冒号、连字符、点号及错误分隔符，IP 覆盖地址族、IPv4 映射 IPv6、前导零、区域标识和方括号。Windows 原生 PHP 7.4.3 对照验证了 MAC 的三种分隔格式，Windows x64 与 Rust 1.95.0 的 validation_scalars 共通过 20 项。日志位于 target/tmp/moderation-win-02f9871d9/validation-address-formats.log。[固定上游 MAC 验证](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L1553)

Validation 的 json 规则从真实 HTTP 入口补验仓内文档约定的深度边界。127 层返回 200，128 层返回 422。固定上游调用 json_validate，仓内继续采用已登记的容器深度限制。Windows x64、Rust 1.95.0 与隔离 MySQL 8.4.13 的 HTTP 套件 25 项及标量套件 20 项全部通过。首轮 HTTP 套件发现并发语言夹具依赖宿主回退语言，且预期仍是旧错误结构。显式配置英语回退并核对当前错误结构后复验通过。日志位于 target/tmp/moderation-win-02f9871d9/validation-full-http-json-limit*.log。[固定上游 JSON 规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L1564)

PCRE 选项补验 S 与 X 同时使用仍保留原匹配结果，n 允许命名捕获及局部关闭自动捕获限制，r 阻止 Unicode 与 ASCII 的跨字符集大小写匹配。另确认起始 (*UTF) 单独使用时接受代码单元转义，追加 u 后拒绝该转义。Windows x64、Rust 1.95.0 的 validation_regex_tutorial 两项通过，含原固定语料及真实 HTTP。日志位于 target/tmp/moderation-win-02f9871d9/validation-pcre-option-interactions.log。[固定 PHP 选项实现](https://github.com/php/php-src/blob/php-8.5.12/ext/pcre/php_pcre.c#L658)

Query Builder 的 ID 惰性分批按结果回调返回的行数更新剩余额度，批次扩展时继续读取，达到额度后停止。真实 HTTP 回归覆盖回调扩展到超过批大小和剩余额度两种情况。Windows x64、Rust 1.95.0 的分页套件报告 15 项，SQLite 执行实际分页。隔离 PostgreSQL 18.7 和 MySQL 8.4.13 的分页场景各通过 1 项。首轮 MySQL 包装器未映射测试目标要求的环境变量，该次未执行数据库分支。映射后使用必需环境变量重新验收。日志位于 target/tmp/moderation-win-02f9871d9/query-lazy-expanded-batches*.log。[固定惰性分批](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php#L319)

Query Builder 的偏移惰性读取在结果回调扩大批次时，按原批大小推进偏移，按回调后的行数扣减剩余额度。真实 HTTP 回归以 offset 1 和 limit 6 验证 lazy 读取两批，也验证 chunk_map 按上游的批大小相等条件结束。Windows x64 与 Rust 1.95.0 的分页套件报告 15 项，SQLite 执行实际分页。PostgreSQL 18.7 与 MySQL 8.4.13 的隔离分页各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/query-offset-lazy-expanded*.log。[固定惰性分批](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php#L236)

Query Builder 的 ID 分批对显式游标列按完整列名替换已有排序。真实 HTTP 分别验证限定列保留既有未限定排序，以及同名列替换排序。框架自动限定的 Eloquent 主键继续识别原未限定排序。Windows x64、Rust 1.95.0 的分页套件报告 15 项，SQLite 执行实际分页。隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/query-chunk-order-exact*.log。[固定上游排序替换](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3103)

Eloquent 的 ID 分批从结果回调处理后的末项读取原始游标键。回归验证将当前主键置空后仍能依次读取四个模型，末项确实没有原始键时继续返回分批错误，提前停止仍可成功。Windows x64、Rust 1.95.0 的 eloquent_scopes 默认 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-chunk-raw-original*.log。[固定模型边界键](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Concerns/BuildsQueries.php#L384)

Eloquent Builder 的偏移分批复验覆盖结果回调扩大批次。lazy 读取两批，chunk_map 在首批行数与请求批大小不符时停止。首轮夹具假定模型实现 Clone，改用公开构造入口追加模型后通过。Windows x64、Rust 1.95.0 的作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 的作用域场景各通过 1 项。关系入口的 chunk_map 仍需单独核对，其共用宏目前转发到 lazy。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-expanded-offset*.log。

Eloquent 关系的 chunk_map 使用普通分批停止条件，lazy 保留惰性读取的停止条件。HasMany 的公开约束回调扩大批次后，chunk_map 仅映射首批，lazy 仍读取两批。共用实现同步覆盖可转发关系、多对多及多态目标的装配。Windows x64、Rust 1.95.0 的作用域套件 2 项和分页套件报告 15 项，隔离 PostgreSQL 18.7 与 MySQL 8.4.13 的 HasMany 作用域用例各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-relation-chunk-map*.log。

BelongsToMany 的真实 HTTP 分批回归验证中间表标签水合。结果回调扩大每批后，lazy 读出三批且保留每个标签，chunk_map 仅映射首批且保留其标签。Windows x64、Rust 1.95.0 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的分页专项各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/eloquent-pivot-expanded-*.log。

显式日期格式的分钟 `i` 和秒 `s` 按 PHP 8.5.12 的规则各读取两位数字。以 `caa28451d` 为基线，复用共享日历解析器并通过 Date 的公开格式构造入口和 Validation 的 `date_format` 回归测试。Windows x64 与 Rust 1.95.0 的 `date_format_creation` 4 项及 `validation_scalars` 21 项通过。PHP 对照和 Rust 测试日志位于 `target/tmp/validation-date-width/`。[固定 PHP 格式扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L2276) [固定 Laravel 日期格式规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L654)

显式日期格式按扫描顺序应用 `a`／`A`，并按 PHP 8.5.12 处理零点、24 小时进位、带点标记及在标记后重设小时。Windows x64 与 Rust 1.95.0 通过 Date、格式匹配、日期解析、真实 HTTP 请求和 Validation 五个目标共 35 项。请求测试应用补齐 BCP 47 语言配置 `en`，空响应直接核对解码得到的 JSON null。对照及回归日志位于 `target/tmp/validation-date-width/` 下的 `php-meridian.log` 和 `cargo-meridian-final.log`。[固定 PHP 格式扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L2263)

显式日期格式在输入耗尽后只继续处理 `!`、`|` 和 `+`。格式空格在输入仍有数据时允许匹配零个空白字符。PHP 8.5.12 实测八组边界。Windows x64 与 Rust 1.95.0 的 Date 格式构造、格式匹配、真实 HTTP 请求和 Validation 共 32 项通过。日志见 `target/tmp/validation-date-width/` 下的 `php-format-exhausted.log` 和 `cargo-format-exhausted.log`。[固定 PHP 格式扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L2461)

显式日期格式 `z` 在读取年内日序时立即归一化日期，后续格式符可以覆盖年、月或日分量。PHP 8.5.12 实测八组，包含闰年、跨年、后续字段覆盖及小时溢出。Windows x64 与 Rust 1.95.0 的日期构造、格式匹配、真实 HTTP 请求及 Validation 共 33 项通过。首轮触及 32 GB 构建停线，构建守卫持锁清理后重跑通过。对照及回归日志为 `target/tmp/validation-date-width/php-ordinal.log` 和 `cargo-ordinal-retry.log`。[固定 PHP 格式扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L2177)

显式日期格式 `M` 和 `F` 按 PHP 8.5.12 扫描月份名称，后续的点号或非 ASCII 字符由后续格式符处理。公开 Date 入口验证了月份名称后的标点、转义字符、罗马数字和月份缩写。Windows x64 与 Rust 1.95.0 在日期构造、格式匹配、真实 HTTP 请求和 Validation 共通过 34 项。对照和测试日志为 `target/tmp/validation-date-width/php-text-month.log` 和 `cargo-text-month.log`。[固定 PHP 月份扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L619)

显式日期格式 `D` 和 `l` 按 PHP 8.5.12 的星期名称扫描边界保留后续分隔符。公开 Date 入口验证点号、括号和斜线、同一格式中的两个星期名称、复数名称以及不受支持的分隔符。Windows x64 与 Rust 1.95.0 的日期构造、格式匹配、真实 HTTP 请求和 Validation 共 35 项通过。对照和测试日志为 `target/tmp/validation-date-width/php-text-weekday.log` 和 `cargo-text-weekday.log`。[固定 PHP 星期名称扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L674)

显式日期格式按 PHP 8.5.12 在命名时区后的冒号处结束扫描，数值偏移内仍可读取冒号。七组对照覆盖 UTC、EST、IANA 名称、带加号的名称、含秒偏移及非法尾部。Windows x64 与 Rust 1.95.0 的日期构造、格式匹配、真实 HTTP 请求及 Validation 共 36 项通过。对照和回归日志位于 `target/tmp/validation-date-width/` 下的 `php-zone-separator.log` 和 `cargo-zone-separator.log`。[固定 PHP 时区名称扫描器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L834)

显式日期格式读取时区时，按 PHP 8.5.12 处理名称或偏移前的空格、制表符和左括号，并在时区结束后消费可配对的右括号。十组对照覆盖嵌套括号、未闭合左括号、孤立右括号、大小写及后续字面量。Windows x64 与 Rust 1.95.0 的日期构造、格式匹配、真实 HTTP 请求及 Validation 共 37 项通过。日志见 `target/tmp/validation-date-width/php-zone-parentheses.log` 和 `cargo-zone-parentheses.log`。[固定 PHP 时区解析器](https://github.com/php/php-src/blob/php-8.5.12/ext/date/lib/parse_date.re#L904)

Laravel 的 `date_format` 和带格式日期比较使用 PHP 原生格式。PHP 8.5.12 对照确认原生 `c` 不展开为 ISO 8601，显式 ISO 格式和转义字面量可以使用。Validation 两条入口复用原生格式解析，Date 与请求日期保留 Carbon 的 `c` 展开。Windows x64 与 Rust 1.95.0 的日期构造、格式匹配、真实 HTTP 请求及 Validation 共 38 项通过。首次编译缺少 `civil::` 路径限定，修正后重跑通过。日志见 `target/tmp/validation-date-width/php-validation-native-format.log` 和 `cargo-validation-native-format-retry.log`。[固定 Laravel 验证规则](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php#L608)

固定 Laravel Validator 仅对依赖字段规则替换通配符。日期顺序规则按当前行解析参数，`date_equals` 则按字面字段路径读取。PHP 8.5.12 使用固定 `ValidatesAttributes` trait 和最小字段读取夹具，确认数组行路径、显式行号和名称为 `*` 的对象键分别返回失败、成功和成功。Windows x64 与 Rust 1.95.0 的 `validation_scalars` 和 `validation_fluent_tutorial` 共 26 项通过，包含真实 HTTP。日志见 `target/tmp/validation-date-width/php-date-wildcards.log` 和 `cargo-date-wildcards.log`。[固定 Laravel 依赖规则清单](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Validator.php#L239)

日期顺序规则仅在当前验证字段由通配符展开时替换参数中的星号。普通字段按字面路径读取名称为 `*` 的键，目标缺失时沿用日期比较的空值规则。PHP 8.5.12 以固定 `ValidatesAttributes` trait 对照三组输入。Windows x64 与 Rust 1.95.0 的标量与真实 HTTP 流式验证共 26 项通过。日志见 `target/tmp/validation-date-width/php-date-literal-stars.log` 和 `cargo-date-literal-stars.log`。[固定 Laravel 参数替换入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Validator.php#L729)

Eloquent Collection 的自定义表聚合通过三库专项复验。归档表中的模型从关联表加载非零计数，同一主键在集合中重复出现时两项均取得该计数，另一模型保持零计数。混合模型表的集合在调用 `load_count` 时返回明确错误。Windows x64 与 Rust 1.95.0 在 SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过包含本场景的集成用例。日志见 `target/tmp/validation-date-width/eloquent-collection-count-*.log`。[固定 Laravel Collection 聚合入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Collection.php#L119)

Eloquent Builder 补齐 `model_keys()`，按模型实际表限定主键并复用 `pluck` 的查询与结果处理。归档表回归验证主键条件和结果回调。Windows x64 与 Rust 1.95.0 在 SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过包含本场景的集成用例。首轮编译发现列参数需要显式构造为 `Column::Identifier`，修正后重跑通过。日志见 `target/tmp/validation-date-width/eloquent-model-keys-*.log`。[固定 Laravel Builder 入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1160)

Eloquent Builder 的 `find_sole` 接入已有 `Key` 参数，支持标量、数组和 `Vec`，并复用 `where_key`、查询投影和 `sole` 的行数裁决。回归覆盖重复主键、受全局作用域过滤的主键、空列表，以及有两条匹配记录时的错误。Windows x64 与 Rust 1.95.0 的 SQLite `eloquent_scopes` 套件 2 项通过，隔离 PostgreSQL 18.7 与 MySQL 8.4.13 各通过实际运行的作用域用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-find-sole-list-*.log`。[固定 Laravel Builder 入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L626)

Eloquent Builder 的 `find_many_or_fail` 按固定 Laravel 使用的 `array_unique` 字符串语义计算主键去重数。PHP 8.5.12 实测覆盖 `false`、`null`、空字符串和整数零。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过作用域专项 1 项。日志见 `target/tmp/validation-date-width/php-find-many-dedup.log` 和 `eloquent-find-many-dedup-*.log`。[固定 Laravel 主键查找入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L658)

Eloquent Builder 公开 `new_model_instance`，现有 `make` 复用该入口。构造自定义表模型时先设定模型表，再执行批量赋值。公开入口的回归覆盖未持久化状态、查询连接、自定义表、转换和显式属性覆盖待填属性。Windows x64 与 Rust 1.95.0 在 SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过包含本场景的集成用例。日志见 `target/tmp/validation-date-width/eloquent-new-model-instance-*.log`。[固定 Laravel Builder 入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1834)

Eloquent Builder 补齐 `create_quietly`、`force_create` 与 `force_create_quietly`，复用现有异步创建流程及任务局部的事件与批量赋值作用域。回归覆盖待填的受保护主键、显式受保护主键、普通保护恢复、完整事件顺序及静默创建绕过事件取消。首次组合调用未满足 `Send` 约束，改用现有任务局部作用域实现后重跑通过。Windows x64 与 Rust 1.95.0 在 SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过包含本场景的事件用例。日志见 `target/tmp/validation-date-width/eloquent-builder-create-*.log`。[固定 Laravel 创建入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1290)

Eloquent Builder 补齐 `on_delete`，支持异步替代删除操作，后注册的回调覆盖先前回调，克隆保留当前回调。Rust 回调接收消费了本次回调的查询，可调用现有查询入口。集成用例验证自定义更新、永久删除绕过回调及批量操作的事件边界。Windows x64 与 Rust 1.95.0 在 SQLite、隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过包含本场景的事件用例。日志见 `target/tmp/validation-date-width/eloquent-on-delete-*.log`。[固定 Laravel 删除入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1563)

Eloquent Builder 补齐批量 `touch`。空列列表使用模型的默认更新时间列，显式列列表使用同一个时间戳。Rust 以 `None` 表达没有默认列，以 `Some(0)` 表达执行更新但无匹配行。回归验证默认列、显式多列、列隔离及影响行数。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过作用域专项 1 项。日志见 `target/tmp/validation-date-width/eloquent-touch-*.log`。[固定 Laravel 批量 touch](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1365)

Eloquent Builder 的 `upsert` 按当前模型实例判断是否启用唯一 ID，并使用实例配置的列和生成器。自定义表回归用已有主键验证省略键时命中同一行并更新指定列。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过该作用域用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-upsert-instance-ids-*.log`。[固定 Laravel 唯一 ID 逻辑](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1490)

Eloquent Builder 在普通更新和增减计数时，将自动生成的更新时间戳交给模型写入转换，再取其原始存储值。显式更新时间值继续直接写入。回归验证普通更新与自增的模型转换，以及自减的显式值优先级。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 与 MySQL 8.4.13 各通过作用域用例 1 项。联表更新的 SQL 列限定另待核对。日志见 `target/tmp/validation-date-width/eloquent-updated-at-mutator-*.log`。[固定 Laravel 更新时间戳逻辑](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1448)

Eloquent Builder 的普通更新和计数更新按查询目标表或别名限定更新时间列。同一列同时收到限定值和未限定值时，优先使用限定值。联表自连接回归验证显式值、自动值及现有时间戳转换，计数回归验证同一目标列的额外赋值不会覆盖增量。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过该作用域用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-joined-updated-at-*.log`。[固定 Laravel 更新时间戳逻辑](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1448)

Eloquent Builder 批量软删除和恢复按查询的目标表或别名定位删除时间列。批量软删除走普通更新路径，自动更新时间应用模型写入转换。自连接回归验证首次软删除、重复删除为零行、时间戳转换与仅恢复已软删除行。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过该用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-joined-soft-delete-*.log`。[固定 Laravel 软删除和恢复](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/SoftDeletingScope.php#L36)

Eloquent Builder 的主键条件和 `model_keys` 以当前查询来源限定主键，与 `set_query` 后现用的表别名保持一致。自连接回归验证直接读取主键，以及指定投影和主键列表的 `find_sole`。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 与 MySQL 8.4.13 各通过该用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-key-query-alias-*.log`。[固定 Laravel 主键条件](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L282)

Eloquent Model 以显式 Rust 函数表声明具名局部作用域，Builder 提供 `has_named_scope` 和 `scopes`。局部作用域共用既有条件分组逻辑，按调用顺序接收位置参数。回归验证模型隔离、OR 条件分组、参数传递及未知作用域错误。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过该用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-named-scopes-*.log`。[固定 Laravel 具名作用域入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1601)

Eloquent 局部作用域按固定 Laravel 规则分别处理既有条件和作用域新增条件。包含 OR 的一组以其首个布尔连接符接入，并保留组内优先级。回归覆盖作用域首项 OR 以及已有 OR 条件后追加 AND 作用域。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过该用例 1 项。经 `set_query` 预置的底层条件与局部作用域首项 OR 的组合仍待核对。日志见 `target/tmp/validation-date-width/eloquent-local-scope-boolean-*.log`。[固定 Laravel 作用域条件分组](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1722)

Eloquent `set_query` 将显式底层查询的 WHERE 条件接入模型条件序列，使首项 OR 的局部作用域可以与之组合。原有 WHERE 绑定覆盖连同原条件保留。回归以绑定覆盖选中一行，再由 OR 作用域补入另一行。Windows x64 与 Rust 1.95.0 的 SQLite 作用域套件 2 项通过，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过该用例 1 项。日志见 `target/tmp/validation-date-width/eloquent-replaced-query-local-scope-*.log`。[固定 Laravel 作用域分组](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L1722)

TestResponse 的 JSON 无错误断言按固定 Laravel 的 isset 语义检查显式字段。错误载荷为字符串时，数字选择器按字节检查偏移，支持负偏移，越界及非整数选择器不命中。PHP 8.5.12 的八组对照和 Windows x64、Rust 1.95.0 的 46 项响应集成测试通过。日志见 `target/tmp/test-response-header-contains/json-error-offset-*.log`。

Query Builder 和 Eloquent Builder 开放 select_expression，沿用固定 Laravel 的表达式括号与方言别名引用，Rust 接受带独立绑定的 Expression。select_sub 复用同一实现。Windows x64、Rust 1.95.0 的默认 database_query 和 eloquent_scopes 套件报告 29 项和 2 项通过。新行为在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 Query 和 Eloquent 定向用例，验证查询与模型读取、已有投影、别名、绑定顺序和全局作用域。三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/select-expression-*.log`。[固定 Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Query Builder 的 merge_wheres 接收另一个查询并按原顺序追加 WHERE 条件和绑定。固定 Laravel 的 mergeWheres 保留原条件顺序与连接符。SQLite、PostgreSQL 18.7、MySQL 8.4.13 定向测试核对 AND／OR 的执行结果、双方的绑定覆盖、合并后追加的绑定及来源查询的投影绑定隔离。Windows x64、Rust 1.95.0 的默认 database_query 与 query_bindings 套件报告 30 项和 2 项通过，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/merge-wheres-*.log`。[固定 Laravel Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

Eloquent Builder 开放日期、时间、日、月、年的 AND／OR 条件，委托已有 Query 条件，使全局作用域约束所有分支。PostgreSQL 首轮执行发现 TIME 参数缺少类型化绑定，新增解析和绑定后复验通过。测试夹具独立建表，避免日期列影响既有作用域用例。Windows x64、Rust 1.95.0 的默认查询和模型套件报告 30 项及 3 项通过，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 都通过日期条件及全局作用域专项。三语文档检查通过。日志见 `target/tmp/test-response-header-contains/eloquent-date-parts-*.log`。

PostgreSQL 18.7 的 TIME 参数增加独立连接层回归。Windows x64、Rust 1.95.0 上，原生及模拟预处理都验证午夜、六位小数秒、NULL、无效时间拒绝和失败后的连接可用性。同次也通过既有 TIMESTAMP 双模式回归。日志见 `target/tmp/test-response-header-contains/postgres-time-prepare-modes.log`。

Query Builder 和 Eloquent Builder 开放 timeout，可按秒为以 SELECT 开头的 MySQL 只读查询设置服务端时限。传入 None 恢复默认值。与固定 Laravel 一致，提示跟随查询副本并写在首个 SELECT 后。Rust 拒绝零值及超出毫秒表示范围的输入，其他方言不生成该提示。MySQL 8.4.13 实测服务端以 3024 中止超时查询，单连接池随后的查询通过。Windows x64、Rust 1.95.0 的默认查询及模型套件报告 32 项和 3 项通过，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/query-timeout-*.log`。[MySQL 8.4 优化器提示](https://dev.mysql.com/doc/refman/8.4/en/optimizer-hints.html)

MySQL 查询超时扩展到 exists 和委托它的不存在断言。固定 Laravel 的存在性编译先生成内部 SELECT，OpenRust 将提示放到最终外层 SELECT，遵循 MySQL 对首个 SELECT 的要求。MySQL 8.4.13 在同一测试中对普通查询和 exists 都返回 3024，随后单连接池的查询成功。日志见 `target/tmp/test-response-header-contains/query-timeout-exists-mysql.log`。[MySQL 8.4 优化器提示](https://dev.mysql.com/doc/refman/8.4/en/optimizer-hints.html)

MySQL 的 UNION 查询将超时提示放在带括号的首个 SELECT 后。MySQL 8.4.13 实测第一分支立即返回、第二分支超时时，服务端中止整条 UNION ALL 并返回 3024。普通 SELECT 和 exists 的超时回归及单连接池后续查询同时通过，三语文档内容检查通过。日志见 `target/tmp/test-response-header-contains/query-timeout-union-mysql.log`。

MySQL 分页的分组和 UNION 总数查询将超时提示应用到外层 SELECT。初次夹具用投影表达式触发延迟，部分查询未超时。改用参与筛选的延迟条件，并在取页用例显式传入总数以单独验证取页。MySQL 8.4.13 实测分组总数、UNION 总数及取页均返回 3024，普通 SELECT、exists、UNION ALL 和同一连接池后续查询回归通过。日志见 `target/tmp/test-response-header-contains/query-timeout-pagination-mysql.log`。

MySQL 8.4.13 补验游标和事务内的只读查询超时，两条执行路径均返回服务端错误码 3024。超时后的同一事务仍能插入并读取数据，显式回滚移除了该插入，单连接池随后仍可查询。首轮夹具误用了回滚方法名，改用 roll_back(None) 后通过。日志见 `target/tmp/test-response-header-contains/query-timeout-cursor-transaction-mysql.log`。

Eloquent Builder 开放列间比较、NULL、IN 和 BETWEEN 条件以及对应的 OR 与否定入口，复用 Query 条件。固定 Laravel 通过 Eloquent Builder 的动态转发提供这些方法。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测组合条件、空 NOT IN 及全局作用域约束 OR 分支。Windows x64、Rust 1.95.0 的默认模型测试共通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-comparison-*.log`。

Eloquent Builder 开放 JSON 包含、键存在、长度和重叠条件，包含对应的 OR 与否定入口。方法委托已有 Query 条件，模型全局作用域覆盖全部分支。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的定向模型查询均通过。重叠条件在 MySQL 执行，在 SQLite 和 PostgreSQL 返回既有的不支持错误。Windows x64、Rust 1.95.0 的默认模型套件通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-json-*.log`。

Eloquent Builder 开放 where_like、or_where_like、where_not_like 和 or_where_not_like，转发大小写选项并复用各方言的 Query 条件。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 定向查询验证大小写匹配、否定及全局作用域对 OR 分支的约束。Windows x64、Rust 1.95.0 的默认模型套件通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-like-*.log`。

Eloquent Builder 开放以列为上下界的 BETWEEN 条件及整数 IN 条件，同时提供 OR 和否定入口。方法沿用 Query Builder 的类型化条件。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的定向模型测试验证列边界、否定比较、空整数 NOT IN 和全局作用域对 OR 分支的约束。Windows x64、Rust 1.95.0 的默认模型套件通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-column-ranges-*.log`。

Eloquent Builder 开放 where_row_values 和 or_where_row_values，与 Query Builder 共用列数和运算符校验。校验在修改条件前执行，失败后调用者可继续使用已有查询。SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 的模型用例验证实际多列比较、两种参数错误、原条件保留及全局作用域约束 OR 分支。Windows x64、Rust 1.95.0 的默认 Query 和 Eloquent 套件报告 32 项和 3 项通过。日志见 `target/tmp/test-response-header-contains/eloquent-row-values-*.log`。

Eloquent Builder 开放 where_any、where_all、where_none 和三个 OR 变体，复用 Query Builder 的分组规则。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的定向模型测试覆盖组合匹配、否定匹配、全局作用域对 OR 分支的约束。Windows x64、Rust 1.95.0 的默认模型套件 3 项通过。日志见 `target/tmp/test-response-header-contains/eloquent-group-predicates-*.log`。

Eloquent Builder 开放 where_null_safe_equals、or_where_null_safe_equals 和显式操作数入口，沿用 Query Builder 的方言编译。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的模型测试验证双 NULL 匹配、NULL 与非空值不匹配、显式表达式及全局作用域对 OR 分支的约束。Windows x64、Rust 1.95.0 的默认模型套件通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-null-safe-*.log`。

Eloquent Builder 开放 where_value_between、where_value_not_between 及对应的 OR 入口，复用固定 Laravel whereValueBetween 对应的 Query 条件。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 实测绑定值、带参数的表达式、列边界、正反比较及全局作用域对 OR 分支的约束。Windows x64、Rust 1.95.0 的默认模型套件通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-value-ranges-*.log`。

Eloquent Builder 开放 or_where_nested，对应固定 Laravel 的闭包式 orWhere，复用 Query 条件分组。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证组合 OR 与 OR NOT，并确认括号内的条件及全局作用域都正确生效。Windows x64、Rust 1.95.0 的默认模型套件通过 3 项。日志见 `target/tmp/test-response-header-contains/eloquent-nested-or-*.log`。

Eloquent Builder 开放 `where_raw` 和 `or_where_raw`，与固定 Laravel 的 Eloquent 转发入口对应，复用 Query 的 SQL 条件及参数绑定。旧版同名方法位于 Query Builder，沿用当前 Query 的接口和实现。Windows x64、Rust 1.95.0 在 `32f58cabfd87be8c5996655da9c3e2dab4d669bb` 加本批改动的隔离快照上通过 SQLite 模型套件 3 项，PostgreSQL 18.7 和 MySQL 8.4.13 各通过作用域专项 1 项，覆盖多参数顺序、无匹配及全局作用域约束。首次构建触发 32 GB 停线并由守卫清理项目构建产物，最终验收在关闭测试调试信息后通过。日志见 `target/tmp/eloquent-raw/`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L1199) [固定 Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L2192)

Eloquent Builder 开放 `where_exists`、`or_where_exists`、`where_not_exists`、`or_where_not_exists`、`where_exists_with` 和 `add_where_exists_query`。旧版 Query 已有存在条件，当前实现复用 Query 的连接核对、子查询编译和绑定，关系存在条件也使用同一入口。Rust 接收 Query Builder 或配置闭包，模型子查询可先用 `to_base()` 转换。Windows x64、Rust 1.95.0 的隔离快照通过 SQLite 模型套件 3 项，以及 PostgreSQL 18.7 和 MySQL 8.4.13 的作用域专项各 1 项。实测覆盖相关子查询、绑定、否定和全局作用域对 OR 分支的约束。日志见 `target/tmp/eloquent-raw/exists-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L2032)

Eloquent Builder 开放 `where_in_sub`、`where_not_in_sub`、两个 OR 变体和 `where_in_sub_with`。Rust 沿用 Query 对列表和子查询的独立入口，模型与基础查询共用现有的子查询编译和绑定。Windows x64、Rust 1.95.0 的隔离快照上，默认 Query 和 Eloquent 套件分别报告通过 32 项和 3 项，实际 PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型作用域专项 1 项，覆盖正反匹配、闭包子查询和 OR 分支的全局作用域。日志见 `target/tmp/eloquent-raw/in-sub-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L1372)

Eloquent Builder 开放 `where_sub`、`or_where_sub`、`where_sub_with`、`where_sub_value` 和 `where_sub_value_with`，对应固定 Laravel 在比较两侧接受标量子查询的分支。旧版未发现同名入口，模型查询与基础查询共用当前 SQL 编译与参数绑定。Windows x64、Rust 1.95.0 的隔离快照上，默认 Query 和 Eloquent 套件分别报告通过 32 项和 3 项，实际 PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型作用域专项 1 项。覆盖比较两侧、表达式绑定、空子查询等于 NULL、无效 NULL 运算符报错后保留外层条件，以及全局作用域约束。SQL Server 覆盖 SQL 编译和绑定顺序，实库仍待验。日志见 `target/tmp/eloquent-raw/scalar-sub-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L895)

Eloquent Builder 开放 `select_raw` 和 `select_sub`，复用 Query 的投影和参数绑定。旧版 Query Factory 的 `select_raw` 与现有 Query 入口职责相同。Windows x64、Rust 1.95.0 的隔离快照通过 SQLite 模型套件 3 项，PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型作用域专项 1 项。实测覆盖相关子查询、多个投影与过滤条件的绑定顺序、别名属性及 `select` 替换投影。日志见 `target/tmp/eloquent-raw/projection-*.log`。相邻 `addSelect` 仍需对齐基础查询的重复列处理及具名子查询缺省投影，并补齐模型入口。[固定 Query Builder 投影](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L309) [固定 addSelect](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L441)

Query 和 Eloquent Builder 补齐上一批登记的 `addSelect` 行为。`add_select` 保持追加顺序，跳过完全相同的列标识符，原始表达式各自保留绑定。具名子查询使用 `add_select_sub`，首次投影包含来源的全部列，已有投影则继续追加。旧版未发现同名入口，子查询继续复用当前连接核对、编译和绑定。Windows x64、Rust 1.95.0 的隔离快照上，默认 Query、Eloquent 关系与作用域套件分别报告 32、6、3 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型作用域专项 1 项，实测隐式与显式投影及重复列处理。日志见 `target/tmp/eloquent-raw/add-select-*.log`。[固定 addSelect](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L441)

Eloquent Builder 开放按列或 SQL 表达式分组，以及比较、范围、空值、嵌套和原始 SQL 的 HAVING 入口。旧版 Query 的 `having_eq` 已由当前比较入口覆盖，模型层沿用现有 Query 的编译和参数绑定。Windows x64、Rust 1.95.0 的默认 Query 与 Eloquent 作用域套件分别报告 32 和 3 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型作用域专项 1 项，实测验证嵌套范围条件、带参数的 GROUP BY 与 HAVING，以及与全局作用域的组合。日志见 `target/tmp/eloquent-raw/group-having-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L2778)

Query 和 Eloquent Builder 开放 `order_by_sub`，复用子查询连接核对和编译，排序方向接受大小写形式的 `asc` 和 `desc`。Eloquent 同时开放 `order_by_desc`、`order_by_raw`、`reorder_desc` 和 `in_random_order`。旧版 Query 的列排序由现有入口覆盖。Windows x64、Rust 1.95.0 的默认 Query 与 Eloquent 作用域套件分别报告 32 和 3 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型作用域专项 1 项，实测相关子查询排序、无效方向、随机排序后的结果集合，以及重排移除旧排序参数并保留过滤绑定。日志见 `target/tmp/eloquent-raw/order-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3042)

Eloquent Builder 开放内连接、左右连接与交叉连接，以及具名子查询和适用的闭包及值比较入口。Query Builder 补齐 `right_join_with`，右连接列比较和值比较共用该实现。旧版 Query 的列联接由当前实现覆盖。Windows x64、Rust 1.95.0 的默认 Query 与 Eloquent 作用域套件分别报告 32 和 3 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项，实测外连接保留未匹配行，以及子查询、ON 条件和模型过滤的绑定顺序。模型层的 LATERAL 与 MySQL STRAIGHT_JOIN 入口仍待验收。日志见 `target/tmp/eloquent-raw/join-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L612)

Eloquent Builder 补齐 `join_lateral`、`left_join_lateral`、`straight_join`、`straight_join_where`、`straight_join_with` 和 `straight_join_sub`。旧版未发现对应模型入口，本批沿用 Query 的连接校验与方言编译。Windows x64、Rust 1.95.0 的 SQLite 模型套件通过 3 项，覆盖不支持的方言结果。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项，实测相关 LATERAL 内连接和左连接，MySQL 同时执行全部四种 STRAIGHT_JOIN 入口。SQL Server 的 APPLY 和 MariaDB 的模型层行为仍待实库复验。日志见 `target/tmp/eloquent-raw/lateral-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L687)

将上述模型方言联表用例提取为独立的 `model_dialect_join_variants`，使用各数据库均可安装的整数表。Windows x64、Rust 1.95.0 的 SQLite 模型套件通过 4 项，Docker Desktop 的 PostgreSQL 18.7、MySQL 8.4.13、MariaDB 11.4.14 和 SQL Server 2022 CU28（16.0.4325.4）各通过该专项。MariaDB 执行四种 STRAIGHT_JOIN 并验证拒绝 LATERAL。SQL Server 经自签测试 CA 校验的 TLS 连接，以 CROSS APPLY 和 OUTER APPLY 执行相关子查询，并另通过基础查询的标量子查询 NULL 安全比较实库用例。MariaDB 与 SQL Server 使用 Linux x86_64 隔离实例，容器验后已回收。镜像摘要与实测日志见 `target/tmp/eloquent-raw/` 下的 `*-pull.log`、`dialect-joins-*.log` 和 `scalar-sub-sqlsrv.log`。[微软 SQL Server 容器指南](https://learn.microsoft.com/sql/linux/quickstart-install-connect-docker)

Eloquent Builder 开放 `skip`、`take`、`for_page`、`for_page_before_id`、`for_page_after_id` 和 `group_limit`。旧版的 `limit` 和 `offset` 由已有实现覆盖，新增入口复用 Query 的偏移、主键边界、排序与分区限制。Windows x64、Rust 1.95.0 的默认模型和 Query 对齐套件各通过 4 项，Query 套件有 1 项独立 PostgreSQL 参数编码用例按既有标记跳过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型分页专项 1 项，验证页码、边界排序替换、空边界、分区限制及全局作用域。日志见 `target/tmp/eloquent-raw/model-page-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3273)

Eloquent Builder 开放 `union`、`union_all` 和 `union_with`，Query Builder 补齐闭包式 `union_with`。已有联合查询编译复用旧版同类入口的职责。模型分支使用 `to_base()` 应用自己的全局作用域，闭包分支在当前连接上构造基础查询。Windows x64、Rust 1.95.0 的默认 Query 与 Eloquent 套件分别报告 32 和 4 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项，实测两侧模型作用域、去重、保留重复行和联合结果分页。日志见 `target/tmp/eloquent-raw/model-union-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3117)

Eloquent Builder 开放 `lock` 和 `shared_lock`，独占、共享及调用方提供的 SQL 锁子句复用 Query 的写连接路由与方言编译。旧版的 `lock_for_update` 已有现行对应入口。Windows x64、Rust 1.95.0 的 SQLite 模型套件通过 4 项，PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项，覆盖共享锁 SQL、事务内的共享和显式锁读取，以及全局作用域过滤。本批覆盖真实事务读取，锁竞争有独立 Query 验收。日志见 `target/tmp/eloquent-raw/model-lock-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3406)

Eloquent Builder 开放 `before_query`，对应固定 Laravel 的底层查询回调转发。旧版 Query 以可变借用传入查询，当前入口沿用 Query 的所有权链式接口，由回调返回构造器。Windows x64、Rust 1.95.0 的 SQLite 模型套件通过 4 项，PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项，验证查询前回调按注册顺序修改底层查询、模型全局作用域仍生效、结果水合后执行模型回调，以及查询前回调报错时事务仍可读取。日志见 `target/tmp/eloquent-raw/model-before-*.log`。[固定 Query Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L3461)

Eloquent Builder 开放 `from`、`from_sub` 和 `from_raw`，复用 Query 的来源编译和参数绑定。旧版未找到可复用的 Query 派生表入口。表和派生表别名参与模型列限定，原始 SQL 来源沿用模型表名作为限定名。首轮 SQLite 验收发现更换来源后旧绑定按固定 Laravel 行为保留，回归据此核对保留的参数和新来源的限定名。Windows x64、Rust 1.95.0 的默认关系、作用域与 Query 对齐套件分别报告 6、4、4 项通过，Query 套件的 1 项 PostgreSQL 参数编码测试按既有标记跳过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项。日志见 `target/tmp/eloquent-raw/model-from-*.log`。[固定 Query Builder 来源入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L376)

Eloquent Builder 的 `qualify_column` 和 `qualify_columns` 在设置查询别名后改写原模型表的列前缀，保留其他表的列限定。旧版未找到对应的 Builder 入口。Windows x64、Rust 1.95.0 的默认关系和作用域套件分别报告 6、4 项通过。PostgreSQL 18.7 与 MySQL 8.4.13 各通过模型专项 1 项，实测通过改写后的列名读取模型，并核对非同名表与近似表名。日志见 `target/tmp/eloquent-raw/model-alias-*.log`。[固定 Eloquent Builder 列限定入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L2209)

Eloquent Builder 从当前 Query 来源取得表限定名。`from_query` 继承初始来源别名，`set_query` 换源后使用新的限定名。行为对应固定 Laravel 从当前底层查询取别名的契约，旧版未找到对应的 `set_query` 入口。Windows x64、Rust 1.95.0 的默认关系与作用域套件分别报告 6、4 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项，验证初始别名、替换别名、主键列表及全局作用域。日志见 `target/tmp/eloquent-raw/model-source-replace-*.log`。[固定 Eloquent Builder](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Builder.php#L2248)

Eloquent Builder 开放 `where_binary`、`or_where_binary`、`where_not_binary` 和 `or_where_not_binary`，复用 Query 的二进制比较、绑定和方言检查。旧版未找到对应入口。Windows x64、Rust 1.95.0 的 SQLite 模型套件通过 4 项，PostgreSQL 18.7 和 MySQL 8.4.13 各通过模型专项 1 项。MySQL 实测区分大小写、否定条件及全局作用域对 OR 分支的约束。SQLite 与 PostgreSQL 返回预期的方言错误。MariaDB 的模型入口仍待实库复验。日志见 `target/tmp/eloquent-raw/model-binary-*.log`。[固定 Query Builder 二进制谓词](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php#L1322)

MariaDB 11.4.14 的模型条件专项实测通过，覆盖二进制等值、否定及全局作用域约束。首轮验收执行至 JSON 重叠断言时发现测试误判 MariaDB 的支持范围，已将 MariaDB 纳入成功分支。MariaDB 从 10.9 起提供 `JSON_OVERLAPS`，此次实测版本为 11.4.14。Windows x64、Rust 1.95.0 的 SQLite 模型套件 4 项通过，MariaDB 用例 1 项通过。Linux x86_64 隔离实例已回收。日志见 `target/tmp/eloquent-raw/model-binary-mariadb*.log`。[MariaDB JSON_OVERLAPS 文档](https://mariadb.com/docs/server/reference/sql-functions/special-functions/json-functions/json_overlaps)

TestResponse 的 `assert_redirect_contains` 接受单个字符串或候选列表，沿用响应头断言的任一匹配规则。固定 Laravel 通过 `Str::contains` 接收可迭代候选，旧版未找到对应实现。真实 HTTP 用例覆盖混合候选、空列表、全不匹配及大小写差异。Windows x64、Rust 1.95.0 的三个响应集成套件共通过 46 项，三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/redirect-contains.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L226)

TestResponse 的 `assert_session_has_all_where` 对应固定 Laravel `assertSessionHasAll` 的闭包分支。Rust 入口接收按顺序排列的字段和借用谓词，普通值比较继续使用 `assert_session_has_all`。旧版未找到对应批量入口。真实 HTTP 会话用例覆盖捕获外部值、多个谓词、缺失字段及后续谓词失败。Windows x64、Rust 1.95.0 的三个响应集成套件共通过 46 项，三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/session-bulk-predicates.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1615)

TestResponse 的 `assert_session_has_all_with` 使用 `SessionExpectation` 表达同批字段存在、值比较和谓词条件。固定 Laravel 先检查存在与谓词条件，再比较收集的值，Rust 混合入口沿用这一执行顺序和现有单项断言。真实 HTTP 会话用例验证了混合条件、缺失字段与空值比较，以及值比较失败前谓词已执行。Windows x64、Rust 1.95.0 的三个响应集成套件共通过 46 项，三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/session-mixed-expectations.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1614)

TestResponse 的 `assert_session_has_inputs_with` 复用 `SessionExpectation` 批量检查闪存输入。旧版未找到对应入口。固定 Laravel 的闪存输入批量断言按传入顺序执行，空值比较走存在检查。真实 HTTP 用例覆盖混合条件、缺失与显式空值传入谓词，以及失败时跳过后续谓词。Windows x64、Rust 1.95.0 的三个响应集成套件共通过 46 项，三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/session-mixed-input.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1644)

TestResponse 的 `assert_view_has_all_with` 使用 `ViewExpectation` 在同一批次混用字段存在、值比较和闭包谓词，按固定 Laravel `assertViewHasAll` 的传入顺序检查。旧版未找到对应入口，本批复用现有视图取值与诊断。实际 HTTP 消费者覆盖混合条件、缺失与空值，以及失败时跳过后续谓词。Windows x64、Rust 1.95.0 的三个响应集成套件共通过 46 项，逐文件格式及三语文档内容检查通过。首次测试构建触及磁盘停线，关闭调试符号后重跑通过。日志见 `target/tmp/eloquent-raw/view-mixed-expectations.log`。[固定 TestResponse](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

TestResponse 新增 `assert_view_missing_any`，对应固定 Laravel `assertViewMissing` 向 `Arr::has` 传入列表的分支。复用视图路径解析，至少一项缺失时通过，空列表在视图响应上通过，显式空值计为字段存在。旧版未找到对应入口。Windows x64、Rust 1.95.0 的三个响应集成套件通过 46 项，涵盖真实视图和非视图响应，逐文件格式及三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/view-missing-any.log`。[固定 TestResponse](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php) [固定 Arr](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Collections/Arr.php)

TestResponse 补齐 `assertViewHas` 的单模型分支。应用以 `ViewValue::from_model` 将模型序列化属性和身份绑定到原生只读视图快照，`assert_view_has_model` 与模型快照的普通断言均复用 `Model::is` 的主键、表和连接比较。旧版未找到对应入口。Windows x64、Rust 1.95.0 的三个响应套件共 46 项通过。真实 HTTP 核对模板属性读取、同一身份的属性变更、主键值及类型、表与连接差异，以及同形 JSON 无法满足模型断言。集合身份分支待续。首轮连接负例夹具的路径借用跨过可变 HTTP 请求，改用自有路径后重跑通过。日志见 `target/tmp/eloquent-raw/view-model-identity-final.log`。[固定 TestResponse](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php) [固定 Model](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php)

TestResponse 补齐 `assertViewHas` 的 Eloquent 集合分支。集合快照保留集合键和模型身份，模板按原顺序执行 `@foreach` 和 `@each`，断言按键比较模型身份并检查集合大小。旧版未找到对应入口。Windows x64、Rust 1.95.0 的三个响应套件共 46 项通过，覆盖集合变更顺序、键缺失、身份不匹配、空集合与普通数组，以及连续键和具名键的 JSON 表示。三语内容检查通过。额外的 `view_finder` 套件首轮 3 项通过，`/fonts` 用例返回 500，恢复本批修改前的源码复跑得到相同错误。日志见 `target/tmp/eloquent-raw/view-model-collection-final.log` 和 `view-model-collection-baseline.log`。[固定 TestResponse](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php)

在隔离的视图夹具中接入异常报告器，确认 `/fonts` 的首个异常来自缺少 `app.locale`。为两个应用实例明确提供 `app.locale` 和 `app.fallback_locale` 后，Windows x64、Rust 1.95.0 的 `view_finder` 全部 4 项通过。同一真实 HTTP 用例覆盖无字体清单、并发应用的生产和热更新字体清单，以及 Blade 布局和 composer 隔离。诊断与复跑日志见 `target/tmp/eloquent-raw/view-fonts-diagnostic.log` 和 `view-fonts-locale.log`。

TestResponse 的 `assert_view_has_all` 按固定 Laravel `assertViewHas` 和 `assertViewHasAll` 的互相委托规则，递归检查作为选择器传入的列表或绑定对象。Windows x64、Rust 1.95.0 的三组实际 HTTP 响应测试共 46 项通过，覆盖嵌套选择器、具名预期、空列表、缺失字段及错误预期。三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/view-nested-bindings.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L1343)

TestResponse 的 Cookie 过期解析在非正数 Max-Age 与已过期的显式 Expires 同时存在时保留 Expires，匹配 Symfony 7.4.0 的删除 Cookie 行为。继续按响应创建时间解释单独的 Max-Age。固定 Symfony 源码和 PHP 8.5.12 的三组对照通过，覆盖删除 Cookie、覆盖未来 Expires 及正数 Max-Age 续期。Windows x64、Rust 1.95.0 的三组响应集成测试共 46 项通过，三语文档内容检查通过。日志见 `target/tmp/eloquent-raw/cookie-explicit-expiry.log` 和 `cookie-explicit-expiry-oracle/result.log`。[固定 Symfony Cookie](https://github.com/symfony/http-foundation/blob/v7.4.0/Cookie.php#L34)

TestResponse 的三个具名响应头断言接受 Symfony HeaderBag 的下划线与连字符别名。Rust 先按原名称查询，以支持响应中同时出现两种写法时逐个断言，并通过 `headers()` 提供原始字段。Windows x64、Rust 1.95.0 的三个响应集成目标共 46 项通过，覆盖双向别名、首个同名值、缺失断言和同形字段并存。旧版未找到对应 TestResponse 入口。三语内容检查通过。日志见 `target/tmp/eloquent-raw/header-name-alias.log`。[固定 Symfony HeaderBag](https://github.com/symfony/http-foundation/blob/v7.4.0/HeaderBag.php#L63)

TestResponse 的 `assert_json_missing_path` 直接按段匹配展开后的键，消除每次通配断言的正则编译。保留固定 Laravel 的匹配边界，完整星号段匹配任意非空字段名，局部星号按字面匹配，并保留末尾单个换行符的等价处理。Windows x64、Rust 1.95.0 的三个响应集成目标共 46 项通过，真实 HTTP 增加字段后缀、段中换行和局部星号反例。旧版未找到对应入口。日志见 `target/tmp/eloquent-raw/json-path-segment-match.log`。[固定 AssertableJsonString](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/AssertableJsonString.php#L224)

Query Builder 与 Eloquent Builder 开放 `dynamic_where`。按固定 Laravel 的 `And`／`Or` 分词和等值条件顺序生成查询，复用现有列命名、绑定及空值比较。公开 Rust 入口要求 `where` 前缀，缺少方法名或参数时返回错误，保留已有的模型查询条件，多余参数按上游行为忽略。旧版未找到对应入口。Windows x64、Rust 1.95.0 的 Query 和 Eloquent 套件分别报告 33 和 4 项通过。SQLite 实测 OR 优先级、绑定顺序、空值及模型全局作用域，三语内容检查通过。日志见 `target/tmp/eloquent-raw/dynamic-where.log`。[固定 Query Builder](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

以上动态 WHERE 模型用例在 Windows x64 上另连接两个独立容器进行复验。PostgreSQL 18.7 和 MySQL 8.4.13 各通过 `model_predicates_respect_global_scopes` 1 项，实测缺少参数时报错且不改变查询、后续动态条件的 OR 分支受全局作用域约束，以及空值按 `IS NULL` 处理。验收后容器及其匿名卷均已回收。版本与测试日志见 `target/tmp/eloquent-raw/dynamic-where-{postgres,mysql}*.log`。

Query Builder 的 `fetch_using` 对应固定 Laravel 获取行时改变结果表示的入口。Rust 采用返回 `DatabaseResult` 的类型化行转换函数，调用方完成查询构造后，可经 `get`、`first`、`sole` 或 `cursor` 读取应用类型。复用现有取数、查询回调和事务游标；PDO 模式常量属于 PHP 运行时。旧版未找到对应入口。Windows x64、Rust 1.95.0 的数据库查询套件 34 项通过，SQLite 专项覆盖缓冲与流式结果、基数检查、转换错误，以及继续读取游标至结束后正常回滚。首轮夹具在耗尽游标前主动释放，触发已有事务中断机制。三语内容检查通过，日志见 `target/tmp/eloquent-raw/mapped-query.log`。[固定 Query Builder](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

类型化取数用例可用 `FETCH_USING_TEST_URL` 指定隔离数据库，默认使用 SQLite 内存库。Windows x64、Rust 1.95.0 默认 Query 套件复跑 34 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 在独占容器中各通过该专项。两库覆盖缓冲结果、单行基数、事务游标逐行转换、转换失败及游标耗尽后的回滚。容器和匿名卷已回收。日志见 `target/tmp/eloquent-raw/mapped-query-{driver-test,postgres,mysql}*.log`。

同一 Windows x64 测试制品经 TLS 连接独占 SQL Server 2022 CU28（16.0.4325.4），使用夹具 CA 校验服务端证书。类型化取数专项 1 项通过，覆盖缓冲读取、单行基数、事务游标逐行转换及转换错误传播，游标耗尽后正常回滚。隔离容器已回收。日志见 `target/tmp/eloquent-raw/mapped-query-sqlsrv/`。

基础列值条件的 `<=> NULL` 按固定 Laravel Query Builder 的空值分支生成 `IS NULL`，无需绑定参数。用 Windows x64、Rust 1.95.0 运行 Query Builder 套件，34 项通过。SQLite 实测 SQL 文本、空绑定及结果计数。日志见 `target/tmp/eloquent-raw/where-null-safe.log`。[固定 Query Builder](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Query/Builder.php)

补充 `NULL_SAFE_WHERE_TEST_URL` 专项，在 Windows x64、Rust 1.95.0 上核对 `<=> NULL` 前后的绑定顺序。默认 Query Builder 套件 35 项通过，PostgreSQL 18.7、MySQL 8.4.13 和 SQL Server 2022 CU28（16.0.4325.4）各通过专项。同一用例核对 `IS NULL`、前后两个绑定的顺序和唯一匹配行。SQL Server 使用 TLS 并校验夹具 CA。隔离容器已回收。日志见 `target/tmp/eloquent-raw/null-safe-where-*`。

Validation 的 `json` 规则接受语法有效但超出有限浮点数范围的数字，如 `1e400`。复用 serde_json 验证语法，再以替换数字记号后的文档复核字符串及容器深度。固定 Laravel 调用的 PHP 8.5.12 `json_validate` 对照 7 项一致，覆盖畸形数字及有效和无效的 Unicode 代理对。Windows x64、Rust 1.95.0 的标量套件 24 项通过，含既有 127 层通过、128 层拒绝边界。日志见 `target/tmp/eloquent-raw/validation-json-syntax*.log`。[固定 Laravel JSON 规则](https://raw.githubusercontent.com/laravel/framework/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Validation/Concerns/ValidatesAttributes.php)

从实际 HTTP 表单请求复验 `json` 规则。合法的超范围数字以原始字符串进入已验证输入，非法数字和孤立的 Unicode 代理值返回 422 及字段错误。普通数字和超范围数字均在 127 层通过、128 层拒绝。首轮多组 HTTP 夹具缺少语言配置，为相关测试应用明确配置英语和回退语言后，Windows x64、Rust 1.95.0 的 HTTP 套件 25 项通过。依赖 MySQL 环境变量的分支本轮未连接数据库。日志见 `target/tmp/eloquent-raw/validation-json-syntax-http-clean.log`。

使用独占 MySQL 8.4.13 实例和 `REQUIRE_MYSQL=1` 复跑 Windows x64 Validation HTTP 套件。首轮数据库夹具缺少语言配置，补齐英语和回退语言后 25 项通过，包含真实 HTTP 下的数据库写连接验证及 JSON 数字语法回归。隔离容器和匿名卷已回收。日志见 `target/tmp/eloquent-raw/validation-http-retest-mysql*.log`。

显式日期格式 `!` 按 PHP 8.5.12 清除已读入的命名时区并恢复调用方时区，数字偏移和缩写继续生效。格式中的时区解析优先匹配缩写，UTC 按命名时区处理。首轮回归发现 EST 也存在于时区库，按固定扫描器的优先级修正后通过。Windows x64、Rust 1.95.0 的日期构造、格式匹配和 Validation 标量套件共 38 项通过。PHP 对照和回归日志见 `target/tmp/eloquent-raw/date-format-zone-reset*.log`。[固定 PHP 日期格式扫描器](https://raw.githubusercontent.com/php/php-src/php-8.5.12/ext/date/lib/parse_date.re)

经 HTTP 测试应用复验时区重置，公开 `Request::date` 和 Request 门面得到一致的日期及偏移。指定 Asia/Tokyo 时，`!` 将输入的 America/New_York 和 UTC 重置为 Asia/Tokyo，保留 EST 和数字偏移。用 `|` 的对照保留命名时区。Windows x64、Rust 1.95.0 的日期构造、日期解析及请求日期套件共 20 项通过。日志见 `target/tmp/eloquent-raw/date-format-zone-reset-http.log`。

显式日期格式中的数字时区偏移按 PHP 8.5.12 扫描到的字符宽度解释，覆盖紧凑数字、小时和分钟分隔、秒级偏移及不支持的长度。PHP 对照 9 组，Windows x64、Rust 1.95.0 的日期构造、格式匹配、请求日期和 Validation 标量套件共 43 项通过。日志见 `target/tmp/eloquent-raw/date-format-offset-width*.log`。[固定 PHP 时区偏移扫描器](https://raw.githubusercontent.com/php/php-src/php-8.5.12/ext/date/lib/parse_date.re)

固定 Laravel 的 `TestResponse` 数组下标按响应类型读取视图数据或 JSON 顶层值。PHP 8.5.12 已执行固定源码的方法体，覆盖字面点号、空键、前导零、数字键、空值及布尔假值。存在性使用 `isset` 语义，空值的下标读取仍得到空值。赋值及删除均抛出 `LogicException`。OpenRust 现有 `view_data`、JSON 路径和解码方法分别覆盖部分行为，统一的只读下标入口仍待实现和真实 HTTP 验收。对照脚本及日志见 `target/tmp/test-response-parity/response-offset.php` 和 `response-offset.log`。[固定 TestResponse](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Testing/TestResponse.php#L2031)

OpenRust 已提供 `offset_get` 和 `offset_exists`。只读 Rust 返回值保留视图与 JSON 值的原生类型，并按字节处理 JSON 字符串的数字下标。Windows x64、Rust 1.95.0 的低优化构建通过响应元数据套件 10 项。HTTP 用例覆盖字面点号、空值、负下标、UTF-8 字节及无效 JSON。首轮夹具缺少视图模板，补齐后复验通过。三语内容检查通过。日志见 `target/tmp/test-response-offset/verify-retry.log`。
