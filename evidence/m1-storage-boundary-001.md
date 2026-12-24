# 存储边界重构第一阶段：领域类型与 SQLite 适配器分离

- 时间：2026-12-24
- 背景：评审指出 `asend-core/src/storage.rs` 将 SQLite schema/迁移/事务与领域模型混在一起，导致旧库迁移缺陷必须修改 core，且组件耦合偏高。
- 本阶段变更：
  - 拆分 `crates/asend-core/src/storage.rs` 为目录：
    - `storage/types.rs`：纯领域类型（`StorageError`、`Subject`、`DeliveryState`、消息/会话/草稿/已读 DTO），不 import rusqlite、不包含 SQL/PRAGMA；
    - `storage/sqlite.rs`：SQLite 实现、schema、迁移与事务查询；
    - `storage/mod.rs`：稳定重导出，原有 `asend_core::storage::*` 路径不变。
  - 将 rusqlite 错误转换移到 SQLite 适配文件；
  - 新增 `crates/asend-core/tests/architecture.rs`：断言领域类型文件不包含 `rusqlite`/`Connection`/`PRAGMA`/`CREATE TABLE`。
- 验证：全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；旧库迁移测试继续通过。
- 未完成/下一阶段：
  - 新建 `asend-store-sqlite` crate，将 SQLite 实现和迁移测试移出 core；
  - 定义最小存储端口 trait，让 `node`/`group` 不再依赖具体 SQLite 类型；
  - 将 `files.rs` 中的 SQLite 持久化拆到存储适配层；
  - 目前 `asend-core` 仍因 `files.rs` 与 `storage/sqlite.rs` 依赖 rusqlite，尚未彻底消除基础设施依赖。
