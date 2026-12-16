---
name: authentication-and-authorization
description: 修改 OpenRust 会话、令牌、Guard、权限策略、私有频道认证或登录退出流程时使用。
---

# 身份认证、权限与频道授权

1. 从[认证配置](../../../config/auth.rs)与[应用启动](../../../bootstrap/app.rs)识别实际 Guard、Provider、用户类型及中间件顺序。沿[身份认证](../../../docs/zh-Hans/security/authentication.md)区分未登录和凭据失效，沿[授权](../../../docs/zh-Hans/security/authorization.md)核对资源归属。
2. 按入口覆盖访客、合法用户、另一用户和已失效会话。跨请求保留 Cookie，核对登录前后的会话更新、CSRF、退出后拒绝及 API 返回。按受影响范围验证令牌撤销和多 Guard 隔离。
3. 修改[频道声明](../../../routes/channels.rs)时同时核对安装模板与 `channel:list`。用隔离广播驱动向 `/broadcasting/auth` 发送真实 POST，分别验证已认证、访客和未声明频道，不能仅凭列表判定可授权。
