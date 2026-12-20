---
name: database-and-models
description: 处理 OpenRust 模型、关系、工厂、查询、数据库驱动、迁移或填充时使用。
---

# 模型、查询与数据库迁移

1. 对照[模型](../../../docs/zh-Hans/eloquent/getting-started.md)与[分层规范](../../project/conventions.md#模型数据库访问与业务服务分层)。同时核对列定义、模型声明、查询投影、类型转换与序列化。敏感字段既要能被内部逻辑读取，也要验证响应不泄露。
2. 沿连接选择、事务边界和实际 SQL 检查过滤条件、唯一性、索引与并发更新。保留模型的 Active Record 入口。涉及包时确认 Provider 何时注册迁移，禁用路径不得访问未创建的表。
3. 对照[迁移文档](../../../docs/zh-Hans/database/migrations.md)检查标识、顺序、账本写入和失败恢复。用空库安装、重复执行，并按所支持契约验证回滚或失败重跑。通过工厂或填充写入样本，重新查询验证。
4. 共享数据库路径按[三库验收](../../project/conventions.md#日常数据库与缓存验收)使用独立 SQLite 文件、[MySQL 夹具](../../../scripts/fixtures/mysql_acceptance.py)和 [PostgreSQL 夹具](../../../scripts/fixtures/postgres_acceptance.py)。核实实际连接后执行，禁止借用用户数据库做破坏性验证。
