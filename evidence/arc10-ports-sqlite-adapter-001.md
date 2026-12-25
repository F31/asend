# arc10-ports-sqlite-adapter-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-10 端口与 SQLite 适配器分离。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 先写失败测试与首次失败

在实现前先向 `crates/asend-core/tests/architecture.rs` 加入 3 项依赖/边界行为测试并运行，初跑 3 failed / 9 passed（退出码 101）：

- `dependency_graph_keeps_sqlite_adapter_separate_from_core`：`cargo metadata --no-deps --offline` 解析工作区包与正常依赖，失败原因 `asend-core` 仍直接依赖 `rusqlite`（且适配器 crate 尚不存在）。
- `core_domain_application_and_runtime_have_no_sqlite_or_sql_strings`：扫描 `crates/asend-core/src/**/*.rs`，失败原因 `files/domain.rs` 仍含 `rusqlite`（`impl From<rusqlite::Error> for FileError`）。
- `sqlite_adapter_crate_owns_schema_sql_and_bounded_io`：失败原因 `crates/asend-store-sqlite/src` 不存在。

实现后上述 3 项通过；后续补端口声明/实现守卫与合同测试。新增 `crates/asend-store-sqlite/tests/ports_contract.rs` 3 项首次运行即通过（内存适配器与真实 SQLite 对相同合同断言结果一致），如实记录未出现运行失败；架构守卫与依赖方向失败测试驱动了本次拆分。

## 实现变更

- 10.1 按消费者拆分端口与合同测试：
  - 新增 `crates/asend-core/src/storage/ports.rs`：`ConversationQuery`（分页/总数/草稿/会话/消息）、`ConversationCommit`（创建/校验直接会话、草稿、已读）、`DeliveryQuery`（计数/快照/摘要/单条投递）、`DeliveryCommit`（出站/群组预写、入站接收、尝试/未知/回执提交、本地写完成）、`GroupRepository`（群组保存/撤销/列表/加载）、聚合门面 `MessageStore`、工厂端口 `MessageStoreFactory`，并为 `Arc<T>` 实现转发，保证运行时共享端口对象。
  - `crates/asend-core/src/files/mod.rs`：`TransferStore`（摘要/事件/会话绑定/外发已保存/会话关联）、`TransferOperations`（文件传输状态机与 async 包装全部以 `Pin<Box<dyn Future>>` 对象安全暴露）、`TransferFactory`。
  - `crates/asend-core/src/app/mod.rs`：`BindingRepository`（原 `BindingPort` 重命名为端口）、`OperationPort`、`Clock` 保留，`AppService` 新增注入 `Arc<dyn MessageStoreFactory>` 与 `Arc<dyn TransferFactory>`；原 JSON 文件绑定仓储具象类型改名 `JsonBindingRepository`。
  - 新增 `crates/asend-store-sqlite/tests/ports_contract.rs`（3 项）：同一断言函数分别跑内存实现与真实 SQLite 适配器——会话/投递/群组合同（幂等创建、草稿、预写/重试/未知/回执、本地写、入站去重、分页/总数/已读、群组持久化与撤销）、绑定/时钟端口合同（内存与 JSON 文件仓储同断言，修订冲突/撤销）、文件传输合同（offer/accept/ticket/消费/写状态/会话绑定/暂停/恢复区间/取消/外发保存摘要/事件限制）。
- 10.2 独立 SQLite 适配器 crate：
  - 新增 workspace 成员 `crates/asend-store-sqlite`，迁入 `message_store.rs`（原 core `storage/sqlite.rs`）、`schema.rs`、`sqlite_io.rs`、`file_manager.rs`（原 core `files/mod.rs` 的 SQLite/磁盘组合实现）、`file_repository.rs`（原 core `files/repository.rs`）。全部 `rusqlite`、`Connection`、schema SQL、`PRAGMA`、事务、`TransactionBehavior`、有界 `SqliteWriter`/`SqliteReader` 与驱动诊断字符串仅存在于该适配器 crate。
  - core 删除 `storage/{sqlite,schema,sqlite_io}.rs`、`files/repository.rs`；`StorageError::Sqlite(String)` 替换为中性 `StorageError::Storage(String)`，`SchemaError::Sqlite` 仅保留在适配器内部；`DeliveryState::as_str/parse`、`Subject::valid`、`TransferState::parse`、`FileManifest::regular_entries` 提升为公开领域 API 供适配器调用。
  - 适配器 `MessageStore`/`FileManager` 实现所有 core 端口；工厂 `SqliteMessageStoreFactory`/`SqliteTransferFactory` 在组合根打开具体存储。`asend-core` 正常依赖移除 `rusqlite`（仅保留适配器作为 `[dev-dependencies]` 供集成测试使用真实 SQLite），`asend-cli`/`asend-desktop`/`asend-mobile`/`asend-bench` 增加 `asend-store-sqlite` 路径依赖；`Cargo.lock` 随之更新（无新增外部 registry crate）。
