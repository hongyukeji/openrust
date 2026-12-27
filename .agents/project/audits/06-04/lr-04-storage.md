# LR-04 文件存储

## 2026-12-28 假磁盘的上传和应用隔离 {#fake-disk-http-consumer}

候选 `16b3311bd` 在 Windows x64、Rust 1.99.0 下经 `artisan-db-sqlsrv` 运行隔离的 `storage_fake_probe`。从 HTTP 内核接收 multipart 上传，再经公开挂载取回原字节。应用真实目录无写入，第二应用访问同一路径返回 404。两次安装同名替身后，旧句柄仍能读取原目录，新替身保持隔离。读穿盘替换后无法读到真实备用文件。未挂载替身可生成地址，HTTP 访问该地址返回 404。

同时核对未知磁盘、首次公开解析后拒绝安装、存在与内容断言，以及错误内容触发断言失败。日志为候选目录的 `windows-storage-fake.log`，独立消费者源码为 `target/tmp/fixed-delta-close/fake-disk-probe.rs`。托管存储和其他目标平台继续按发布组合实测。 [固定假磁盘入口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/http/src/storage/testing.rs)

## 2026-12-28 托管磁盘的本机协议消费者 {#managed-disk-local-s3}

候选 `16b3311bd` 在 Windows x64、Rust 1.99.0 下开启框架 `s3` feature，复用包的 S3 夹具启动实际 SeaweedFS 3.85。服务容器采用固定摘要 `sha256:49312939c00c01e5ee6afbd7d728b18027821d3764c35a797a72acd4fdf3296a`，只在回环发布临时端口。测试通过 `StorageManager::new`、`default_disk` 和 `build` 核对默认盘和动态盘，写入后分别从 SDK 和框架读回实际对象。未签名读取返回 403，签名下载和上传真实成功，并读回上传字节。未设公开地址和非法公开地址均被拒绝，合法公开地址保留前缀并编码空格。夹具和测试桶已回收。日志为候选目录的 `windows-managed-s3-isolated.log`，临时消费者源码为 `target/tmp/fixed-delta-close/managed-s3-probe.rs`。 [SeaweedFS S3 接口](https://github.com/seaweedfs/seaweedfs/blob/3.85/weed/command/s3.go)

托管配置在 `16b3311bd` 与留存 `5af36abe7` 的 Docker 制品均通过。实际 `config:show`、`config:cache` 与 `config:clear` 验证两个托管桶、默认盘、地区、公开地址、测试凭据、非法 JSON 和缓存恢复，轻量预设保留原配置的本地默认盘。日志为 `managed-cloud-candidate.log` 和 `managed-cloud-baseline.log`。生产托管桶的 IAM、TLS、区域和实际账号仍按外部条件跟踪。

## 2026-12-18 私有签名文件

`be593279a` 在 macOS 运行 `openrust-framework --test urls private_`，显式 `mount` 和旧 `serve` 共 2 项通过。真实 HTTP 上传、下载与磁盘文件名一致，保留空格、加号、百分号、问号、与号、井号和字面量 `%2F`，并核对错误方法、过期、超限和中断。显式挂载返回 `sandbox; default-src 'none'` 和 `nosniff`，旧入口保留原有 CSP。Windows 文件名分支待实机复验。

## 2026-12-18 自定义驱动枚举

macOS 上 `openrust-framework --test filesystem_custom` 默认与 `--features redis,s3` 各 5 项通过。`native_listing_pulls_pages_on_demand_and_preserves_legacy_drivers` 经应用注册外部驱动，验证四个原生枚举入口、路径规范化、首次读取前零请求、提前丢弃只取第一页、第二页错误类型及流终止。未覆盖 `list_entries` 的旧驱动从真实本地目录返回文件和目录，区分递归与非递归。分页由测试驱动模拟。共享夹具另通过 `openrust --features sms --test driver_extensions_app` 严格 Clippy。

## 2026-12-18 自定义流、跨盘移动与回填

macOS、Rust 1.100.0，`openrust-framework --test filesystem_custom --test filesystem_local --test urls` 共 26 项通过。自定义驱动给同一文件报告过长或过短的长度。`Disk::read_stream`、跨盘移动和读穿回填均返回对应的 `UnexpectedEof` 或 `InvalidData`；失败移动保留源和已有目标文件，错误回填不尝试发布，暂存目录为空。对有效备用文件，主盘拒写时默认回填报告错误并返回原内容，强制回填则透出后端错误；目标拒写的跨盘移动同样保留源文件。

经应用 HTTP 内核发出 Range 请求：可满足的短范围正常返回 206 和正确字节，过短的后端流在 206 后传递正文错误。读穿范围请求只返回选中范围，主盘保存完整备用文件。

读穿盘的 `get_with_limit` 将上限传到实际打开文件的磁盘，在读取正文和创建暂存文件前核对长度。原实现虽然返回 `TooLarge`，却已创建暂存目录并尝试回填。回归验证超限返回带原上限的 `TooLarge`，不创建暂存目录、不尝试写主盘、不产生回填错误报告；恰好等于上限仍按既定规则回填。默认与 `redis,s3` 各 26 项存储和 URL 测试通过，工作区严格 Clippy 通过。

## 2026-12-18 独立管理器与传输目标保护

`filesystem_local standalone_read_through_manager_protects_transfer_targets` 通过公开 `StorageManager::new` 在无应用作用域时构建两个相同磁盘配置、不同本地根目录的管理器。覆盖具名及按需读穿盘、循环配置拒绝、主盘优先、元数据及复制不回填、枚举只查主盘、同根别名拒绝复制到自身。嵌套读穿盘拒绝向移动后会被删除的备用盘对象写入，源和目标内容均保留；迁往独立根目录后清理两份源文件，缺失源文件保留已有目标。`redis,s3` 功能组合的文件系统和 URL 测试共 27 项通过，严格工作区 Clippy 通过。

## 实现与历史待验项

对照 7837d40d8 storage/disk.rs 的 EntryStream 和 storage/bucket.rs 的分页枚举。OpenRust 的自定义 Cloud 驱动仅提供 Vec 接口，新增 Filesystem::list_entries 默认方法保留现有实现，可选覆盖后按页返回目录项。原生 Disk 四个枚举入口接入，既有批量方法不变。待独立驱动分页、提前停止、递归与出错验收。

对照 7837d40d8 storage/web.rs 的 signed_request。本地签名 URL 传入原始磁盘路径，避免适配器和 RouteUrlGenerator::substitute 重复编码。受影响的旧链接需重签。tests/urls.rs 在临时 PUT 后检查真实文件名和字面量 %2F 的编码。未编译，待 HTTP 验证显式挂载及旧 serve 路径。

对照 7837d40d8 storage/web.rs 的 slice 和 storage/disk.rs 备用盘暂存。HTTP 分段流提前结束返回 UnexpectedEof。完整 read_stream 按元数据检查源流，提前结束或超长分别返回 UnexpectedEof、InvalidData，避免把错误内容从暂存文件回填主盘。待编译及自定义盘、跨盘移动、Range 读取和回填验收。

骨架启用私有 /storage/private/local 和公开 /storage，显式 FILESYSTEM_PUBLIC_URL 继续使用原静态或 CDN 地址。显式挂载签发与验证切换为 Absolute，要求唯一 signature、expires、operation，旧 serve 仍相对签名。旧链接需重发。待实际 HTTP 核对 Host、协议、代理、子目录部署、重叠挂载、静态盘和应用路由优先级。

显式本地 mount 接入路由注册、挂载校验、长前缀优先、子路径归属检查、公开下载和私有文件响应。上传和私有下载要求唯一 operation 与 expires，复用现有相对签名验证，旧 serve 保留。待核对上游 origin 签名、应用路由优先级、默认骨架切换和真实 HTTP 访问；未编译验收。

对照 7837d40d8 docs/filesystem.md 与 storage/web.rs，显式挂载独立检查路由冲突，应用路由和方法错误优先，其后选最长挂载前缀，再进入 fallback。签名操作要求唯一且有效的 expires，到期当秒仍有效。待实际 HTTP 验收缓存开关、同形动态路由、跨方法 405、嵌套挂载、重复及空到期参数、冻结时钟到期前后与旧 serve 路由。

对照 7837d40d8 的 http/storage.rs、storage/testing.rs、local.rs、web.rs，接入 storage::fake、StorageManager::fake、FakeDisk 和三种文件断言。独立消费者的当前验证范围见[假磁盘的上传和应用隔离](#fake-disk-http-consumer)。

自定义驱动的类型化读取复用 size、mime_type 和 last_modified，旧下载保留未知长度流。待用独立驱动验收可选元数据不支持、短流、Range 与权限错误。

Filesystems 默认配置、from_env、add_disk、into_value 与 S3Disk::from_env 已开发。骨架保留 web、本地根覆盖、存储链接、临时地址，通过 MANAGED_CLOUD_DISK_CONFIG 合并托管 S3 兼容桶。build 与具名盘共用配置序列化。固定版 LaravelCloudDisk 按品牌规范对应 ManagedCloudDisk，新增 DiskConfig::ManagedCloud，穷举匹配需加入分支。托管桶从 s3 改用 managed_cloud，需重建配置缓存；不配置公开地址时拒绝 url。 [本机配置与协议证据](#managed-disk-local-s3)

对照 7837d40d8 的 core/config/filesystems.rs、http/storage.rs、storage/disk.rs 与 web.rs，新增 ReadThroughDisk、Promotion 和 disk/build 解析。待实际消费者验证嵌套循环、主盘缺失与非缺失错误、三种回填策略、HTTP Range 完整回填、元数据与 URL 不回填、只列主盘、先删备用盘和跨盘移动目标保护。未编译、未验收。

开发中，未编译和验收。固定版 7837d40d8 的 crates/http/src/storage.rs、storage/disk.rs、storage/error.rs 和 tests/storage.rs 为依据。新增 storage 模块复用 FilesystemAdapter，提供默认盘和具名盘、Contents、put、get、get_with_limit、json、exists、missing、NotFound 和 TooLarge。读取按实际字节数限制，默认 8 MiB。原 Storage 门面继续保留。

新增 InvalidPath 与路径规范化、文件删除、目录创建/存在/删除、四种 EntryStream 列举入口。沿用本地 .storage-write- 暂存前缀和冒号限制。根目录仅允许列举。

对照固定版 storage/bucket.rs 和 local.rs，本地目录通过有界通道返回条目，S3 分页读取对象和公共前缀，支持目录标记和按前缀递归删除。旧门面仍收集列表，自定义盘仍基于 Vec。待验收提前取消、超过一页、空标记、同名文件、相邻前缀、根路径隔离、部分删除失败和旧门面排序。

已接入 ByteStream、ReadFile、Metadata、read_stream、write_stream、metadata、size、mime_type 和 last_modified。流元数据来自同一本地句柄或 S3 GET 响应，单独查询使用本地 metadata 或 S3 HEAD。写入复用暂存与分段上传，源流失败保留原错误。自定义盘缺少打开时的长度，read_stream 暂返回 UnsupportedOperation。

对照 storage/disk.rs、local.rs 和 s3.rs，接入 copy、move_to 和跨盘保留路径或改名操作。同根本地移动优先 rename，S3 同区域同端点且不超过 5 GiB 时尝试服务端复制，AccessDenied 和 NotImplemented 回退流式传输。待验收别名和硬链接、区域与端点差异、目标写入失败、源删除失败及大对象传输。

对照 storage/disk.rs 和 storage/web.rs 接入 put_file、put_file_as、url、temporary_url、temporary_upload_url 和 SignedRequest。复用已有上传读取、随机命名及本地和 S3 签名实现。待核对相对公开 URL 挂载检查、本地签名协议、过期与操作隔离、S3 PUT 签名请求头和路径编码。

对照 storage/web.rs，新增 FileResponse、download 和 response，接入 HTTP 内核、Tower 和异常渲染的延迟文件解析，缓存头中间件跳过占位正文。待实测 HEAD、GET、404、206、416、If-Range、文件名与安全头。

按 storage/local.rs、bucket.rs、s3.rs 接入同句柄 seek 和 S3 HEAD 后带 If-Match 的范围 GET，校验 Content-Range 和正文长度。待验证末尾范围、越界不发 GET、缺失 ETag、并发替换、服务忽略 Range、提前断流和完整下载回归。

对照 crates/http/src/storage.rs 和 crates/core/src/config/filesystems.rs，已注册 StorageManager 单例，manager 返回 Inject，默认盘和具名盘共享 FilesystemManager，build 支持 LocalDisk、S3Disk 和 S3Credentials。按需本地盘暂拒绝 mount，不动态注册路由。待补 Filesystems 配置总入口、挂载与公开访问、ReadThrough、Cloud、自定义流元数据和 fake。待集中验收本地、S3、自定义盘、HTTP 和 Artisan、大小边界、路径、缺失、失败和并发替换。
