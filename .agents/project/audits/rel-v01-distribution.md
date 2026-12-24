# REL-V01 分发前核查

<a id="rel-v01-p0-12-artifacts"></a>

## 候选快照与制品校验

2026-12-24 快进同步远程主线，核查基准 `b0d415efd2af60b6ffdedd39fd9d880fa37d8b8f`。应用、Linux 容器和文档制品各自保留已经验收的构建提交。三者均为该主线的祖先，根 Cargo.lock SHA-256 均为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。复核 Windows 到 Linux 候选之间的应用清单、应用目录、配置、迁移和部署配方一致。Rustdoc 批次修改了文档工具和部分 Rust 注释。Linux 容器候选到同步基准的应用、框架、锁文件和 Docker 配方一致。当前工作区版本为未发布的 `0.0.0`。

| 制品 | 固定构建提交 | 复算 SHA-256 或 OCI 索引摘要 |
| --- | --- | --- |
| Windows x64 轻量 ZIP | `8e97ccf109618dffea9d497e25602836d0b75e40` | `eb25a548e1e632ac76c151582254be766941b5054d9b2f2ec47e516878deecdb` |
| Windows x64 完整 ZIP | `8e97ccf109618dffea9d497e25602836d0b75e40` | `9d617a5f40923f94a666b58aebd6fb25c7db431b494f5edc20fe88d515109db6` |
| Linux x86_64 轻量镜像 | `2063985449eebc660b84011acf166208ba6279b0` | `sha256:0cd0bd9b122313572714ad246ae6fe75b7abe54022caf4c8fbc8dcd081a03269` |
| Linux x86_64 完整镜像 | `2063985449eebc660b84011acf166208ba6279b0` | `sha256:f5ee116fa5208d91f75e1c84d4e17fca3b1693e501b368ac06f682d6d2f6d855` |
| 独立 Rustdoc ZIP | `b833244414beed7b4f6551bf7bd211f64e24e228` | `df0f4dfb33a66b6e59afb628e634b704021c98ee1696d8c6a146fce284fdbd58` |
| 三语站点 ZIP | `b833244414beed7b4f6551bf7bd211f64e24e228` | `8301b04d5c2c484b07dee2c85fce9f16fad2a9461b1873a787c794b1f82c989a` |

- 两套 Windows ZIP 逐项校验 CRC、归档路径和构建清单。程序摘要、Rust 1.99.0、目标架构、1／45 个实际 feature、应用清单和迁移源文件摘要一致。轻量及完整预设分别逐字节核对 3／11 份随附许可和声明。[Windows 制品证据](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip) · [P0-10 托管及后端](rel-v01-windows-hosting.md#rel-v01-p0-10-windows-task-host)
- 两套 Linux 镜像临时导出 OCI 归档，逐个核对 23 份唯一索引、清单、配置和层描述符的大小及 SHA-256。实际容器内 `/app/main` 和 3／11 份许可文件与已验记录一致。临时镜像归档已回收，既有本机镜像保留。[P0-09 镜像与运行证据](08-04/docker.md#rel-v01-p0-09-linux-default)
- Rustdoc 和站点 ZIP 分别检查 14,498 和 31,270 个条目。独立 Rustdoc 的 39 库清单和 4,368 项源码指纹与冻结源码一致，根目录与本地 `0.x` 目录中的两份嵌入清单均与独立快照匹配。正式 `0.x` 来源按发布矩阵继续跟踪。[P0-11 三语站点与浏览器证据](laravel-rust-navigation.md#rel-v01-p0-11-rustdoc-site)

守卫 `rel-v01-p012` 执行 `target/tmp/rel-v01-p012/verify-artifacts.py` 退出 0，日志位于同目录 `artifacts.log`。P0-09 至 P0-11 的部署、托管和浏览器实测复用原账本。制品和锁文件摘要均按现存本地文件复算。