- 10.3 端口注入与组合根：
  - `AppService` 删除 `from_data_dir`/`from_parts`，改为 `open`/`with_ports` 显式接收绑定、操作、时钟、消息工厂、文件工厂；`message_store`/`message_store_read_only`/`transfer_store`/`transfer_operations` 只返回端口对象。
  - `crates/asend-core/src/app/files.rs` 移除直接 `FileManager::open`、`data_dir.join(FILES_DB_FILE)` 检查与静态文件 SQLite 调用；摘要/事件/会话绑定/关联/本地记录均经 `TransferStore`/`TransferFactory` 端口；`receive_file*` 经 `Arc<dyn TransferOperations>`；桌面资源引用关联新增 `associate_file_conversation` 经端口写链接（保持“先关联后到达”语义）。
  - 各入口 composition root：CLI `main.rs::open_app`（`file_cli` 复用）、desktop `state.rs::open_app`（`server.rs`/`entry.rs` 调用）、mobile `MobileInstance::open` 显式创建 `JsonBindingRepository`/`OperationRepository`/`SystemClock`/`SqliteMessageStoreFactory`/`SqliteTransferFactory`；bench 直接构造具体适配器。
  - 耐久/事务/schema/队列/排他锁测试迁入 `asend-store-sqlite/tests/{schema_version,storage_pagination_queue,durability_contract}.rs`，只针对真实 SQLite；core 集成测试改为从适配器导入具体 `MessageStore`/`FileManager`。
  - 桌面 runtime 的 `Arc<dyn MessageStore>`、CLI node 的 `Arc<dyn MessageStore>` 与 `SendContext<S: DeliveryCommit>` 使用端口泛型；群组与节点函数按小端口泛型约束。
- 10.4 依赖方向与架构守卫：
  - `architecture.rs` 用 `cargo metadata --no-deps --format-version 1 --offline` 检查：`asend-core` 正常依赖不含 `rusqlite`/`asend-store-sqlite`；`asend-store-sqlite` 正常依赖含 `asend-core` 与 `rusqlite`；`asend-cli/asend-desktop/asend-mobile/asend-bench` 正常依赖含 `asend-store-sqlite` 且不含 `rusqlite`。
  - 新增 core 源码全量扫描禁止 `rusqlite`、`StorageError::Sqlite`、`Sqlite(`、`PRAGMA`、`CREATE TABLE`、`SELECT `/`INSERT `/`UPDATE `/`DELETE `、`unchecked_transaction`、`TransactionBehavior`、`SqliteWriter/SqliteReader/SqliteQueueError`；检查适配器 crate 持有 schema SQL/PRAGMA/有界 IO；检查端口声明与适配器实现。
  - `cargo tree -p asend-core --edges normal` 输出无 `rusqlite`；`cargo tree -p asend-store-sqlite --edges normal` 显示 `asend-core -> ...` 与 `rusqlite`；`cargo tree -p asend-desktop --edges normal --depth 1` 显示 `asend-core`、`asend-store-sqlite` 等无直接 `rusqlite`。
  - 修复 `desktop_send_message_over_loopback_runtimes_with_trust_and_idempotency` 回归：资源引用可能早于文件传输到达，改为经 `TransferStore::associate_conversation` 写会话链接，不要求传输行已存在。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 69 个 test result 全通过，合计 264 passed，0 failed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向覆盖：`architecture` 13 项；`ports_contract` 3 项；适配器 `schema_version`/`storage_pagination_queue`/`durability_contract`；桌面 snapshot 9 项、arc02～arc09 各回归；CLI 全量；core 全量；bench/mobile 全量。

## 未测项（NOT_RUN）

- Windows/macOS 实机桌面/CLI/移动适配器与 SQLite WAL/锁/rename/信号/句柄清理复验。
- 非 root 权限、真实掉电/强制终止、ENOSPC/EIO 注入恢复。
- 真实 Android/iOS 宿主、真实浏览器/Tauri 宿主安全复验。
- 真实双机/弱网、独立实现互通、高并发长稳/内存与性能基准。
- 适配器 crate 独立发布/独立编译裁剪矩阵（ARC-11/12 继续验证）。

## 回退与下一步

- 回退：将 `asend-store-sqlite` 的 `message_store.rs`/`file_manager.rs`/`file_repository.rs`/`schema.rs`/`sqlite_io.rs` 移回 core 对应路径并恢复 `rusqlite` 正常依赖；恢复 `StorageError::Sqlite` 与 `From<rusqlite::Error>` 转换；恢复 `BindingRepository` 原名/`BindingPort`、`AppService::from_data_dir` 与各入口直接构造；还原测试导入及迁移的 SQLite 测试位置；删除新增端口/合同测试/架构测试并回退 `Cargo.toml`/`Cargo.lock`。存储 schema/数据格式未变化，回退无需数据迁移，回退前保留数据目录一致性备份。
- 下一步：按顺序推进 **ARC-11：纯协议与最小内核边界**。
