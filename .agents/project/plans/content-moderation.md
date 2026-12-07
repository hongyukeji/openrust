# 内容安全与内容审核开发计划

记录日期：2026-11-25。状态：**用户已确认四家供应商及建议方案，等待用户安排其他 agent 实施；本轮不开始编码**。

用户要求将本轮需求、两轮联网调研和建议完整落盘，用户随后确认国内两家、海外两家，其他按建议执行，并保留由用户安排其他 agent 开发的约定。本文件记录已确认方向与接续要求，工程细节按下文落实；不因计划提交而创建包、修改默认应用、调用付费服务或标记实现完成。接手者先阅读[项目指引](../README.md)、[规范](../conventions.md)、[固定 Laravel 基线](laravel-rebuild-baseline.md)及最新工作区。

## 1. 用户需求与本轮交付边界

### 已明确的需求

1. 内容安全能力需要覆盖**文本内容、图片文件、视频文件**，不能只有敏感词或文本过滤。
2. 先联网调研 GitHub 热门项目、Laravel 生态与成熟实现，优先借鉴或复用有源码、测试和实际应用依据的设计；Star 数仅用于发现候选。
3. 尽量沿用 Laravel 的命名、结构和使用习惯，同时遵守项目 Rust 原生命名规范，避免重复造轮子和过度设计。
4. 当前先形成完整开发计划，待方案讨论完成后由用户安排其他 agent 实施；本轮不开发业务代码。

### 用户后续确认与最终范围（2026-11-25）

- 用户先明确阿里云和腾讯云都接入，随后要求“海外也接入两家，这样国内和海外都有的选。其余的按照你的建议”。据此采用此前列出的 Sightengine 与 Hive，**必接范围为阿里云、腾讯云、Sightengine、Hive 四家**；Hive 不再只是备选，海外不再是至少一家或名称待定。
- 用户再次明确要求支持自定义驱动：这与四家内置驱动同为必交付能力，不是可选后续；外部实现不需要修改或fork框架／包源码。
- 四家均通过统一具名驱动入口提供文本、图片和异步视频审核，各自协议与能力分别验收。国内／海外各有两种可选实现，不默认同时向四家发送内容，不自动根据 IP 切换供应商。
- 采用此前建议：独立可选内容审核包、强类型异步能力契约、Manager／Provider／自定义驱动、复用 HTTP Client／Queue／Storage／Scheduler、分离检测与发布决策，默认未完成／失败保持待审核，Review 交人工。
- 海外账号、目标地区可调用性、所需语言／类别／音轨／OCR及付费条件仍需实际核对；这些是执行与验收条件，不再是是否实现四家驱动的选型问题。Hive 的合同／项目开通限制单列，不允许无声省略或自行换成第三家。
- 本轮仅更新已确认计划；仍由用户后续安排其他 agent 实施，不将“按建议”理解为立即开始本轮业务开发或采购。

### 已确认的架构与范围

- 首版采用**独立可选内容审核包＋具名可扩展驱动＋四家云审核适配＋现有队列／存储**。采用 `openrust-content-moderation`、`vendor/openrust-content-moderation/`、`config/moderation.rs` 作为实施命名基准；工程接线如需调整按项目规范记录原因，不重开已确认范围。
- 提供和短信／存储相近的调用体验：默认配置、具名配置、同服务商多配置、应用 Provider 注册自定义驱动。四家均核对文本／图片／异步视频；音轨／OCR及资源上限按各家实际协议落实，不支持或待外部开通项须显式记录，不能伪装完整通过。
- 文本与图片提供即时检测能力；视频通过异步任务、结果查询与可选回调完成，业务服务决定是否发布。
- 文件恶意代码扫描、PII、重复违规内容哈希、自托管模型、额外供应商作为条件性后续，不进入首版默认依赖；AWS／Azure仍为专项候选，不计入本次四家替代交付。
- 框架与适配实现保持 Rust，不自行训练模型，不强装 Python／PHP／GPU或媒体处理平台。未来若核定额外服务，明确其运行环境，不能称整个部署栈纯 Rust。

### 不混淆的能力

| 能力 | 职责及边界 |
|---|---|
| 内容审核 | 色情、暴力、仇恨、骚扰、违禁、垃圾广告等检测；具体类别以所选服务和业务策略为准 |
| 文件安全 | 实际类型、大小／解码资源限制和恶意代码扫描；不因文件无病毒就批准其内容 |
| PII 检测与脱敏 | 检测及处理隐私实体；单独决定是否接入，不能充当通用有害内容识别 |
| 页面／输入安全 | XSS 输出处理、请求校验等继续使用既有机制，内容审核不能替代 |
| 文本机器翻译 | 将文字翻译为指定语言，已在[DRV-03](../todo.md)登记；与本计划独立，不先翻译成英语再默认视为已审核原文 |
| Lang 本地化 | 查询已有语言资源，不接入网络审核，不改 `Lang`／`__`／Blade 翻译行为 |

### 通用Webhook扩展的后续决定

用户随后明确要求将Spatie Webhook能力单独作为扩展实现，完整计划见[Webhook扩展开发计划](webhooks.md)。此决定替代本文件早期仅在内容审核内部实现接收基础的局部边界：通用接收复用`openrust-webhook-client`，不再在内容审核包平行实现第二套验证器注册、接收inbox、ACK、处理Job与恢复扫描。供应商验证器／Response实现、查单、父子审核／内容版本／策略／发布仍归内容审核包。

依赖单向：内容审核依赖接收包公开契约，接收包不依赖内容审核；内容审核不要求发送包先完成。Webhook可靠接收WH-03形成可复用前置后再验CM-03；联合集成消费者可与CM-03一起收尾，不建立“WH-03先要求CM-03已完成”的循环门禁。CM-01／CM-02非接收能力可独立推进。

Webhook计划第14节已按用户要求将客户端／服务端的同一实现单机与集群支持列为必交付。审核接入复用这些跨节点接收／领取／恢复能力，自身父子审核、配置／凭据修订、必检聚合和供应商额度也须在共享存储中协调；不能Webhook跨节点可用而审核关联、私有附件或限额仍仅存在接收节点内存。联合消费者按真实部署拓扑记录，不把本机模拟外推为实机HA验收。

## 2. 项目现状与可复用基础

本轮为源码与测试静态复核，未构建或运行审核候选，未调用真实供应商，未验证准确率、容量、价格或部署可用性。关键词扫描只提供线索；当前结论是**未确认已有可直接承担上述完整需求的公开模块**，不是宣称全仓穷尽审计已完成。

| 现有基础 | 已核对入口及建议复用方式 | 实施前仍需核对 |
|---|---|---|
| 自定义驱动注册 | [SmsManager](../../../vendor/openrust-framework/src/notifications/sms/sms_manager.rs)：`extend`、具名解析、实例缓存、`forget_drivers` | 外部消费者如何解析包 Manager；工厂替换、失败重试、旧句柄和多应用隔离 |
| 文件存储 | [FilesystemManager](../../../vendor/openrust-framework/src/filesystem/filesystem_manager.rs)：使用既有 local／S3 存储操作、私有文件与临时授权访问 | 所选供应商接受的对象／URL／上传协议，不能假设 Storage 已支持任意外部驱动 |
| 队列 | [Job 契约](../../../vendor/openrust-framework/src/contracts/queue/job.rs)、[UniqueJob](../../../vendor/openrust-framework/src/queue/unique_job.rs) | 独立 Worker 注册、提交时机、重试／超时／关停、共享存储；唯一锁不等于业务幂等或外部恰好一次执行 |
| HTTP Client | 复用现有连接、TLS、请求发送、重试及错误机制 | 固定供应商签名、请求体及错误语义；提交任务重试可能重复创建和计费 |
| 图像能力 | [image 模块](../../../vendor/openrust-framework/src/image/mod.rs) | 安全解析、格式／动画覆盖和资源上限；已有编解码能力不等于已有审核模型 |
| 容器／配置／调度 | 按既有 Provider、包发现、配置缓存和 Scheduler 装配 | HTTP、独立 Artisan、常驻 Worker 中均可用，不能依赖父进程注册闭包 |

旧版 `openrust-v0.x` 的本轮初筛未确认可复用的审核模块；实施前依规范复查相关源码及测试，不复制旧业务示例或把名称命中当成能力。

## 3. 调研记录与采用裁决

### 3.1 方法与证据等级

2026-11-25 查询了 GitHub 仓库元数据、固定提交下的源码、文档和部分测试。下表版本是**调研快照，不是已选依赖锁定版本**；实施前须刷新维护／安全状态、所用许可证文件及实际接入版本。读取测试不等于运行测试；上游自述应用案例不等于本项目复验；没有取得生产用户数据或独立质量认证。

