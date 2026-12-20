---
name: developing-openrust-extensions
description: 开发 OpenRust 官方可选包、驱动、包发现、配置发布或安装预设，排查默认编译带入的额外依赖。
---

# 官方扩展、驱动与安装器

1. 对照[装配规范](../../project/conventions.md#可选扩展与驱动)和[包开发文档](../../../docs/zh-Hans/digging-deeper/packages.md)，区分核心契约、具体实现和应用选择。检查根与所属包 Cargo 清单、Provider、配置缓存、迁移注册及常驻 Worker。
2. 在根运行 `cargo tree --locked -p openrust -e normal`，再加 `--features <功能名>` 比较；用反向树定位意外启用。分开看工作区成员、开发和构建依赖、普通依赖与实际启动装配。
3. 关闭时验证不要求该实现的凭据、不接入对应外部服务或专用表。单独启用和相关组合验证默认装配、用户覆盖、配置缓存前后行为及重复注册。区分编译支持与运行时选用的驱动。
4. 安装器改动同步交互选择、完整清单、预检与生成文件。在无真实密钥的干净快照用自备隔离 MySQL、Redis 复跑[完整安装验收](../../../tests/installation/init_full_acceptance.py)，核对重编译、跨副本与定制保留。外部付费请求需单独授权。
