# 03-01 本地文件系统与公共磁盘

## 临时本地链接的磁盘归属 {#storage-signed-disk-owner}

2026-12-26 从 `632732bad` 接续。固定 Laravel Rust v0.3.0 在签发本地临时链接前核对当前应用中登记的具名磁盘实例。OpenRust 对 `mount` 已有该校验，旧式 `serve` 则直接使用当前应用的命名路由。修复前，Windows 隔离用例在另一个应用中使用旧式 `serve` 磁盘句柄时未得到预期拒绝。两条内置路径现共用实例校验，复用管理器的既有缓存查询。显式挂载仍核对嵌套路径，旧式 `serve` 继续使用相对签名。 [固定 Laravel Rust 链接签发](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/storage/web.rs) · [固定挂载归属查询](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/storage.rs#L110-L123)

Windows x64、Rust 1.99.0，构建守卫 `artisan-db-sqlsrv` 中运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test urls --test filesystem_local --test filesystem_custom`。签名 URL 10 项、本地文件系统 8 项和外部驱动 6 项通过。两个实际应用验证同名盘隔离、并发首次解析取得同一实例、`forget_disk` 后已创建的待执行请求和旧句柄被拒绝。冻结时间创建 60 秒上传与下载链接，推进 10 秒后等待，两种链接均保留原到期秒，随后通过应用 HTTP 的 PUT 写入和 GET 读回。现有 TCP 路由、签名方法和路径编码回归沿用实际请求验证。

外部驱动回归的夹具委托给本地磁盘。Windows 本地 ACL 路径返回 `UnsupportedOperation`，用例现明确断言该结果。Unix 仍断言设置成功并回读可见性。现有 S3 和其他平台的制品组合继续按集中验收执行。

框架库和三个测试目标的严格 Clippy、全仓 879 个 Cargo 目标格式、三语正文和差异空白检查通过。

## LR-04 读穿回填与报告（待验）

对照 7837d40d8 http/src/storage/disk.rs:158、337。默认回填写入失败改用 crate::report；严格模式直接返回错误。读穿盘 get_with_limit 检查元数据并继续逐块限量。暂存与替身共用基础目录下的 target/tmp。待验证异常处理器、暂存失败及清理、超限、范围请求和 HEAD 不回填。

## LR-04 挂载归属与有效期（待验）

对照 7837d40d8 http/src/storage/web.rs 的 require_registered_mount 和临时链接入口。原生本地挂载在生成公开、签名下载与上传地址前核对应用缓存或替身实例；磁盘初始化保持串行，归属检查只读 OnceLock。Disk 两个临时链接方法改为同步捕获截止时间并返回 Send future。待验跨应用同名盘、forget_disk 后旧句柄、嵌套路径、并发首次解析、延迟 await 和真实 HTTP 上传下载。

## LR-04 独立管理器与读穿盘（待验）

对照 7837d40d8 的 http/src/storage.rs:54 和 storage/disk.rs:521。StorageManager::new 使用配置快照创建独立 FilesystemManager；读穿盘内 copy 和 move_to 从备用盘直接写入主盘目标，主盘命中时沿用本地重命名等优化。待实际消费者验证相对目录、实例隔离、无效配置、原路径无回填、同一对象别名、目标写入失败和备用副本清理。

核对固定 Laravel 13.x 的[配置、本地驱动、公共磁盘和磁盘实例](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/filesystem.md#configuration)、[磁盘管理器](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Filesystem/FilesystemManager.php)、[适配器](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Filesystem/FilesystemAdapter.php)、[适配器测试](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/tests/Filesystem/FilesystemAdapterTest.php)、[storage:link](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/StorageLinkCommand.php) 和 [storage:unlink](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/StorageUnlinkCommand.php)。参考固定  的单例装配，服务绑定在当前应用容器。核对旧版 `6d1a8192` 的 `src/filesystem.rs`、`src/config/storage.rs` 及 `tests/server/storage/{driver_contract,http}.rs`，提取按目录句柄逐段打开、可见性模式、暂存后发布和失败不覆盖旧内容的行为。

- 接通 `Storage`、`FilesystemServiceProvider`、`FilesystemManager` 与本地适配器。支持默认、具名及按需磁盘，缓存按应用隔离，`forgetDisk` 后重新解析。读取、写入、流、存在性、删除、路径和可见性可用。默认读写失败回退至 `None` 或 `false`，可配置 `throw` 和 `report`。路径校验失败会直接返回错误。
- Unix 使用目录句柄与已锁定的 rustix 版本，拒绝越界、遍历符号链接和读取多硬链接文件。流写入完成后以同目录重命名发布。源错误或发布前取消保留旧内容，发布操作已发出后取消仍可能完成。Windows 读写采用受限目录和系统 ACL，显式可见性与 Windows 实机验收保留为后续事项。
- `storage:link` 支持 `--relative` 和 `--force`。`storage:unlink` 只处理配置中的有效符号链接，遵循 Laravel 对悬空链接的跳过行为。原有直接挂载仍按 URL 路径和注册顺序工作，Unix 磁盘挂载按文件和目录模式过滤私有内容。
- Rust 用异步读取器、类型化配置及 `Result` 表达 PHP 资源、配置数组和异常。保留严格路径校验及原子发布。磁盘自定义权限映射、通用目录与元数据 API、S3、上传下载与签名临时 URL 仍有后续范围。

## 验收

macOS arm64、Rust 1.94.0。隔离副本位于 `/private/tmp/openrust-03-01.qtGwlV/app-under-test`，以 02-09 候选为底，按本批变更合入共享框架文件。

- `cargo +1.94.0 fmt --all --check`、`cargo +1.94.0 test --workspace --locked --offline`、`cargo +1.94.0 clippy --workspace --all-targets --locked --offline -- -D warnings` 通过。374 项通过，其中 5 项为本批新增回归，覆盖命名解析、应用隔离、真实流、失败和取消、Unix 权限与越界、真实 HTTP 和 Artisan。真实 MySQL 未在本批复跑。
- 实际主程序在隔离目录启动。GET 和 HEAD 请求均命中二级公开挂载，私有文件、默认私有磁盘和错误 URL 返回 404。实际 `./artisan storage:link --relative`、`./artisan storage:unlink` 和 `./artisan inspire` 退出码均为 0。子进程回归还验证普通文件碰撞、已有及悬空符号链接、强制重建和自定义目录。
- 三语 Rust 示例逐一编译，在真实应用 Kernel 的请求作用域内写盘及回读。`npm run build`、12 项常规浏览器组合及 6 项文件系统正文和侧栏检查通过。工作区锁定依赖解析与 `git diff --check` 通过。

下一批为 03-03 S3 磁盘，依赖本批的磁盘管理器和适配器契约，并需要隔离的 S3 兼容服务。

## 本地磁盘目录操作

对照固定 Laravel [Directories](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/filesystem.md#directories)及[适配器目录入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Filesystem/FilesystemAdapter.php#L926)。旧版没有对应业务目录接口，暂存清理已有区分目录条目和符号链接的做法。本批复用当前本地磁盘的目录句柄、路径校验和目录可见性。

- `files`、`allFiles`、`directories`、`allDirectories` 输出磁盘相对路径。`None` 或空字符串表示查询根目录，缺失目录返回空列表。文件列表按路径排序，目录列表保留驱动遍历顺序。只列出可由该 API 表达的路径，跳过符号链接、非普通条目和临时写入项。
- `makeDirectory` 递归创建父目录并应用目录可见性。`deleteDirectory` 递归删除指定目录，目标缺失可重复调用。两者要求具名相对路径，写入和删除沿用 `throw` 与 `report`。Unix 实测跳过目录链接，递归删除不影响链接目标。默认盘 Facade 和具名磁盘共用实现。S3 目录入口仍待单独接入。
- 隔离基线 `592bfce77`。PHP 8.5.12 执行固定 Laravel 和 Flysystem 3.25.1 对照，验证浅层及递归目录列表、排序、创建和幂等删除。六项本地文件系统测试通过，其中实际 HTTP 请求验证六个 Facade 目录方法。实际 Artisan 子进程验证 `storage:link` 和 `storage:unlink`。
- 三语共用示例、`./artisan inspire`、变更文件格式、严格 Clippy、三语站点与 18 项浏览器检查通过。全仓格式仍仅报告既有 Sanctum 排版差异。Windows 实机留待发布前统一复核。03-01 接续文件元数据。
- PHP 容器已回收。清理本批 3.5 GiB Cargo 产物及站点缓存后，卷可用 60.96 GB（56.78 GiB），周额度剩余 71%。证据目录为 `/private/tmp/openrust-03-01-directories.IGIfj8dI`。

## 本地文件元数据

对照固定 Laravel [File Metadata](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/filesystem.md#file-metadata)和[适配器元数据入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Filesystem/FilesystemAdapter.php#L673)。旧版 `stat` 通过 OpenDAL 获取对象元数据，本批沿用已上线的本地目录句柄和常规文件校验。

- `size` 返回字节数，`lastModified` 用 `SystemTime` 对应 Laravel 的 Unix 时间戳。缺失或读取失败直接返回错误。`mimeType` 和 `checksum` 沿用 `throw` 与 `report`，失败时的 PHP false 在 Rust 用 `None` 表达。默认盘 Facade 与具名磁盘共用入口。
- PHP 本地驱动以 Fileinfo 检测 MIME。Rust 读最多 8 KiB 识别签名，回退到扩展名及 `application/octet-stream`。校验和使用固定缓冲区逐块读取，默认 MD5，`checksumWith::<D>` 以类型参数对应 Laravel 的 `checksum_algo`。软链接、硬链接和目录按本地常规文件边界处理。S3 元数据待专项接入。
- 隔离基线 `7b29e9da9`。PHP 8.5.12 实际运行固定 Laravel 和 Flysystem 3.25.1 对照。八项本地文件系统测试通过，覆盖 600,000 字节校验和、时间与文件句柄、签名覆盖扩展名、缺失及链接错误。实际 HTTP 验证默认盘 Facade 元数据。Artisan 子进程回归验证 `storage:link` 和 `storage:unlink`。
- 三语共用示例、`./artisan inspire`、变更文件格式、严格 Clippy、三语站点和 18 项浏览器检查通过。全仓格式仍仅报告既有 Sanctum 排版差异。03-01 接续自定义 Unix 可见性模式及整单元复核。
- PHP 容器已回收。清理本批 3.5 GiB Cargo 产物及站点缓存后，卷可用 60.91 GB（56.73 GiB），周额度剩余 71%。证据目录为 `/private/tmp/openrust-03-01-metadata.UCflKrn6`。

## 自定义 Unix 可见性模式

对照固定 Laravel 的[本地驱动装配与权限表](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Filesystem/FilesystemManager.php#L168)和 [File Visibility](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/filesystem.md#file-visibility)。旧版以目录句柄和 `fchmod` 写入固定权限，本批复用当前句柄及原子发布路径。

- 具名磁盘支持 `permissions.file.{public,private}` 及 `permissions.dir.{public,private}`，各项独立覆盖默认值。按需磁盘通过 `LocalPermissions` 和 `buildWithPermissions` 配置。模式只接受 Unix 的九个读写执行权限位，其他平台沿用现有 ACL。
- 新建根目录和子目录按配置应用对应模式，不重新设置既有目录。文件原子写入和 `setVisibility` 使用同一权限表。`getVisibility` 优先识别精确映射，再按原有的公共读位判断外部创建的文件。同一模式同时映射到两种可见性时，按私有模式处理。
- `Route::staticDisk` 使用同一权限表，在现有 Unix 公共读与目录遍历检查之外拒绝私有模式。实际 HTTP 验证自定义公开文件可访问，即使私有文件和目录具备公共读或遍历位也返回 404。

## 03-01 整单元验收

隔离基线 `8844f3fc3`。固定 Laravel 和 Flysystem 3.25.1 在 PHP 8.5.12 进程中通过目录权限、公开写入、可见性切换及回读对照。macOS arm64 实际模式验证默认与自定义值、根目录、父目录、读写及配置边界。

| 计划行为 | 工具与验收结果 |
| --- | --- |
| Local／public 文件读写、流式传输和磁盘作用域 | 九项 `filesystem_local` 通过，覆盖具名及按需磁盘、文件流、取消与失败后内容保留、两个独立应用和实际 HTTP。 |
| 可见性、目录、元数据和路径边界 | 上述用例验证自定义与默认模式、递归目录操作、元数据、软硬链接及暂存过滤。三项 `startup` 的 `public_mount` 回归验证注册顺序、应用配置、GET／HEAD 和条件请求。 |
| 实际 Artisan | `cargo test --test storage` 的真实子进程验证 `storage:link`、`storage:unlink`、相对链接、强制重建及保留普通文件。实际 `./artisan inspire` 正常。 |

三语共用示例、变更文件格式、严格 Clippy、三语站点及 18 项浏览器检查通过。全仓格式仍报告既有 Sanctum 排版差异。Windows 实机和其他平台留待发布前统一复核，S3 的目录与元数据留待专项接入。03-01 核心闭合。

PHP 容器及本批 3.7 GiB Cargo 产物和站点缓存已清理，卷可用 60.89 GB（56.71 GiB），周额度剩余 71%。证据目录为 `/private/tmp/openrust-03-01-permissions.gdnALXsy`。

## 网站静态目录统一为 web 磁盘（2026-11-19）

- 按用户确认的命名，在应用 `config/filesystems.rs` 增加 `web` 本地公开磁盘，默认根目录为 `public`、URL 为 `/`。根目录和前缀分别沿用 `APP_PUBLIC_PATH`、`APP_PUBLIC_URL_PREFIX`。移除 `app.public_url_prefix` 和 `Route::staticPublic`，默认 Web 路由依次调用 `staticDisk("web")`、`staticDisk("public")`。
- 应用启动以 `filesystems.disks.web.root` 设置 `publicPath()`，没有该磁盘时沿用 `app.public_path`。启动前 `usePublicPath` 覆盖同步到 `web.root`。Web 磁盘复用现有公开磁盘权限及链接检查。静态挂载顺序和应用路由优先级延续原有机制。
- 实现前只读核对本地 `openrust-v0.x`，其中没有 `staticPublic`、`staticDisk` 或 `public_url_prefix` 对应入口。本批复用当前公开磁盘实现。这是用户指定的 OpenRust 网站文件挂载扩展，Laravel 本地磁盘 `serve` 的签名下载与上传机制继续使用原实现。
- Rust 1.94.0 实际执行 `cargo test --locked --offline --test startup public_mount`（3 项）、`--test configuration application_configuration_loads_all_sections_and_typed_overrides -- --exact`（1 项）、`--test rebinding_lifecycle`（4 项）和 `--test storage`（1 项），均通过。覆盖 GET／HEAD／条件请求、配置目录和 URL、自定义磁盘根目录、启动前路径覆盖、同源 URL 验证、符号链接回退、两应用的真实 HTTP 和配置重绑定，以及 Artisan 创建／重建／移除存储链接。
- 三语文档构建及 `/`、`/docs/` 共 12 项浏览器检查通过，工作区格式检查通过。共享工作树含其他批次 WIP，改动保留在工作区，未暂存或提交。
- 全工作区全目标严格 Clippy 被共享工作树的并行 ViewData／ViewValue 迁移阻断，报错涉及 `mail_notifications`、`pagination` 和 `view_native_values` 测试。该结果不计作本批全仓通过。
- 本批使用共享 Cargo 缓存与文档站构建目录，保留这些仍在使用的共享产物。本批临时格式日志清理后，卷可用空间约 47 GiB，未删除数据库或卷。
- 最终定向严格 Clippy 通过，执行范围为框架库，以及应用 main、startup、configuration、rebinding_lifecycle、storage。随后全工作区格式检查通过，差异空白检查通过。

### 提交前复验

- 本次提交前，以已提交主线 `7720f142e` 的独立源码快照叠加本批文件，Cargo 产物使用快照专属目录。9 项相关测试、工作区全目标严格 Clippy 和全仓格式检查均通过，排除了共享工作树并行视图 WIP 对验收的影响。
- 将 `APP_PUBLIC_PATH` 的默认值集中在 `config/app.rs`，明确为 `public`，文件系统配置直接复用。复核发现显式空值会在目录拼接后落到应用根目录，现于配置加载时拒绝空字符串及全空白值，并在配置回归中验证。
- 最终三语配置、文件存储及路由文档已补齐默认值、覆盖方式、挂载顺序、公开权限与符号链接回退。三语站点重建和两种部署路径的 12 项浏览器检查通过。
- 当次授权为检查、修复并本地提交本批变更。

### 统一本地公开磁盘的默认 URL（2026-11-19）

- 按用户要求统一网站和公开存储磁盘的配置，`web.url` 未设置覆盖值时使用 `app.url`，`public.url` 使用 `app.url` 加 `/storage`。两者仍支持显式配置相对 URL 或同源绝对 URL，静态挂载使用其路径部分。
- Rust 1.94.0 配置测试和三项 `public_mount` 回归通过。补充 `APP_URL=https://example.test/site/` 场景，验证网站和公开存储的完整文件 URL，以及 `/site`、`/site/storage` 的 HTTP 文件响应。保留显式 `APP_PUBLIC_URL_PREFIX` 覆盖的用例。
- 本批应用二进制和受影响测试的严格 Clippy、全仓格式及差异空白检查通过。英文、简体和繁体的配置、文件存储和路由文档同步，站点构建及两种部署路径共 12 项浏览器检查通过。本批使用的浏览器依赖目录已清理，共享 Cargo 和站点目录保留。

### 统一文件系统环境变量命名（2026-11-19）

- 按用户要求将 `APP_PUBLIC_URL_PREFIX` 改为 `FILESYSTEM_WEB_URL`，`PUBLIC_STORAGE_ROOT` 改为 `FILESYSTEM_PUBLIC_ROOT`，`PUBLIC_STORAGE_URL` 改为 `FILESYSTEM_PUBLIC_URL`。配置直接读取新名称，旧名称不再作为覆盖入口。网站根目录继续使用 `APP_PUBLIC_PATH`，缺省为 `public`。
- 同步应用配置、测试、三语配置和文件存储文档，在 `.env.example` 增加注释示例。新 URL 变量接受完整 URL，也支持本地挂载已有的相对路径规则。
- Rust 1.94.0 的配置、实际 Artisan 存储命令、存储路径与 HTTP 静态挂载共 9 项测试通过。配置用例验证三个新变量同时覆盖两个磁盘，HTTP 用例覆盖相对 URL、同源绝对 URL、跨源拒绝和默认 URL。定向严格 Clippy、全仓格式及差异空白检查通过。三语站点构建和两种部署路径共 12 项浏览器检查通过。
- `tests/storage_paths.rs` 含其他批次的 Windows 与引号改动，本批仅提交环境变量名称替换，其余工作区改动保留。

### 私有磁盘根目录环境变量（2026-11-19）

- 按用户要求增加 `FILESYSTEM_LOCAL_ROOT`，对应 `filesystems.disks.local.root`，沿用 `FILESYSTEM_PUBLIC_ROOT` 的解析规则：相对路径基于应用根目录，绝对路径直接使用。未设置时继续使用存储根目录下的 `app/private`，跟随 `APP_STORAGE_PATH`。同步配置注释、环境变量示例及三语配置和文件存储文档。
- 只读核对旧版 `openrust-v0.x/vendor/openrust-framework/src/filesystem.rs` 的本地驱动根目录处理；本批沿用当前配置层和公共磁盘环境变量机制，不修改驱动或 HTTP／Artisan 契约。
- Rust 1.94.0 执行 `cargo test --locked --offline --test configuration --test storage_paths`，5 项通过，覆盖默认值、相对与绝对覆盖，以及存储根目录覆盖优先级。应用 main 和上述测试的定向严格 Clippy、全仓格式及差异空白检查通过。未执行全工作区 Clippy、数据库或独立 HTTP／Artisan 验收。
- 三语站点构建及 `/`、`/docs/` 的 12 项浏览器检查通过。清理本批浏览器依赖临时目录（文件合计约 18.2 MiB），当前卷可用约 44.37 GiB；保留共享构建目录及其他协作者改动。

### 网站磁盘根目录环境变量（2026-11-19）

- 按用户要求增加 `FILESYSTEM_WEB_ROOT`，优先于 `APP_PUBLIC_PATH`，未配置时默认仍为 `app.public_path`（缺省 `public`）。相对路径基于应用根目录，绝对路径直接使用；空字符串及全空白值在加载配置时拒绝。网站磁盘、应用 `publicPath()` 与默认 `storage:link` 链接位置采用同一目录，启动前 `usePublicPath()` 仍优先覆盖网站磁盘。
- 沿用前批核对的旧版本地驱动路径处理和当前 `web` 磁盘装配机制，仅在应用配置层增加用户指定的环境变量；同步示例及三语配置、文件存储正文。
- Rust 1.94.0：配置和存储路径 5 项、`startup public_mount` 3 项、实际 Artisan 存储命令 1 项，共 9 项通过。覆盖默认回退、相对／绝对覆盖、空值拒绝、链接配置、HTTP 文件内容、`publicPath()` 和显式路径覆盖优先级。首次 HTTP 测试暴露 macOS `/var` 与 `/private/var` 路径别名的预期差异，绝对路径夹具改为明确的规范路径后复验通过。
- 应用 main 与上述测试的定向严格 Clippy、全仓格式和差异空白检查通过；未运行全工作区 Clippy 或数据库测试。三语站点构建及两种部署路径的 12 项浏览器检查通过。
- 已清理本批浏览器依赖临时目录（文件合计约 18.2 MiB），当前卷可用约 44.36 GiB；保留共享产物及其他协作者改动。