| 候选／快照 | 本轮证据与范围 | 建议及未验边界 |
|---|---|---|
| [Laravel Framework v13.40.0 Manager](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Support/Manager.php) | 本项目固定行为基线，具备默认驱动、解析、工厂扩展及实例管理职责 | 优先沿用职责和装配习惯；不把 PHP 闭包／继承表面写法直接照搬到 Rust；不声称 Laravel 核心已提供本计划的完整审核模块 |
| [Prism `385022b5e0fec9be49a5b8e4a468fdafaa8f1267`](https://github.com/prism-php/prism/tree/385022b5e0fec9be49a5b8e4a468fdafaa8f1267)，约 2.4k Star，MIT | 2026-11 最近提交；有 `Moderation/PendingRequest`、Request、Response、OpenAI Handler、自定义 Provider 接线和审核测试 | **优先借鉴**请求／结果／适配层结构及部分输入反例；只覆盖本次核对的文本与图片审核，不搬整个 PHP AI SDK，不推定视频已支持 |
| [Laravel AI SDK `1d269f2359aa166aaf10b212151bf556dd86a02e`](https://github.com/laravel/ai/tree/1d269f2359aa166aaf10b212151bf556dd86a02e)，约 1.3k，MIT | 2026-11 最近提交；`ClassificationProvider` 按问题对状态及附件分类，仓库有能力分拆与测试体系 | 借鉴按能力分契约；分类和工具人工批准不等于本计划的全媒体审核、回调及业务发布；不新增完整 Agent 平台作为审核前置依赖 |
| [Laravel Sentinel `9e7480db5429ef9696f6ef0458d364002df6eafc`](https://github.com/diego-ninja/sentinel/tree/9e7480db5429ef9696f6ef0458d364002df6eafc)，39，MIT | 最近提交 2026-01；有本地词典、供应商适配、Facade／校验规则和策略测试；Provider 枚举包含固定候选 | 参考文本接入与反例，不因 README 声称 production-ready 就判定生产成熟，不照搬大量检测策略或封闭枚举导致外部驱动仍需修改核心 |
| [rustrict `136f437b33dbef370e1b37e226fe3aa55939b779`](https://github.com/finnbear/rustrict/tree/136f437b33dbef370e1b37e226fe3aa55939b779)，0.7.39，121，MIT OR Apache-2.0 | 最近提交 2026-08；Rust 原生，字符混淆、空白／重复规避、白名单、测试／fuzz；作者声明用于 Mk48.io，明确主要英语／emoji | 可选本地预检候选；不以此承诺中文／全语言效果；不先重造 trie。供应商语义、隐语、上下文审核仍需单独覆盖 |
| [Detoxify `7ef6576274b91bfc6e06a41f69ad41cc04eaccf1`](https://github.com/unitaryai/detoxify/tree/7ef6576274b91bfc6e06a41f69ad41cc04eaccf1)，约 1.3k，Apache-2.0 | 最近提交 2026-11；Jigsaw 毒性文本模型、PyTorch／Transformers 与公开评测；公开多语言评测不覆盖所有目标语言 | 自托管专项候选；不据此认定中文业务准确，不重写训练平台；模型、数据与依赖许可另核对，部署不再仅有 Rust 进程 |
| [NudeNet `6ccc81c6c305cccfd46d92b414f8a5c0a816574d`](https://github.com/notAI-tech/NudeNet/tree/6ccc81c6c305cccfd46d92b414f8a5c0a816574d)，约 2.5k，AGPL-3.0 | 最近提交 2024-07；README 寻找维护者，提供裸露检测、ONNX 权重、Python／容器接口 | 只作为专项候选，首版不默认嵌入；代码、YOLO／模型权重及分发许可分别核对，不能把裸露识别当成完整内容安全 |
| [ClamAV `cad7b18a3e6505195fe08db1412449a18fc9f012`](https://github.com/Cisco-Talos/clamav/tree/cad7b18a3e6505195fe08db1412449a18fc9f012)，约 7.7k，仓库标示 GPLv2 | 最近提交 2026-11；恶意文件扫描、守护进程与签名库更新机制 | 可选独立扫描服务；先核对协议／部署／资源上限与许可，不直接链接进框架，不声称隔离进程自动消除许可要求，也不替代内容审核 |
| [Presidio `1d597a971e5a4c2945b73a0605f08f725d6e0378`](https://github.com/data-privacy-stack/presidio/tree/1d597a971e5a4c2945b73a0605f08f725d6e0378)，约 12k，MIT | 最近提交 2026-11；原 microsoft/presidio 已迁移，支持 PII 分析、脱敏及图片文字隐私处理 | 若业务需要隐私检测再评估；核对新维护主体、语言／识别器与部署，不能当成色情／暴力通用模型 |
| [Meta ThreatExchange／HMA `9f627fb1d6d2a4a26c9b5ee1d6ca5e5ccc8e06a2`](https://github.com/meta/ThreatExchange/tree/9f627fb1d6d2a4a26c9b5ee1d6ca5e5ccc8e06a2)，约 1.4k，根 LICENSE 为 BSD 文本，含文件例外 | 最近提交 2026-11；哈希、已知内容库匹配及端到端测试；当前 HMA 为新架构，Open Media Match 已合并进 HMA 目录，旧 AWS 版本归档 | 后期重复违规内容识别候选；若采用优先调用其服务而非重写算法。当前依赖额外服务与 PostgreSQL，哈希库访问有条件，不提供通用新内容识别；根 README 的旧描述不可替代当前子项目源码 |
| [openmoderate `5c2c734fe5774726237eeb19d28cacb6f08b386f`](https://github.com/karammm/openmoderate-image-moderation/tree/5c2c734fe5774726237eeb19d28cacb6f08b386f)，查询约 6 Star，Apache-2.0 | 2026-11 新发布；OpenCLIP 图片分类、视频抽帧、REST／容器和测试，维护者公布有限样本基准 | 观察候选，不作为成熟生产默认；公开基准及自标 stable 不能代替业务验证；模型／数据／依赖许可另核对，视频不覆盖音轨等全部内容 |

### 3.2 已实际阅读的关键源码与反例

- [Prism PendingRequest](https://github.com/prism-php/prism/blob/385022b5e0fec9be49a5b8e4a468fdafaa8f1267/src/Moderation/PendingRequest.php)接收文本／图片，构建请求后委托 Provider；[自定义 Provider 指南](https://github.com/prism-php/prism/blob/385022b5e0fec9be49a5b8e4a468fdafaa8f1267/docs/advanced/custom-providers.md)展示 Manager 工厂注册和仅实现所需能力。可借鉴职责，不移植 PHP 运行时。
- [Prism OpenAI 测试](https://github.com/prism-php/prism/blob/385022b5e0fec9be49a5b8e4a468fdafaa8f1267/tests/Providers/OpenAI/ModerationTest.php)通过 fixture 模拟响应，核对文本、批量、URL／本地／Base64 图片、数组／可变参数、混合输入与非法类型。是协议和装配参考，不是本项目已运行结果，也不证明供应商检出率。
- [Prism Handler](https://github.com/prism-php/prism/blob/385022b5e0fec9be49a5b8e4a468fdafaa8f1267/src/Providers/OpenAI/Handlers/Moderation.php)映射结果、模型、请求标识和限流信息；缺 results 的映射路径使用空数组。[Response::isFlagged](https://github.com/prism-php/prism/blob/385022b5e0fec9be49a5b8e4a468fdafaa8f1267/src/Moderation/Response.php)对空结果返回 false；OpenRust 不应把“未标记”直接等同“审核完整且允许发布”，须验证供应商结果完整性和覆盖关系。这是设计反例，未做上游漏洞定性。
- Prism 文档说明混合文本／图片可能把文字作为图片上下文，而不是分别返回每个对象结果。输入数量不能普遍等同结果数量；适配器须按实际供应商协议核对覆盖关系，需要独立判定时分别调用。
- [Laravel ClassificationProvider](https://github.com/laravel/ai/blob/1d269f2359aa166aaf10b212151bf556dd86a02e/src/Contracts/Providers/ClassificationProvider.php)是分类能力契约；本轮未确认它能直接替代本计划的全套审核流程。
- [HMA 当前说明](https://github.com/meta/ThreatExchange/blob/9f627fb1d6d2a4a26c9b5ee1d6ca5e5ccc8e06a2/hasher-matcher-actioner/README.md)明确 copy detection、内容库、REST、Docker／PostgreSQL 和不同角色；[目标与非目标](https://github.com/meta/ThreatExchange/blob/9f627fb1d6d2a4a26c9b5ee1d6ca5e5ccc8e06a2/website/content/hma/goals.md)须与实际实现区分，不能把规划容量或复杂视频匹配目标计作本地已验。
- [openmoderate 视频源码](https://github.com/karammm/openmoderate-image-moderation/blob/5c2c734fe5774726237eeb19d28cacb6f08b386f/src/openmoderate/video.py)按帧采样并形成片段，携带截断／提前终止信息，`is_safe` 主要按片段列表判断。OpenRust 必须将采样、资源限制、部分覆盖和音轨缺失显式表达；不能仅复制布尔结果作为完整视频通过依据。

### 3.3 云审核候选

| 服务 | 官方能力依据 | 选择／接入注意事项 |
|---|---|---|
| [阿里云内容安全](https://www.alibabacloud.com/help/en/content-moderation/latest/what-is-content-moderation)及[调用模式](https://www.alibabacloud.com/help/en/content-moderation/latest/sdk-overview) | 文本、图片、音视频；同步／异步模式，完整视频推荐异步 | **用户要求必接**，先核对中国站／国际站、地域、产品代际、签名、场景策略及结果 API；不能混用旧 green 接口与新产品参数 |
| [腾讯云视频审核](https://cloud.tencent.com/document/product/1265/80017)及[能力说明](https://cloud.tencent.com/document/api/1124/137270) | 视频画面与音频审核、提交任务、查询／回调；文本与图片须另核对对应正式接口 | **用户要求必接**，区分国内／国际端点及标准审核／Agent 产品，不能从不同文档拼接协议或默认限额 |
| [Sightengine API](https://sightengine.com/docs/reference)与[审核能力](https://sightengine.com/docs/moderate) | 文本、图片、视频；异步视频提交、任务查询／停止、回调，OCR 与语音审核为需选择的能力 | **用户已确认必接**；可直接用现有 Rust HTTP Client 接协议。核对语言／模型、帧采样、视频时长／套餐、音频单独协议及数据地域；不将视觉视频接口默认视为音轨也已审核 |
| [Hive Visual Moderation](https://docs.thehive.ai/docs/visual-content-moderation)与[规则文档](https://docs.thehive.ai/docs/rules) | 图像／视频分类、同步／异步接口，文本与音频有独立模型／产品接线 | **用户已确认必接**；官方当前文档区分 V3 开发演示和 V2 企业项目，并提示 Visual Moderation 年度合同要求。先核定合同、项目开通、语言、类别和音轨能力；不能用演示额度或通用 VLM 替代已承诺专用审核 |
| [AWS Rekognition](https://docs.aws.amazon.com/rekognition/latest/APIReference/API_StartContentModeration.html)及[结果查询](https://docs.aws.amazon.com/rekognition/latest/APIReference/API_GetContentModeration.html) | S3 视频异步任务、JobId、SNS 通知和带时间戳结果 | 海外部署候选；图片／视频之外的文本、OCR／语音需求须组合核对，不能宣称单个 Rekognition 接口包办所有内容 |
| [Azure AI Content Safety](https://learn.microsoft.com/en-us/azure/ai-services/content-safety/overview/) | 文本、图片的有害内容检测与严重程度 | 可选文本／图片后端；不能据此承诺完整视频服务，实施时复查预览功能与容器退役公告 |
| [Prism 中的 OpenAI 审核适配](https://github.com/prism-php/prism/blob/385022b5e0fec9be49a5b8e4a468fdafaa8f1267/docs/providers/openai.md) | 本轮确认 Laravel 生态适配了文本／图片审核 | 属生态实现证据；若选为内置驱动，另核对届时官方协议、分类／输入限制、区域和供应商政策，不直接推定视频／中文特定类别覆盖 |

用户已确认阿里云、腾讯云、Sightengine、Hive 四家全部接入。比较用于策略、部署选择和质量边界，不用于删掉其中一家。用同一批授权且有标注的业务样本，对比语言／类别覆盖、漏检／误判、结果证据、p50／p95 延迟、任务完成时间、限流恢复及实际计费；账号、业务阈值和预算按部署条件提供，公开能力不等于质量／生产保证，本轮没有实测。

### 3.4 海外接入补充调研（2026-11-25）

- Sightengine [API Reference](https://sightengine.com/docs/reference)列出文本 `text/check.json`、图片 `check.json`、异步视频 `video/check.json`、查询／停止 `video/byid.json` 及视频上传接缝。使用 HTTPS API 和用户／秘钥对，凭据优先放请求体且必须脱敏；不照抄把秘钥放 URL 的例子进入日志。
- [视频工作流](https://www.sightengine.com/docs/video-moderation-workflows)与[同步／异步区别](https://www.sightengine.com/faq/synchronous-or-asynchronous-moderation)说明短视频同步与长视频异步、回调／轮询。默认时长、套餐上限和采样覆盖须写入驱动能力与错误，不能因为任务 API 存在就声称无上限完整审核。
- [图片／视频文字审核](https://sightengine.com/docs/ocr-text-moderation-in-images-2.0)是单独模型／类别配置；官方 API Reference 对语音审核另指向视频同步接口。异步长视频的音轨能力须专门核对，必要时拆分任务并聚合覆盖；未核定之前不得承诺一家接口一次覆盖全部模态。
- Hive 官方 Visual Moderation 说明 V3 演示与 V2 企业项目的差异，图像／视频按帧输出，音频与文本需独立接线；合同和开通门槛列为已选驱动的外部验收条件，不默认已采购或可调用，不以此降为备选或从计划删除。
- AWS Rekognition 可作为海外图片／视频后端，但文本与音轨需组合其他服务。不能以 AWS 名称存在认定统一多语言文本审核已经满足；Azure 文本／图片也不能代替视频范围。本轮已选 Sightengine 和 Hive；AWS／Azure继续保留专项后续，不为增加品牌数量默认引入。
- 这些是官方公开文档调研，不是供应商协议实测或质量／价格验证；不存在本轮真实账号开通、付费调用、合同采购或数据传输。

### 3.5 四家必接后端的配置与验收

| 后端 | 范围状态 | 必须逐家完成 |
|---|---|---|
| 阿里云 | 用户已确认必接 | 文本、图片、异步视频及音轨／OCR覆盖裁决；签名／权限、结果映射、错误、查询／回调和实例隔离 |
| 腾讯云 | 用户已确认必接 | 同上，使用其独立协议／标签／场景；不能复用阿里云通过记录计完成 |
| Sightengine | 用户已确认必接，海外选项一 | 文本、图片、异步视频、OCR／音轨覆盖分别接线；核对目标地区、语言、套餐／上限、回调和完整结果，不能只做文本就关闭全媒体需求 |
| Hive | 用户已确认必接，海外选项二 | 分别接入文本／视觉／必要音轨能力；核对正式项目、合同与API版本、目标地区及跨境素材处理，不能用演示或另一家通过记录代替 |

建议业务配置按区域／场景明确选择具名 profile；四种驱动可同时安装但不默认并发向四家送审。路由策略优先由现有配置与应用服务表达，首版不建设自动区域探测或复杂供应商路由引擎。若未来需要故障转移，必须显式配置、保留原始内容与策略版本，能力／地域／隐私不满足时保持待审核，不静默降级或跨区传输。

综合裁决：目前未找到可直接整体复用、且满足本项目全部要求的成熟纯 Rust 全套组件。优先复用设计与服务，自己维护小规模契约／适配／流程接线；这不是“所有开源方案均不可用”的穷尽结论。

## 4. 拟议架构与公开契约

### 4.1 组织与职责

```text
vendor/openrust-content-moderation/    可选包，按已确认命名基准
  src/
    contracts/                       文本、图片、异步媒体能力
    drivers/                         各供应商 HTTP／鉴权／结果映射
    moderation_manager.rs            具名配置、工厂注册与实例生命周期
    moderation.rs                    对外门面，复用现有装配方式
    results/                         检测结果、任务状态、证据位置
    provider.rs                      配置合并、容器绑定、包发现
    storage/                         必要的审核记录存储适配
    services/                        最小通用审核任务与状态协调
  config/moderation.rs                包配置模板
  tests/                             独立测试与外部消费者
```

上述是职责示意，不要求为每行强建目录或类型。实施前按项目正式包布局核定；无需改造整个 Manager 基类或为包新建泛用插件系统。包 Provider 不强接默认应用，不在根应用留下安装残留的平行实现。若有迁移／发布模板，由包持有并通过既有安装／发布机制提供。

| 层 | 负责 | 不负责 |
|---|---|---|
| Moderation／Manager | 默认及具名解析、注册、自定义外部驱动、实例缓存、公开错误 | 硬编码业务发布条件、全局跨应用状态 |
| 能力契约 | 强类型输入／输出及能力边界；不支持操作明确返回错误 | 强迫文本驱动假装支持视频、任意 JSON 大一统接口 |
| Driver | HTTP、鉴权、供应商任务号／标签／证据／错误映射 | 修改业务模型、直接决定文章或视频公开 |
| 通用审核服务 | 执行状态、幂等、版本绑定、查询／回调协调 | 搬入整个内容管理后台或训练平台 |
| 存储适配 | 查询、条件更新、事务及必要锁 | 远程调用期间占用长事务、把所有流程塞入模型 |
| 应用业务服务 | 场景阈值、发布／拦截、人工复核、申诉及用户反馈 | 自己拼装各家供应商鉴权与协议 |

### 4.2 公开能力要求（方向已确认，具体签名在 CM-00 落实）

- `ModerationManager::driver(name)`：解析具名配置；默认选择使用现有项目习惯核定，不引入含糊名称。
- `ModerationManager::extend(driver_name, factory)`：外部 crate 在应用 Provider 中注册工厂；不得仍要求修改内部封闭枚举。
- 文本及图片即时审核能力：传入强类型输入与场景选项，返回 `Result` 异步结果；文本、文件和远程对象不能仅靠字符串猜类型。
- 异步媒体能力：提交、查询；取消／回调按供应商能力拆分或显式声明支持，不能伪装全部供应商一致。
- 能力检测：让调用者可判断是否支持文本、图片、视频、音频、OCR、批量、自动回调等；具体采用能力 trait 还是小型能力描述在 CM-00 定稿，不预先造庞大继承体系。
- 配置默认名、具名 profile、驱动类型、凭据引用、地域／端点、供应商场景策略、超时与限流；配置缓存只保存可序列化值，不保存客户端、闭包或运行时状态。
- Profile 与 driver 分开：同一服务商允许多个账号／策略；实例和注册表归应用容器，不使用无界全局缓存。
- 工厂失败可重试；缓存失效、`forget_drivers` 类能力、替换后旧句柄快照行为须明确。HTTP、Artisan、独立 Worker 各自完成 Provider 引导。
- 只有需求证明有用时再加批量 Builder／链式 API／校验规则；视频不得隐式放进同步 Validator 或全局 HTTP 中间件等待完成。

### 自定义驱动的必交付标准

1. **契约真正对外可实现。** 外部应用或crate实现公开能力契约，使用公开输入、结果、错误和任务句柄；必要构造器／转换公开且保留校验，不能因私有字段而只能从包内部创建合法结果。未经验证的回调通知不能直接构造成可信完成结果。
2. **应用级注册与配置选择。** 在应用Provider通过`ModerationManager::extend`注册任意业务驱动名，由具名profile的driver字段选择；支持默认profile和同驱动多份配置。内置四家与外部驱动走同一解析／调用通道，不要求增加内部枚举变体、改match分支或重新编译一份修改过的框架。
3. **按能力实现。** 文本、图片、异步视频及可选查询／取消／回调能力明确；自定义驱动可只提供所需能力，不支持操作返回明确错误。支持视频的外部实现须能把自定义任务标识经持久化、独立Worker重建后继续查询，不能只在内存中有效。
4. **同等生命周期。** 自定义工厂失败重试、具名实例复用、显式失效、替换与旧句柄规则、配置缓存和多应用隔离，与内置驱动一起验证。各HTTP／Artisan／Worker独立引导注册，配置或队列不得序列化工厂闭包。
5. **公开消费者端到端验收。** 独立消费crate至少提供一个仅文本驱动和一个文本／图片／异步视频测试驱动，通过正式门面／Manager和具名配置执行；包括错误、缺失能力、视频任务跨进程恢复。不能用包内部mock、增加一个extend方法或仅替换内置服务商URL当作自定义驱动完成。
6. **交付可复用文档。** 三语提供外部实现、Provider注册、配置、公开调用和Worker引导的可编译完整示例；验证安装／升级不覆盖用户自定义实现，禁止自动重构用户代码。

### 4.3 输入与输出

输入建议包含：内容类型、内容或私有对象引用、对象版本／摘要、业务内容标识及修订号、明确语言（可选）、审核场景／策略、请求关联标识。图片／视频使用对象或流／文件接缝，避免不加限制地整体 Base64 读入内存；供应商要求的转换由适配层在资源限制内完成。

输出至少区分以下信息，正式字段与公开类型在 CM-00 按第8节最小数据与状态决定落实：

| 信息 | 必须表达的语义 |
|---|---|
| 运行状态 | Pending、Running、Succeeded、Failed、Cancelled、Expired；提交不确定性另记提交阶段，成功提交不等于完成检测 |
| 审核建议 | Allow、Review、Block，与执行状态分开；未完成／失败／覆盖不足不能产生有效 Allow |
| 分类和分数 | 保留供应商原始标签与映射标签，分数标度／含义明确；不同服务商分数不直接横比 |
| 覆盖信息 | 审核模态、片段／帧范围、音轨／OCR 情况、截断／采样／部分结果；“没有命中”与“没有检查”分开 |
| 证据 | 文本位置、图片区域、视频起止时间／帧、音频片段等；单位固定，不能丢失时间基准 |
| 可追溯信息 | profile／driver、请求号、任务号、模型／策略版本（供应商有则记录）、内容版本、检测时间 |
| 原始响应 | 可选、限量且受访问控制；不默认进入日志／对外 API，不泄露凭据或敏感素材 |

本地业务阈值和供应商策略版本各自记录；审核建议不直接修改业务发布状态。多检查聚合时不能“有一个通过就通过”，也不简单平均分数；必须按已核定的必检项、Review／Block 和缺失状态裁决。

## 5. 各内容类型的处理边界

| 类型 | 首版建议 | 必须验证的边界 |
|---|---|---|
| 短文本 | 支持同步等待的异步网络调用，明确最大时间预算 | Unicode／零宽字符／组合字符、混合语言、空文本、隐语、广告、类别及上下文，不能静默截断 |
| 长文本／批量 | 队列任务，按供应商限制分段或明确拒绝 | 分段上下文／重叠、完整覆盖、结果关联；截断和部分成功不得当整篇通过 |
| 图片 | 基础文件校验后送审；同步或异步按服务支持 | 声明 MIME 与实际格式、尺寸／像素上限、损坏文件、EXIF 方向、压缩／缩放后的对应关系、OCR／二维码识别是否覆盖 |
| 动图／多帧图片 | 明确多帧支持或拒绝；如采样则记录范围 | 不能只审首帧、缩略图或封面就称完整通过；帧数／时序及转换后原内容关联 |
| 点播视频文件 | 私有存储＋异步提交／查询／可选回调 | 画面、音轨、字幕／OCR、音画同步、片段时间单位、无音轨、多个音轨、可变帧率、损坏文件、长度／大小限制及结果分页 |
| 音频 | 视频音轨纳入必检覆盖核对；独立音频上传不纳入首版 | 不能只把所有审核归为图像；如转写后审核需记录语言、转写覆盖和上下文损失 |
| 其他文件 | 类型和大小限制；病毒扫描／内容提取按需独立核定 | 压缩炸弹、加密压缩包／文档、提取失败／不支持类型明确处理，不默认安全 |
| 直播 | 不默认为视频文件能力已覆盖 | 首版排除；后续若明确纳入，单列持续审核、延迟、停流、恢复和计费，不借用点播结果计完成 |

原始内容不因审核需要而偷偷改写。归一化、转码、抽帧、OCR、语音转写若使用，记录处理版本及证据映射。图像库、FFmpeg／OpenCV、ONNX 等不是默认新增依赖，只有核定本地处理需求、许可、平台与收益后引入。

## 6. 审核与发布流程

```text
接收文本／文件
  → 基础校验；文件存入私有隔离位置
  → 记录内容修订与审核意图
  → 提交后触发审核任务
  → 即时结果，或异步任务号＋轮询／回调通知
  → 验证来源、任务归属、内容版本和结果覆盖
  → 持久化检测结果并应用业务策略
  → 允许发布／等待人工复核／拒绝
```

### 6.1 事务与幂等

- 审核绑定不可变对象版本或摘要，并关联业务修订号。用户编辑／覆盖对象后新建审核，旧回调不得批准新版本；摘要重用须包含策略／模型版本和租户范围。
- 数据库事务内持久化意图与必要状态，不在持有行锁的事务中等待网络服务。复用提交后派发，并按D-02通过领域记录和有限恢复扫描解决“事务已提交、任务未发出”的窗口；默认不建设通用outbox或全局事件平台。
- 幂等键至少区分租户／应用、内容修订、审核场景与配置。队列唯一锁只用于减少重复执行，数据库条件更新／幂等记录承担状态一致性。
- 提交请求超时可能是供应商已接收；优先使用供应商幂等字段或关联查询，不能无条件重试产生重复任务／计费。记录未知提交结果，采用可恢复策略。
- 回调、轮询、Worker 重试与人工操作可能并发。通过版本／状态条件更新及必要短事务保证重复通知不重复发布、旧结果不覆盖新结果；采用至少一次处理假设，不承诺跨服务恰好一次。
- 人工复核结果、操作者与理由另记；自动重试不得悄悄覆盖人工决定。包提供重新送审与人工裁决的最小接缝；应用负责界面／申诉流程，不把完整后台计入首版。

### 6.2 回调、查询与失败恢复

- 按所选供应商官方协议核对签名／鉴权、原始请求体、时间戳及重放边界；不能自创签名协议后宣称供应商支持。
- 来源不能可靠认证的通知只触发服务端查单，查单后核对任务所属账号、内容修订及完整结果；不能仅凭一个任务号或 URL 参数批准内容。
- 回调可重复、乱序、延迟或丢失；查询作为恢复路径，结果分页必须取全。校验后可靠接收／持久化，再按供应商要求返回响应。
- 错误区分输入不支持、配置／鉴权、限流、网络／TLS、响应损坏、服务错误、任务失败和覆盖不足。保留结构化来源与请求号，不提前全部转字符串。
- 超时／限流采用有限重试、退避和抖动；尊重 Retry-After（若协议提供）。超出期限进入可观察的失败／待处理状态，告警并允许受控重试。
- 默认建议公开发布保持待审核；故障不能自动允许。可用性与审核要求的取舍由业务明确配置，不能静默降级为更弱类别或换供应商。
- Worker 重启／正常关停／部署后可恢复未完成任务；取消与超时不代表远端任务已停止，须记录供应商真实能力和计费边界。

## 7. 文件访问、隐私与资源管理

- 待审文件不公开，不为云服务抓取开放整个 bucket；使用供应商支持的最小授权对象访问、短期签名 URL 或受控上传。授权有效期覆盖实际排队／抓取时间，过期需受控重签，不能长期裸露素材。
- 审核通过后发布同一已审核版本；业务／下载入口保证不能绕过状态读取原始公开 URL。派生封面／转码文件的继承条件须明确，失败／撤回时处理关联公开资源。
- 远程 URL 若由框架抓取，限制 scheme、端口、内网／元数据地址、DNS 解析及重定向每跳、响应大小、时长和并发；优先受控对象引用，不能让审核接口变任意代理。
- 检查实际文件类型／解码结果，限制文件字节、像素、帧数、时长、解压量、CPU／内存及执行时间。解析不可信内容的外部工具须有隔离与进程清理，不把临时目录或 shell 参数交给用户拼接。
- 秘钥不进入源码、配置输出、队列载荷或原始响应；任务保存受控配置引用、不可变配置版本和内容引用；具体凭据解析与输出保护按第8节决定执行。调试日志不记录完整敏感文本、带签名 URL、Base64、原始视频或凭据。
- 原始素材、证据、审核记录及人工复核访问受权限控制；保留期限、删除／撤回、第三方数据地域与传输范围按业务定稿，不无界留存。
- 样本使用合法、授权、受控数据；自动测试使用合成／无害样本和模拟标签，不为验收抓取或传播违法素材。实际标注与申诉反馈在受控环境处理。

## 8. 审计补充调研与实施决定（2026-11-25）

用户授权先调研成熟实现，再按建议直接补齐计划。本节将上轮审计的七项欠缺变为实施要求，覆盖旧的含糊表述；只修订计划，不授权本轮创建实现或调用供应商。

### 8.1 成熟实践与复用裁决

| 参考与固定版本 | 本轮实际核对 | 采用／不采用的决定 |
|---|---|---|
| [Spatie laravel-webhook-client `ff886d1bae33d35ad98b6c91403f280df158129d`](https://github.com/spatie/laravel-webhook-client/tree/ff886d1bae33d35ad98b6c91403f280df158129d)，约1.2k Star，MIT，最近提交2026-11-05，未归档 | `WebhookProcessor`按验签、Profile筛选、保存WebhookCall、派发ProcessWebhookJob、返回响应组织；默认验签使用原始请求体与常量时间比较；测试覆盖无效载荷、替换Validator／Profile、存储Header与响应 | **采用职责划分**：专用验证器、可靠保存、队列消费、响应分离。复用现有Rust容器／队列／数据库，不引入PHP包或移植完整Webhook平台。源码的“保存后派发”不等于自动解决事务提交后丢失派发、重复通知、提前回调；这些由独立Webhook接收包的持久记录／恢复扫描及下面的领域关联补齐 |
| [Spatie laravel-webhook-server `6da6be3a721190bcdedcdef32d31d5980b77eb0e`](https://github.com/spatie/laravel-webhook-server/tree/6da6be3a721190bcdedcdef32d31d5980b77eb0e)，约1.1k，MIT，最近提交2026-11-05，未归档 | 独立BackoffStrategy、指数等待实现；仓库含重试策略和Webhook Job测试 | 借鉴有界策略与错误／事件分离；不原样照搬其等待数值或自创供应商签名，发送扩展已另列Webhook计划，内容审核不依赖其完成，也不在审核包实现通用发送模块 |
| [固定Laravel v13.40.0 Bus Batch](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Bus/Batch.php)及[固定队列文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/queues.md) | 源码区别pending归零、then、finally及allowFailures；文档覆盖提交后派发、RateLimited、WithoutOverlapping和超时／尝试数 | 复用这些调度机制。Batch finished／finally或“提交视频的Queue Job成功”都不等于远端审核已完成、所有必检模态通过；以领域子任务记录裁决，不重写Bus或新建工作流引擎 |
| [本地RateLimited](../../../vendor/openrust-framework/src/queue/middleware/rate_limited.rs)、[WithoutOverlapping／SkipIfBatchCancelled](../../../vendor/openrust-framework/src/queue/middleware.rs)、[本地Batch](../../../vendor/openrust-framework/src/bus/batch.rs) | 代码已存在具名限流、防重叠与批次状态；RateLimited找不到具名策略时直接执行下游 | 优先复用并实际注册包限流策略；配置缺失或注册遗漏不能默认为无限制。多在途任务上限使用现有共享锁／数据库租约，单个WithoutOverlapping不是N路并发计数器，不重新造缓存／队列后端 |
| [Sightengine签名](https://sightengine.com/docs/callback-signature)、[回调状态](https://sightengine.com/docs/receive-video-moderation-callbacks)、[查询任务](https://www.sightengine.com/docs/interact-with-video-moderation-jobs) | 账号级回调签名与逐请求callback_url不同；区分ongoing／finished／stopped／failure，轮询受限 | 默认账号级已签名回调。逐请求URL不因存在字段就视为有签名；无签名仅触发查单。中间事件是增量证据，不等于终态；查询必须确认其返回的完整性，无法补全则不通过 |
| [腾讯云视频回调](https://cloud.tencent.com/document/product/1265/104001) | 文档指定可用Seed生成X-Signature，按原始body校验；FINISH只给前30个图片／音频违规片段，完整结果需拼接或查详情 | 使用所选版本真实协议，不拿HTTP API的TC3请求签名代替回调验签。完成回调仍按覆盖和分页查询补全；“最多30条”不解释成视频只存在30条证据 |
| [阿里云增强2.0视频API](https://www.alibabacloud.com/help/en/content-moderation/latest/video-moderation-enhanced-api)、[Hive Task API](https://docs.thehive.ai/reference/submitting-via-task-api) | 阿里云使用VideoModeration／VideoModerationResult，表单回调与所选代际有关；Hive区分任务／project和sync／async | 冻结每家实际产品与版本后分别接线，不能混用旧green、IMM、新增强服务或Hive Dashboard／模型API。缺官方材料的字段明列待核实，不编造通用签名／重放保证 |

以上为源码、测试文件与官方文档的静态核对，未运行第三方测试或真实服务。Star是当次查询快照，不代表生产质量。无需引入Temporal、通用规则引擎、集中式秘钥平台或整套HMA来修复这七项问题；需要的是通用Webhook包的可靠接收、审核领域记录、受限恢复任务和既有基础设施接线。

### 8.2 D-01：绑定不可变配置与凭据版本

- 每次审核固定`profile_name`、`profile_revision`、`driver`、账号／项目归属、区域／endpoint、供应商API／模型选项、本地策略版本、必检模态及内容修订。持久化规范化的**非秘钥配置快照**或等价不可变版本记录，不只保存一个可变名称。
- 单独记录`credential_ref`与凭据修订、回调验证秘钥引用／修订；不写入明文值或可复原秘钥的原始请求。任务句柄携带必要的驱动协议版本、父子关联和归属，不让恢复依赖进程内对象或重新选择当前默认驱动。
- 新任务使用新配置；旧任务继续使用创建时的版本。相同账号换秘钥可明确迁移凭据引用并留下审计，不改变任务归属／策略；换账号、产品或地域不能沿用旧任务号。提供方无法自动验证账号归属时明确部署约束，不承诺仅凭秘钥即可识别所有错配。
- 已删除profile、缺失旧凭据、解码不支持的旧任务版本、账户不匹配均产生可诊断的恢复失败，禁止用当前默认配置兜底或自动重提。旧版本保留到相关任务结束及必要回调窗口，紧急撤销凭据优先并把未完成任务明确失败／待处理。
- 验收提交后变更默认profile、同名profile换账号／地域／策略、同账号轮换秘钥、重建配置缓存、Worker重启及旧版本缺失；旧任务不能切到新账号、新策略或其他应用。

D-01 的不可变配置定位符、缓存重建和独立 Worker 恢复已实测，见[查单修订记录](../audits/content-moderation/README.md#profile-revisions)。领域记录、应用归属及凭据迁移随持久编排验收。

### 8.3 D-02：可靠接收、提前回调及提交补偿

1. 提交前持久化本地审核ID／子任务ID、内容与配置版本、提交阶段、关联标识；提交意图与业务内容版本在短事务内建立。供应商接受的关联字段必须按实际协议使用，不能猜测所有服务都支持metadata或自定义ID。
2. 回调入口只做受限读取、供应商／账号路由、按原始字节验签／鉴权及最小协议检查。只对该专用入口适配供应商认证与CSRF／会话边界，不关闭全局保护；限制body大小、速率与保存Header。不能将回调URL提供给任意请求方自行设置。
3. 可信回调经webhook-client验证、可靠保存通用接收记录，再按内容审核提供的Response契约确认；处理及派发失败由通用记录重新驱动，审核包不另建inbox。记录保存源、接收时间、任务／配置关联、去重标识或有界摘要、验证状态、载荷版本、处理状态与必要受控证据，不默认保存全部Header或完整敏感body。
4. **回调先于提交响应落库**时，已验证且归属可限定的通知暂存为待关联；响应落库后或有限补偿扫描按供应商任务号／本地关联重新匹配，匹配时再次验证归属。无匹配按Webhook计划WD-02返回Deferred，通用接收记录不标业务Completed，保存下一次时间、暂缓次数及截止；不能反复抛异常耗尽Queue尝试。领域关联就绪唤醒／有限扫描恢复，超限形成明确孤立通知记录并告警／清理。
5. 按Webhook计划WD-01区分Verified／UnverifiedHint／Rejected：只有profile显式允许的缺签名通知才可形成受限查单提示，错误签名直接拒绝，不能降级绕过；Hint不进入可信结果集合，只查本地已登记且归属正确的任务，限流／去重，未知任务直接拒绝或忽略，不形成无限查单队列。
6. 队列Job在事务提交后派发。**选择本包审核记录／回调接收记录作为恢复依据**，用现有Scheduler有限扫描未派发／未处理记录，解决数据库提交成功但派发失败／进程崩溃窗口；默认不建设跨项目通用outbox。须用崩溃点测试证明恢复，不以after_commit本身计原子交付成功。
7. 提交超时而远端是否接收未知，标记`submission_state=Unknown`；有真实幂等字段／关联查询则按官方能力恢复，否则保留待处理，不自动重复付费提交。回调先到、提交响应丢失、查询先完成、已收通知未处理、任务被删除后迟到通知均有测试。
8. 删除／撤回保留最小有期限的关联墓碑，迟到回调不得重建已删除业务或批准内容；删除敏感证据不等于删除防重复状态。未关联记录有数量／大小／期限限制，不能成为无界inbox。

已落单检查的[领取、提交和失联补偿标记](../audits/content-moderation/README.md#submission-lease)已在三库实测。[Scheduler 持久补派](../audits/content-moderation/README.md#review-recovery)已通过五个本地数据库／队列组合。[Sightengine 账户级签名接收](../audits/content-moderation/README.md#sightengine-callback-signature)和[关联、延期与查单](../audits/content-moderation/README.md#sightengine-callback-association)已通过三库；提交后按关联摘要定位已延期接收记录的自动唤醒已通过本地三库与独立 Redis 验收。真实供应商环境继续联验。 [自动唤醒](../audits/content-moderation/README.md#automatic-callback-wakeup)

### 8.4 D-03：最小持久化模型与多模态状态机

采用审核包内父任务、子检查，以及对通用webhook-client接收记录的引用三类职责；传输接收记录归Webhook包，**不是审核包再建三张表或新ORM框架**。必须覆盖以下可持久化信息：

| 记录职责 | 最小内容／不变量 |
|---|---|
| 父审核 | 应用／租户、内容ID与修订／对象版本、profile及策略快照、必检集合、运行状态、可选结论、决定来源／修订、创建／截止时间、条件更新版本 |
| 子检查 | 父ID、模态／片段与覆盖计划、供应商任务号、账号／项目与凭据引用、提交阶段、执行状态／进度、完整性、证据引用、累计尝试／查询及下一次执行时间、有限租约 |
| 通用接收记录引用 | 引用webhook-client持有的验证／去重／载荷／处理记录；内容审核仅保存供应商任务关联与领域结果，不复制接收状态机／载荷和恢复队列 |

复用现有迁移与查询能力：独立存储适配承担唯一约束、条件更新／短锁及事务，业务模型不承担整套协议／流程。正式三库验证引用／唯一性、并发更新、回滚与恢复；无数据库时即时驱动可使用，但不得悄悄用进程内状态伪装持久异步功能。

| 条件／事件 | 运行状态及处理 | 结论与发布不变量 |
|---|---|---|
| 意图已保存、未发出 | Pending | 无有效Allow |
| 已接受或提交结果Unknown，或任一必检未终结 | Running；Unknown受期限与补偿控制 | 无有效Allow；早期风险证据可阻止发布，不提前伪造整项检测完成 |
| 全部必检子检查成功且覆盖／必需字段完整 | Succeeded | 按固定策略计算Allow／Review／Block；Review交人工，Allow仍由应用执行发布 |
| 必检失败、必需模态不支持或结果无法补全 | Failed | 不生成Allow；保留失败原因和已收证据 |
| 有效取消请求在终态之前胜出 | Cancelled；按供应商能力尝试远端停止，失败另记 | 无Allow；晚到成功不可自动恢复发布；本地取消不冒充远端停止成功 |
| 截止时间先于完成胜出 | Expired；关闭自动查询并保留必要审计 | 无Allow；晚到结果仅审计或显式创建新审核，不复活旧任务 |
| 内容新修订、删除／撤回、人工复核决定变化 | 旧审核保留自身结果，但其业务授权失效或由决定修订覆盖 | 不允许旧回调／后台重试覆盖人工决定或批准新内容 |

- 每次终态／决定变化使用条件更新，明确并发的完成、取消、过期和人工操作只有合法版本胜出；重试／重新送审新建审核代次，不把终态原地改回Running。
- 父任务可有多家协议子步骤，但一个所选profile不默认跨供应商补齐；模态拆分首先在已选供应商内按实际能力完成。若同供应商不能满足必检范围，保留明确缺口，不静默换另一家或移除必检项。
- 复用Bus batch／chain调度可并行的本地工作；**Job处理成功、batch pending归零、finally执行均不等于远端审核结束**。审核完成由领域子检查集合与证据完整性决定；每个子检查可多次查询，但不能多次扣减父完成计数。
- 不依靠固定“每个输入恰好一个结果”假设；按供应商约定映射混合输入、片段、分页及模型任务，检查所有必检覆盖。标准化标签保留unknown类别和原始值，未知类别不默认为安全。

D-03 的父审核／点播子检查同库落单和幂等已通过三库验证，见[审核存储记录](../audits/content-moderation/README.md#review-storage)。定期领取及[多项必检复合审核](../audits/content-moderation/README.md#review-groups)已在三库验证，[单项取消与远端回执](../audits/content-moderation/README.md#review-cancellation)也已补验。[复合审核原子取消](../audits/content-moderation/README.md#group-cancellation)已通过三库，[人工裁决与内容修订发布门禁](../audits/content-moderation/README.md#review-decision)也已补验。[迟到结果诊断](../audits/content-moderation/README.md#late-video-notices)已通过三库。[内容修订撤回](../audits/content-moderation/README.md#revision-withdrawal)已通过三库。[显式清理和迟到回调关联](../audits/content-moderation/README.md#withdrawn-review-purge)已通过三库。继续核对真实供应商及完整模态覆盖。

### 8.5 D-04：逐家能力矩阵与闭合判据

下面是**必须实现／验证的入口与预核对依据**，不是本地已验收表。CM-00为每行冻结产品／API版本、站点与endpoint、签名、参数、结果／任务关联、语言／类别、文件限制、分页、回调／查询与契约测试路径，形成逐项记录；已有明确官方协议可直接实施，无须反复请求技术细节批准。

| 驱动 | 文本必接 | 图片必接 | 异步视频必接 | 音轨／OCR与特殊约束 |
|---|---|---|---|---|
| 阿里云 | 增强内容安全对应文本接口，依据所选站点冻结TextModeration等正式版本，不能混入IMM | 对应图片增强接口及场景配置，冻结ImageModeration等正式版本 | 增强2.0 VideoModeration／VideoModerationResult为已查到的协议候选，国内站另核对相应端点／service | 帧／音频场景分别开启；回调表单checksum／content按所选版本处理；不复制旧green或其他地域的算法／参数 |
| 腾讯云 | [TMS接入](https://cloud.tencent.com/document/product/1124/100981)，TextModeration | [IMS能力](https://cloud.tencent.com/document/product/1124/137268)，ImageModeration；无需以异步图片Agent代替同步入口 | CreateVideoModerationTask／DescribeTaskDetail及正式API版本 | BizType／模态、Seed／X-Signature、RUNNING／FINISH／ERROR；最终回调前30片段上限需完整查询补偿 |
| Sightengine | [text/check.json](https://sightengine.com/docs/text-moderation-introduction)，明确rules／ML与语言 | check.json，按选择的视觉／OCR模型及实际动图采样限制 | video/check.json／video/byid.json、账号级回调与状态映射 | [短视频语音](../audits/content-moderation/README.md#sightengine-short-speech)已通过三库的本地协议验收。[长视频可信分段覆盖](../audits/content-moderation/README.md#sightengine-speech-segments)已通过三库。自动切片、真实账号和完整模态覆盖继续验收 |
| Hive | [Text Moderation项目](https://docs.thehive.ai/docs/text-moderation-api)，独立项目／模型对应task/sync或async | Visual Moderation项目对应模型API及真实project | [模型Task API](https://docs.thehive.ai/reference/submitting-via-task-api)的sync／async选择及任务查询；不混入hivemoderation Dashboard端点 | 文本／视觉／音频项目可能不同凭据，均纳入profile快照；完成结果按项目与任务归属关联，合同开通和官方查询／鉴权细节留真实验证 |

[腾讯云标准 VM 回调](../audits/content-moderation/README.md#tencent-video-callback)及[阿里云增强版回调](../audits/content-moderation/README.md#aliyun-video-callback)已通过三库本地协议验收，真实回调和公开 HTTPS 继续按 CM-04 核对。

[Hive V2 点播提交](../audits/content-moderation/README.md#hive-video-submission)及[显式 V1 查单](../audits/content-moderation/README.md#hive-video-summary)以及[点播 OCR 与语音](../audits/content-moderation/README.md#hive-video-modalities)均已通过三库本地协议验收。[Hive 回调的无签名查单提示](../audits/content-moderation/README.md#hive-lookup-hint)已通过真实消费者验收。跨版本账号授权、公开回调和父审核多模态完整性继续验收。

闭合规则：

- 四家文本、图片、异步视频与外部自定义驱动均为必交付项，返回Unsupported只证明错误路径正确，**不能把缺实现标N/A后关闭**。必检音轨／OCR无法满足时保留具体能力缺口，不将“已记录限制”包装为完整完成；降低范围需用户后续明确决定。
- 自定义驱动允许仅实现文本等部分能力；不能用这条规则降低四家内置实现的交付承诺。取消／独立音频上传／直播等非首版必需能力按协议明确支持或Unsupported，分别标记。
- 区分缺代码、已有代码未验、协议模拟已验、真实开通／效果未验、服务原生不支持；真实账号不可用不取消代码实现，但不能标记真实验收通过。
- 共享Manager／存储门禁只需在共同实现上充分测试；每家必须有自己的协议／鉴权／错误／覆盖消费者。不要求把无关共享测试机械复制四份，也不允许一家的fixture替代另一家。

### 8.6 D-05：凭据引用与实际配置边界

本地[ConfigurationShowCommand](../../../vendor/openrust-framework/src/foundation/console/configuration_command.rs)按值输出，[ConfigurationCache](../../../vendor/openrust-framework/src/config/cache.rs)保存配置值，[配置指南](../../../docs/zh-Hans/getting-started/configuration.md#configuration-caching)也提示输出可能含凭据；因此不继续假设框架已有全局秘钥自动脱敏。

- **首版决定：moderation可序列化配置只保存凭据引用／修订，默认从部署提供的受控只读挂载文件在Provider／驱动解析时读取**。文件不发布到public、不进入Git、不嵌入配置缓存，按受控路径／实际文件／权限及大小限制读取；路径由应用配置提供，不从HTTP输入取值。跨HTTP／Artisan／Worker必须有相同授权挂载，缺失明确失败。
- 凭据提供器为小型包内公开接缝，外部可接已有秘钥服务；不新建全框架Vault。不通过运行时读取项目.env来绕过config:cache语义，也不假设命中缓存后.env仍加载。进程环境等替代注入仅在明确配置并验证缓存／进程边界后提供，不在首版强制增加第二种默认方案。
- 身份／项目／秘钥与回调签名秘钥分别建模；DTO／Debug／Display／错误source链、HTTP事件／日志、原始响应和配置命令不得包含明文。脱敏是包的真实行为要求，不假定包外所有命令自动变安全；不为本包静默改变全局config:show公开契约。
- config:show moderation、config:cache生成文件、配置读取API／序列化、队列payload、失败任务记录及日志分别用唯一测试秘钥哨兵验证无泄漏；引用路径／账号元数据也按权限限制曝光。HTTP请求构造必须发送必要秘钥，但观测／事件不得把该请求体直接记录。
- 凭据生命周期与D-01一致：文件修订不可无声覆盖；同账号轮换明确迁移，旧回调签名的有限兼容由部署保留相应修订，撤销与过期优先失败，不回退到其他账号。

D-05 的出站实现和挂载／环境双模式验收见[凭据修订记录](../audits/content-moderation/README.md#credential-revisions)。领域记录固定旧修订和回调验证密钥随 D-01／D-02 验收。

### 8.7 D-06：限流、在途上限、查询预算与可观察性

[供应商 Retry-After 与回调等待门禁](../audits/content-moderation/README.md#query-retry-after)和[持久点播共享账户速率](../audits/content-moderation/README.md#account-rates)已通过三库。[账户远端在途租约](../audits/content-moderation/README.md#account-in-flight)已通过三库；实际供应商额度继续验收。

- 每个profile／账号／租户使用已注册的RateLimiter策略和队列middleware，区分submit与query额度；多Worker／多实例使用既有共享缓存／数据库，不能仅有进程内Semaphore。包未注册限流策略、参数非法或共享存储不可用时明确失败／延后，不能沿现有middleware的未注册放行路径失控提交。
- 速率与并发是两类限制。为远端在途任务维护有期限的租约／计数，提交、终态、取消／过期和Unknown补偿按同一记录核算；不能在提交HTTP结束就释放远端在途名额，也不能用单一互斥锁冒充N路并发。
- 参数包括每次文件／时长／帧上限、提交尝试、查询次数／间隔／累计期限、通知处理／未关联重试、每profile在途数与单审核允许的子检查数。默认必须有限，实现时据冻结协议提供保守默认值并写入三语文档；业务可调但不得把0、负值或省略解释成无限。
- 累计计数与下一次执行时间持久化，Worker重启／Job release不能重置预算；尊重Retry-After，采用有上限的退避加抖动。先判断是否可安全重试，再执行重试，不在HTTP Client和Queue两层各自无限重试。
- 已签名回调为优先路径，有限轮询用于丢失／完成补查；重复／无签名通知不能导致查询风暴。租约超时后先查清远端状态，Unknown不直接释放后重提；无法确认的记录在预算内到期并保留风险提示。
- 不构建结算平台或声称本地预算可精确阻止第三方收费。提供受控的用量／预计操作数上限、实际供应商用量（若有）与告警；人工批准的付费验收仍需隔离账号／预算。
- 指标至少含提交／查询尝试、在途／等待数、Unknown／孤立通知、重试耗尽、按类错误、回调延迟、端到端耗时和Review比例。标签不包含原文、URL、秘钥或无界内容ID；任务ID留受控结构化诊断，不作为无限基数指标。

D-06 的[单项查单租约和预算](../audits/content-moderation/README.md#query-budget)已通过三库和独立 Worker。按账号／租户共享限额、供应商重试提示和可观察性随调度继续验收。

### 8.8 D-07：批次依赖与范围统一

CM-01只验外部契约、注册／解析、公开调用、任务句柄序列化和独立HTTP／Artisan／Worker的基础装配；异步全流程、凭据／配置版本持久化、提前回调、父子聚合及跨进程**持久恢复**由CM-03验收。仅有CM-01通过不得宣布自定义异步驱动完整完成。CM-02分别完成四家即时协议，不以尚未到期的CM-03门禁卡住局部提交。

视频音轨／OCR必检覆盖需落实；独立音频上传、直播、文档提取及完整人工后台不进入首版。人工裁决／重新送审的服务接缝保留，不重复建立业务UI。所有“待讨论”旧字样以已确认范围与本节决定为准；未来确需扩大／降低范围再由用户决定。

### 8.9 七项审计闭环与新增验收

| 审计缺口 | 本次计划决定 | 必须补入的实际验收 |
|---|---|---|
| A-01 旧任务只按可变profile恢复 | D-01不可变非秘钥配置与凭据版本引用 | CM-V13：提交后改profile／账号／策略／地域、换秘钥、缓存重建和Worker重启；原任务归属不变，缺旧版本明确失败 |
| A-02 提前回调与实际签名差异 | D-02通用Webhook接收记录＋领域待关联／有限补偿；逐家验证器 | CM-V14：早于提交响应、响应丢失、落库后派发崩溃、重复／乱序；Sightengine账号级签名／逐请求无签名、腾讯原始body与最终30片段补查 |
| A-03 子任务与终态不明确 | D-03父子记录和条件更新状态机 | CM-V15：视觉完成但音频未完成／失败、覆盖截断、重复终态、完成与取消／过期竞态、人工决定保护、删除后迟到通知不复活 |
| A-04 必接与Unsupported可混淆 | D-04四家逐入口矩阵与完成判据 | CM-V16：12个基础能力单元逐项有实现／协议消费者；必需能力Unsupported不能关闭，混合输入／分页／未知类别测试 |
| A-05 配置保护与现有框架未接线 | D-05引用配置＋默认受控文件解析，不改全局命令 | CM-V17：哨兵秘钥对config:show／cache文件／读取序列化／日志／错误链／payload逐项扫描；挂载缺失、权限和轮换反例 |
| A-06 并发／轮询／费用失控 | D-06复用限流与有限持久预算 | CM-V18：多Worker总限流／在途上限、未注册策略、重启计数不清零、租约／Unknown、恶意通知风暴、退避与终止边界 |
| A-07 批次倒置与旧范围表述 | D-07分阶段退出与范围统一 | CM-V19：CM-01基础消费者和CM-03异步恢复分别有记录；必需／可选／缺凭据／未验不混淆，三语安装示例与实现一致 |

本节关闭的是**计划欠缺**，CM-V13至CM-V19和全部功能尚未执行，不能写成已实现或实际验收通过。

## 9. 验收矩阵与完成定义

后续每批明确“骨架完成／实现完成／行为验收／真实效果验收”状态。以下是拟议最低矩阵，CM-00 根据最终范围给每项分配实际测试和公开入口；CM-V01至CM-V19按D-04区分共享测试与四家逐协议消费者，不以共享Manager测试代替逐家协议／能力验收，不能只靠同名搜索或编译通过关闭。

| 编号 | 验收项 | 必要正反例和证据 |
|---|---|---|
| CM-V01 | 外部自定义驱动必验 | 独立crate实现仅文本驱动及文本／图片／异步视频测试驱动，公开构造输入／结果／错误，经正式Provider注册和具名配置由Manager／门面调用；覆盖不支持能力和视频任务跨进程恢复，不能只测内部Driver或改内置URL |
| CM-V02 | 生命周期 | 默认／具名、同服务商多配置、未知驱动、无凭据、工厂失败后重试、实例复用、替换／失效与旧句柄、并发和多应用隔离 |
| CM-V03 | HTTP／Artisan／Worker | 真实 HTTP 请求、独立 Artisan 命令和队列 Worker，配置缓存前后、重启后均完成装配，不依赖父进程闭包 |
| CM-V04 | 文本／图片契约 | 空内容、Unicode／混合语言、类型／长度上限、URL／文件／流、实际 MIME、动图、非法输入、供应商必填字段及结果映射 |
| CM-V05 | 协议错误 | TLS 校验、401／403、429、5xx、超时／断连、无效 JSON、空结果、缺字段、错任务／错配置、不支持能力及部分覆盖不得产生 Allow |
| CM-V06 | 异步媒体 | 提交／查询、结果分页、任务失败、长时间 Pending、取消能力、无音轨、多轨、时间戳／帧／字幕、覆盖不足与资源限制 |
| CM-V07 | 并发与恢复 | 重复／乱序／伪造／过期回调、重放、轮询竞态、Worker 重启、提交结果未知、队列丢失补偿、内容替换、旧审核与人工决定保护 |
| CM-V08 | 数据存储 | 异步编排按D-03持久化，按项目当前三库验收规则执行正式迁移、并发条件更新、短事务／锁、失败回滚与重试；不用纯内存 mock 代替持久化行为 |
| CM-V09 | 访问和清理 | 私有素材不可绕过状态访问、签名 URL 失效、SSRF／重定向、大小／解析预算、日志脱敏、任务／临时文件／进程清理 |
| CM-V10 | 文档与安装 | 三语可编译公开用法、配置缓存、外部驱动示例、安装／重复安装不覆盖自定义配置、包发现及默认应用不强依赖可选服务 |
| CM-V11 | 业务效果与费用 | 同一标注集按语言／类别统计漏检、误判、人工复核比例；记录样本量和适用范围、p50／p95、任务耗时、限流恢复、并发及实测费用，不编造统一准确率 |
| CM-V12 | 工程门禁 | 按项目最低支持 Rust 1.95.0（基线提交 `6d5d67648`）执行相关测试、fmt 和严格 workspace Clippy。上游 fixture 用于补充协议用例，验收记录须包含本项目实际执行结果 |

模拟验收可验证协议、结果映射和故障闭环，但不能证明真实模型识别、供应商配额／费用／权限或生产投递。无凭据时把这些列为真实环境未验项；用户若日后授权按模拟范围交付，明确记录范围，不将准确率或全模态覆盖一并计通过。

未来证据建议统一放在 `.agents/project/audits/content-moderation/`，本轮不创建空验收账本。构建、隔离消费应用、日志等临时材料按项目要求放 `target/tmp/`，子进程继承项目内 `TMPDIR` 和独占 `CARGO_TARGET_DIR`；保留正常增量缓存，磁盘停线按规范执行。

## 10. 实施批次

| 批次 | 目标与交付 | 前置／退出条件 | 当前状态 |
|---|---|---|---|
| CM-00 | 按已确认四家与架构落实公开签名、D-04逐家API／能力映射、D-03审核状态／存储与D-05凭据接线及验收清单；补齐实际部署参数 | 不得重新改成二选一或跳过Hive；没有新增范围不再要求用户逐项批准技术细节 | 工程核对中，见[已核对的协议和公共接缝](../audits/content-moderation/README.md#protocols) |
| CM-01 | 可选包、配置／Provider、Manager／外部自定义驱动接缝、模拟后端与任务句柄序列化 | CM-00工程契约落实；基础独立消费者、应用隔离、HTTP／Artisan／Worker装配与配置缓存通过；持久异步恢复留CM-03，骨架不计完整实现 | 本地底座通过，见[工程核对和外部消费者](../audits/content-moderation/README.md#external-drivers) |
| CM-02 | 阿里云、腾讯云、Sightengine、Hive四家的文本／图片协议、分类／证据映射、错误与覆盖检查；可按上述顺序分CM-02A／B／C／D提交 | CM-01；真实 HTTP 协议模拟、公开入口及关键反例通过；真实供应商另记 | 四家的 8 条文本／图片协议本地门通过，见[复验](../audits/content-moderation/four-provider-recheck.md)。[阿里云通用文本](../audits/content-moderation/README.md#aliyun-text)、[阿里云私有图片](../audits/content-moderation/README.md#aliyun-image)、[腾讯云标准文本](../audits/content-moderation/README.md#tencent-text)、[标准图片](../audits/content-moderation/README.md#tencent-image)、[Sightengine 文本](../audits/content-moderation/README.md#sightengine-text)、[Sightengine 图片](../audits/content-moderation/README.md#sightengine-image)、[Hive V2 文本](../audits/content-moderation/README.md#hive-text)、[视觉图片](../audits/content-moderation/README.md#hive-image)和[OCR](../audits/content-moderation/README.md#hive-ocr)本地通过 |
| CM-03 | 四家必接后端分别完成视频任务、私有对象送审、查询／回调、模态覆盖、D-01至D-06持久化／配置绑定／接收补偿／状态聚合／限流与业务发布接缝 | CM-02、Webhook接收WH-03可复用门禁与D-03存储落实；CM-V13至CM-V18和自定义异步跨进程恢复、实际数据库验收通过 | 进行中，[阿里云点播提交与查单](../audits/content-moderation/README.md#aliyun-video)、[腾讯云点播提交、查单及取消](../audits/content-moderation/README.md#tencent-video)和[Sightengine 点播提交、查单及停止](../audits/content-moderation/README.md#sightengine-video)已通过本地协议验收，持久化和回调继续分批验收 |
| CM-04 | 对阿里云、腾讯云、Sightengine、Hive分别验收业务样本效果、时延、费用和实际部署场景 | 授权账号、受控样本及预算就绪；按验收范围收尾，未验项保留 | [隔离账号、样本与预算待就绪](../audits/content-moderation/four-provider-recheck.md#真实验收的前置条件) |
| CM-05 | 必接四家后端之外的额外供应商、本地文本预检、自托管、ClamAV／PII／哈希等 | 分项需求和收益确认后单独实施，不作为首版默认依赖 | 条件性后续 |

实现批次每次同步相关三语用法及验收记录、核对本批差异、本地提交、不推送，清理自建临时产物。计划、接口定稿、编译通过或模拟任务成功均不能代替全部约定能力完成。

## 11. 已确认默认方案与实施时补充参数

用户已选择“其余按照建议”，以下采用此前建议默认值，不再把相同架构选项留作等待确认。具体账户、预算和业务数值没有从对话获得，接手者通过实际配置／使用方补齐，不能编造或把技术细节全部转成审批。

| 议题 | 已采用方向 | 实施时核对的细节与边界 |
|---|---|---|
| 首版场景 | 文本、头像／图片、点播视频；视频音轨与OCR纳入覆盖核对 | 评论／私信按应用策略发布；直播、独立音频上传及文档内容提取不默认进入首版 |
| 分类与语言 | 基于样本，保留供应商类别／分数，按业务策略裁决，不承诺全语种全风险 | 获取实际语言、必检类别、OCR／音轨覆盖、类别阈值；未提供业务值时不捏造生产默认保证 |
| 服务商 | 阿里云、腾讯云、Sightengine、Hive都接入，国内／海外各两家 | 各家账号、开通／合同、目标地区、API代际、套餐及测试条件；不能据缺凭据省略驱动实现 |
| 发布策略 | 未完成／失败保持待审，Review交人工，不静默降级 | 同步等待预算、任务期限、应用人工复核／通知／申诉对接；不开发完整后台作为首版依赖 |
| 包与接口 | 独立可选包、Moderation门面、ModerationManager、Provider与可扩展强类型异步能力契约 | CM-00核定具体Rust签名与能力trait／描述方式，沿用本项目结构，避免新插件引擎 |
| 通用编排 | 最小任务／状态协调与持久化接缝，业务服务负责发布 | 按D-03建立最小领域记录／必要包迁移，不强绑业务表；D-02已选择领域记录＋有限恢复扫描，默认不建设通用outbox |
| 媒体处理 | 优先供应商原生审核，显式记录采样／缺失，避免本地重造 | 动图、多帧、字幕／OCR／音轨覆盖及格式上限；不自动新增FFmpeg／OpenCV／模型运行时 |
| 质量目标 | 分类别样本验证、单家结果可追溯 | 实测漏检／误判、人工复核量、p95、并发、费用；具体容量／质量门槛按业务负载补齐 |
| 隐私与部署 | 私有隔离、最小授权、有限留存、显式按区域／场景选择profile | 数据地域、证据访问／删除期限、D-01版本化配置与D-05凭据引用；不默认跨区转发或四家并发检测 |
| 可选安全项 | 病毒扫描、PII、哈希、自托管及额外供应商单列后续 | 只有后续明确需要才引入新增服务／模型；不拿可选后续阻塞四家首版收尾 |

## 12. 交给后续 agent 的接续要求

1. 当前只完成**计划记录**。四家、通用Webhook复用与方案方向现已确认，等待用户安排开发；不因发现本文件或 todo 条目就自动进入 CM-01。
2. 接手先确认用户后续决定，刷新固定源码／API／许可和现有实现；复查工作区与其他对话在途改动。不要重开已完成模块或覆盖无关 WIP。
3. 优先保留本计划列出的复用点；不能仅实现一个 `extend` 方法就宣布外部驱动可用，必须通过独立 crate 和正式消费者。
4. 实施中发现与已确认方案有实质差异时更新本文件的决定、批次和验收映射，保留调研日期、采用／未采用理由及未验证范围。特别区分检测服务、文件扫描、发布业务和模型职责。
5. 不自动启用或安装 Python／PHP／GPU／FFmpeg／ClamAV／HMA 服务，不获取或传播敏感测试素材，不调用付费供应商；按后续核定范围实施。
6. 最终报告按实际完成、失败、模拟覆盖、真实未验分别说明；只提交本任务已验源码／测试／文档到本地 Git，不推送、不发布、不操作正式环境。

## 13. 本次计划落盘验收

- 初次落盘仅新增本计划及 todo 接续入口；后续补记国内双平台与海外调研；本次按用户确认更新为阿里云＋腾讯云＋Sightengine＋Hive和已采用默认方案，同步批次／矩阵。历次均未新增模块、依赖、配置、迁移、审核任务或供应商调用。
- 本次用户授权补充调研后，已将七项审计问题按D-01至D-07作出决定，新增逐家能力矩阵、状态机和CM-V13至CM-V19，修正批次依赖与旧范围措辞；仍无业务实现；随后用户要求独立Webhook完整扩展，本次同步接收包复用／职责及依赖边界。
- 执行文档相对文件链接、需求／调研／批次／决定与验收映射覆盖、既有待办保留及 `git diff --check` 检查；不为纯计划文档执行无关 Rust 构建。
- 外链为本对话调研来源；部分 GitHub HTML 页面抓取受限时通过 GitHub API／固定提交 raw 源码补查，不能把抓取成功记成运行验收。
