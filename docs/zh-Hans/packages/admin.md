# 管理后台与管理 API

`openrust-admin` 是可选扩展。完整模式提供 `/admin` 和管理 API，界面资源随程序嵌入。使用独立前端时，纯 API 模式提供相同的数据和授权接口。当前版本使用应用的 `users` 表、整数主键和 Web 会话。

## 启用与授权 {#installation}

在应用根目录执行以下命令。仅需 API 时，将第一行替换为 `./artisan install:admin --api-only`。Windows 使用 `artisan.bat`。请将 `42` 换成已有用户编号。

```sh
./artisan install:admin
cargo build --locked
./artisan migrate
./artisan admin:user 42
```

重启应用后，用该用户的邮箱和密码登录。迁移会创建 `admin_roles`、`admin_role_users`、`admin_role_permissions` 和 `admin_menus`。`admin:user` 将用户加入内置管理员角色，并把当前登记的能力授予这个共享角色。新增资源后再次执行命令，会影响所有内置管理员。应用定义的 Gate 仍会生效。

## 角色与菜单 {#roles}

在角色管理页创建角色，为需要登录后台的用户选择 `admin.access`，然后按需勾选资源权限。通过成员抽屉输入已有用户编号。撤销角色后，下次请求重新检查权限。移除全部成员后才能删除角色。内置管理员角色由命令管理。

菜单设置可更改名称、顺序和一级分组。各用户只能看到具有查看权限的入口。未登记业务资源时，工作台只显示用户有权访问的内置入口。

## 独立客户端 {#api}

默认前缀为 `/api/admin/v1`，其中 `/api` 跟随宿主 API 前缀。以下路径均相对此前缀。客户端发送 `Accept: application/json`，保留会话 Cookie，写入请求使用 JSON，并将当前令牌放在 `X-CSRF-TOKEN` 请求头中。

1. 请求 `GET /session`，读取 `data.csrf_token`。若 `data.login` 有值，使用宿主的登录地址和验证流程。
2. 默认向 `POST /login` 提交 `email` 和 `password`。登录后保存新 Cookie，重新请求 `/session` 取得轮换后的令牌和 `data.allowed`。
3. `GET /me` 返回用户编号和能力，`GET /menus` 返回可见入口。`GET /roles` 和 `GET /roles/{role}/users` 分别要求角色管理和成员分配权限。
4. 请求 `POST /logout`，成功返回 204。再次登录前重新获取会话。

例如，应用登记文章资源后，独立客户端可直接调用 `GET /articles?page=1&per_page=20`。`GET /schemas/articles` 为界面提供字段及操作信息。未登录返回 401，权限不足返回 403，限定范围内找不到记录返回 404，字段验证失败返回 422。参阅[身份认证](../security/authentication.md)和[授权](../security/authorization.md)。
