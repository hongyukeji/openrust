# 安装

## 环境要求

安装 Rust 1.99.0 或更高版本及 Cargo。OpenRust 使用 Rust 2024 edition，根应用和 `vendor/openrust-framework/` 中的框架 crate 一起构建。首次构建会下载 `Cargo.lock` 中记录的依赖。

Cargo 默认将构建产物存放在各检出的 `target/` 目录。覆盖 Cargo 的目录配置时，请为每个检出指定独立的构建目录。

## 选择功能 {#optional-features}

默认骨架提供 Blade 页面与 API。数据库队列可配合文件或数据库缓存使用，无需 Redis。单次运行可用 `cargo run --locked --features sms,search`。要保存选择，先用 `./artisan install:init --extensions=sms,search --dry-run` 预览，再去掉 `--dry-run` 执行。切换功能后重新构建应用与 Worker，刷新已有配置缓存再重启。

[React 前端](frontend.md) 选择 `inertia`，gRPC 选择 `grpc`，图片处理选择 `image`，AVIF 编解码选择 `avif`。AWS 存储、队列、缓存和邮件分别使用 `s3`、`sqs`、`dynamodb` 和 `ses` 或 `sesv2`。编译后仍由配置选择实际驱动，只需为使用的服务提供凭据。`install:full` 包含以上全部功能。当前程序未编译 Redis 时，安装器会在写配置前通过 Cargo 构建 Redis 连接预检入口。

单独启用 `fortify` 可以登录，无需图片驱动。与 `sanctum` 一起使用时，头像上传会引入基础图片处理。需要 AVIF 时显式启用 `avif`。 `ai` 和 `ai-gateway` 只需读取图片格式与尺寸，可以在没有图片转换驱动的情况下处理图片请求。应用需要本地缩放时加 `image`，需要 AVIF 编解码时加 `avif`。使用 Amazon Bedrock 时启用 `bedrock`（包含 `ai`），例如 `cargo run --features ai-gateway,bedrock`。关闭时不会注册该驱动或加载其默认连接配置。`install:full` 包含这些功能，凭据按需提供。

## 完整初始化 {#complete-initialization}

安装网页用户套件或为用户套件启用通行密钥前，请将 `API_PREFIX` 设为非空路径，例如 `api` 或 `api/admin`。安装器在注册路由前检查选中的环境。前缀为空时，命令退出并保留源码。

先准备 MySQL 数据库和 Redis 服务，再通过进程环境或应用环境文件提供连接。MySQL 使用 `DB_URL`，或提供 `DB_DATABASE` 和 `DB_USERNAME`。Redis 使用 `REDIS_URL` 或 `REDIS_HOST`。按实际服务补充主机、端口、密码和 TLS 设置。

在本地使用完整预设时，设置 `APP_URL=http://localhost:8000`，并在浏览器访问同一地址。生产环境请将 `APP_URL` 设为不带路径的公网 HTTPS 来源。完整预设启用通行密钥，浏览器注册和登录使用这个来源。

```sh
./artisan install:full --dry-run
./artisan install:full
cargo run --locked
```

`install:full` 全程非交互，写入文件前检查配置。它启用完整预设及网页和 API 用户套件，安装包资源，构建应用，执行迁移及 HTTP、Artisan 和 Redis Worker 自检。缓存、会话和队列使用 Redis。请自行准备 MySQL 和 Redis，安装命令不依赖 Docker Compose。第三方服务凭据按需配置。通过进程环境注入的凭据仍由进程环境提供，启动应用时也需要提供。已有驱动设置发生冲突时须先显式调整。`install:full --force` 用于明确授权生产迁移，并保留已有源码定制。需要交互选配时使用 `./artisan install:init`。

使用 `./artisan install:init --extensions=inertia --dry-run` 预览单项安装。还可按功能名选择包，例如 `ai-gateway` 会带上 `ai`，`chat` 会带上 `reverb` 和广播。`install:full` 包含可选包并编译 Inertia。使用 React 欢迎页时设置 `INERTIA_HOME=true`。第三方账号按需配置。

`install:full` 通过包发现启用[机器翻译包](../packages/translate.md)。应用需要机器翻译时，再配置具名服务并提供对应凭据。

单机和多副本使用同一套应用配置。同一部署内各运行角色共用 MySQL、Redis 和应用密钥。运行角色、迁移协调和文件共享由部署工具管理。

## 启动应用

在应用根目录执行以下命令。创建新的本地环境时复制环境模板。

```sh
cp .env.example .env
touch database/database.sqlite
cargo +1.99.0 build --locked
./artisan key:generate
./artisan migrate
./artisan inspire
cargo +1.99.0 run --locked
```

环境模板使用 SQLite 存储应用数据、会话、缓存和队列。使用这些服务前先创建数据库文件并执行迁移。

HTTP 默认监听 `127.0.0.1:8000`。访问 `http://localhost:8000/` 查看欢迎页，访问 `/up` 检查服务状态。使用 Ctrl+C 停止服务。

应用也能在没有环境文件时启动。需要其他端口时，在 `.env` 中设置 `APP_PORT=9081`。使用模板的默认监听主机时，`APP_URL` 会展开为 `http://127.0.0.1:9081`。进程环境优先于文件中的同名值，例如 `APP_PORT=9081 cargo +1.99.0 run --locked` 会监听 9081。URL 覆盖和环境文件选择见[配置](configuration.md)。

Windows 可用 `copy .env.example .env` 复制模板，再执行 `artisan.bat inspire`。使用目标架构的 MSVC Rust 工具链。独立发布可按 Windows 部署步骤运行。 [Windows 独立部署](deployment.md#windows-standalone)

### 用 Docker 启动本地 PostgreSQL {#local-postgresql}

开发环境与生产环境使用相同的数据库引擎，可以验证相同的 SQL 和迁移。使用 PostgreSQL 开发时，先将 `.env.example` 复制为 `.env`，再设置以下值。示例密码仅用于本地开发。

```dotenv
DB_CONNECTION=pgsql
DB_HOST=127.0.0.1
DB_PORT=15433
DB_DATABASE=app
DB_USERNAME=app
DB_PASSWORD=app-local-password
POSTGRES_PORT=15433
```

从应用根目录运行以下命令。Compose 启动 PostgreSQL 18 服务并等待健康检查通过。数据库文件存放在 `docker/data/postgres`。

```sh
docker compose --env-file .env -f docker/docker-compose.yml up -d --wait postgres
./artisan key:generate
./artisan migrate
./artisan migrate:status
```

使用 `DB_URL` 时，请将其中的主机、端口、数据库和凭据与 PostgreSQL 服务对应。若 15433 端口已被占用，将 `DB_PORT` 和 `POSTGRES_PORT` 一起改为其他可用端口。Windows 上使用 `artisan.bat` 运行 Artisan 命令。

## 构建独立发布产物

```sh
cargo +1.99.0 build --release --locked --features standalone
```

将 `target/release/main` 放在发布根目录，随包提供 `resources/views/welcome.blade.html`。网站文件按原路径放在 `public/`，公共磁盘文件放在 `storage/app/public/`。可执行文件从所在目录读取 `.env`。应用根目录在其他位置时，通过进程环境设置绝对路径 `APP_BASE_PATH`。在产物所在目录运行 `./main artisan inspire`，也可以使用可执行文件的绝对路径。源码和独立产物的目录解析规则见[请求生命周期](../architecture-concepts/lifecycle.md)。

依赖下载后可添加 `--offline` 进行锁定离线构建，构建仍需完整的应用和框架源码。
