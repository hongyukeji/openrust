<h1 align="center">OpenRust</h1>

<p align="center"><strong>Rust Web 应用框架</strong></p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/OpenRust-workspace-blue" alt="OpenRust 版本由 Cargo.toml 统一管理"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-v1.99%2B-dea584" alt="Rust v1.99 或更新版本"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="MIT 许可证"></a>
</p>

<p align="center">
  <a href="docs/en/README.md">English</a> ·
  <a href="docs/zh-Hans/README.md">简体中文</a> ·
  <a href="docs/zh-Hant/README.md">繁體中文</a> ·
  <a href="CHANGELOG.md">更新日志</a>
</p>

## 关于 OpenRust

OpenRust 提供 Rust 应用骨架和框架源码，默认支持 Blade 页面和 HTTP API，可按需启用 Inertia。

OpenRust 是一个 Rust Web 应用框架，提供完整的应用目录与统一的开发方式。应用通过服务容器和服务提供者完成装配，通过路由和中间件处理 HTTP 请求。Artisan 与 Web 服务共用应用入口，部署时可使用同一个二进制文件。

项目机制与开发约定见[项目指引](.agents/project/README.md)。

## 快速开始

安装 Rust 1.99 或更新版本，在项目根目录运行。

```sh
cargo run
```

访问 <http://127.0.0.1:8000/> 查看欢迎页，`/up` 用于健康检查。监听地址和端口可通过 `APP_HOST` 和 `APP_PORT` 配置。 [环境配置示例](.env.example)

### Artisan 命令

使用 `./artisan install:init` 交互选择功能，或在准备好 MySQL 和 Redis 后运行 `./artisan install:full` 非交互安装完整预设。使用 `--dry-run` 预览计划。查看安装命令可运行 `./artisan list install`，Windows 使用 `.\artisan.bat list install`。

| 环境 | 查看命令 | 查看命令帮助 |
| --- | --- | --- |
| macOS / Linux | `./artisan list` | `./artisan help list` |
| Windows CMD / PowerShell | `.\artisan.bat list` | `.\artisan.bat help list` |
| Cargo | `cargo run -- artisan list` | `cargo run -- artisan help list` |

命令列表按命名空间分组。标有 `Planned` 的命令可查看帮助，执行时会提示尚未实现。启用对应的 Cargo feature 后，可选扩展会注册实际命令。 [Artisan 指南](docs/zh-Hans/digging-deeper/artisan.md)

### 构建二进制

```sh
cargo build --release --locked --features standalone
```

将构建产物放在发布应用的根目录，并按原路径随包提供 `resources/views/welcome.blade.html` 。默认翻译已编入二进制文件。直接执行二进制即可启动服务，追加 `artisan list` 可查看命令。 [产物路径与应用根目录规则](docs/zh-Hans/architecture-concepts/lifecycle.md)

## 文档

[模块化开发](docs/zh-Hans/packages/modules.md) · [Admin](docs/zh-Hans/packages/admin.md) · [CMS](docs/zh-Hans/packages/cms.md) · [博客](docs/zh-Hans/packages/blog.md) · [论坛](docs/zh-Hans/packages/forum.md)

从[简体中文文档](docs/zh-Hans/README.md)查阅应用生命周期、路由、中间件和 Artisan 的用法。站点的预览、构建与部署方式见[文档站指南](docs/README.md)。

用 Docker Compose 启动应用、Nginx 及 PostgreSQL／MySQL／Redis，或显式选择所需服务。容器名与服务名一致，见[部署文档](docs/zh-Hans/getting-started/deployment.md)。

## 贡献

开发规范和验收方式见[项目指引](.agents/project/README.md)。

## 许可证

OpenRust 采用 [MIT 许可证](LICENSE)。
