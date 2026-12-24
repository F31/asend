# 旧版 messages.db 迁移修复

- 时间：2026-12-24
- 现象：真实笔记本旧数据目录 `C:\asend\data-b` 启动桌面运行时返回 `500 DB_ERROR: no such column: conversation_id in CREATE INDEX idx_deliveries_conversation`。
- 根因：旧版 schema 的 `messages` 与 `deliveries` 表没有 `conversation_id`；新版 `MessageStore::open` 直接执行索引创建，未先迁移旧表列。
- 修复：
  - `MessageStore::open` 先创建基础表，检查 `messages`/`deliveries` 的 `PRAGMA table_info`；
  - 缺少 `conversation_id` 时 `ALTER TABLE ADD COLUMN` 并使用旧行 `message_id` 回填（避免零值会话 ID），再创建 `idx_deliveries_conversation`；
  - `open_read_only` 行为保持不变，不迁移、不写入。
- 测试：新增 `crates/asend-core/tests/migration.rs`，用旧版 schema 和旧行打开数据库，验证迁移成功、列被补齐、旧行 `conversation_id=message_id`、counts 保留；全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows CLI/Desktop release 重建。
- 限制：旧版未带 `conversation_id` 的旧消息以 `message_id` 作为回填会话标识，可能与真实历史会话不一一对应；新写入数据使用规范会话 ID。真实笔记本升级复验待执行。
