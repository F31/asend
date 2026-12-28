# HOST-41 持久 replay/幂等请求记录与 hosting.sqlite 显式 v1→v2 迁移

2026-12-27，任务 **HOST-41**（按 HOST-38 阶段拆分：为跨机托管逻辑请求增加持久 replay/幂等记录与独立 `hosting.sqlite` schema v2 显式迁移；无网络/无 wire/无 UI、不修改既有 `messages.db`/`files.sqlite`、不改 r2）。基线 `3140687`（工作区含 HOST-19～HOST-40 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 同一 tenant + `operation_id` + 相同请求身份/摘要/结果可幂等重放并返回首次记录；同 operation 异请求身份/摘要/结果返回 `OPERATION_CONFLICT`；同 tenant 重用 `replay_nonce` 到不同 operation 拒绝 `OPERATION_CONFLICT`；跨 tenant 隔离；
- 重放请求时钟回拨（`created_ms` 早于已存记录）拒绝 `CLOCK_UNTRUSTED`，不得覆盖/放宽既有记录；重启后记录仍在；只读打开可读不可写；
- `hosting.sqlite` 从 schema v1 显式迁移到 v2（`HOSTING_SCHEMA_VERSION=2`）：仅新增 `hosting_remote_requests` 表与唯一 nonce 索引，用 `CREATE TABLE IF NOT EXISTS`/`CREATE UNIQUE INDEX IF NOT EXISTS` 在单事务内加表并更新 `user_version`，不重写旧表、不用 `ALTER TABLE`/`PRAGMA table_info`；
- 未知版本/损坏/部分未版本化/畸形 v1（缺旧必需表）拒绝且文件字节不变；v1 只读打开返回 `SchemaUnsupported{found:1,expected:2}` 且不修改文件；可写打开迁移后保留旧数据；仅影响 `hosting.sqlite`，不触碰 `messages.db`/`files.sqlite`；
- 记录只存公开身份/摘要/公开结果摘要（result_class/result_code/revision/state），不含正文/密钥/路径；本卡仍不开启任何远程传输（HOST-42+ 仍 `NOT_RUN`）。

## 2. 红灯（test-first）

新增 `crates/asend-store-sqlite/tests/hosting_replay.rs` 2 项，实现前因记录类型/端口方法/schema v2 缺失编译失败退出 **101**（`evidence/HOST-41/red-replay.log`）：

1. `remote_request_replay_is_persistent_idempotent_and_clock_safe`
2. `hosting_schema_v1_migrates_explicitly_to_v2_preserving_data`

## 3. 最小实现

- kernel `crates/asend-kernel/src/hosting_remote.rs`：
  - `HostingRemoteResultClass::parse`（公开结果类别文本映射）；
  - 新增 `HostingRemoteRequestRecord`（`tenant_id`/`operation_id`/`request_id`/`request_digest`/`replay_nonce`/`result`/`result_code`/`revision`/`state`/`created_ms`/`expires_at_ms`）；
  - `validate()` 拒绝零标识/非法 operation_id/非法 result_code/零 revision/非法 state/非法时间戳；`verify_replay()` 同记录且 `incoming.created_ms >= existing.created_ms` 幂等通过，早于已存 `created_ms` 返回 `HostingError::ClockUntrusted`，其余差异 `OPERATION_CONFLICT`。
- kernel `crates/asend-kernel/src/hosting.rs`：
  - 新增 `HostingError::ClockUntrusted`；
  - `HostingRepository` 端口新增 `save_remote_request`/`load_remote_request`；
  - kernel config `HOSTING_SCHEMA_VERSION` 1→2。
- core `crates/asend-core/src/app/hosting.rs`：`HostingError::ClockUntrusted` 映射 `CLOCK_UNTRUSTED`；`UnavailableHostingRepository` 宏补两方法。
- store `crates/asend-store-sqlite/src/schema.rs`：新增 `SchemaMigration` 与 `initialize_or_migrate`（fresh 0 创建、已知 from→to 事务迁移、重复并发已是最新版本复核、缺旧表 `MissingTable` 拒绝、未知版本未修改拒绝）；保持原有 `initialize_fresh` 给 messages/files 使用。
- store `crates/asend-store-sqlite/src/hosting_manager.rs`：
  - full schema v2 加 `hosting_remote_requests` 表与 `idx_hosting_remote_requests_nonce` 唯一索引；迁移 SQL 仅 `CREATE ... IF NOT EXISTS`；v1 源表清单 `HOSTING_V1_TABLES` 迁移前逐表校验；
  - `save_remote_request`：事务内存在记录用 `verify_replay` 幂等/冲突/时钟拒绝；不存在检查 nonce 唯一再插入；
  - `load_remote_request`：按 tenant+operation 严格读取并校验行，损坏/非法行返回 storage 错误；只读 manager 写入返回 `ReadOnly`；
- 测试 `crates/asend-store-sqlite/tests/hosting_contract.rs`：MemHostingRepository 同步实现端口与 `memory_remote_request_replay_matches_sqlite_contract`；schema 版本测试更新为 v2、新表、未知 v99/partial expected2；
- architecture 新增 `hosting_remote_replay_and_schema_v2_migration_stay_explicit_and_scoped`：断言版本 2、记录/端口/迁移 helper/新表/索引/无 ALTER TABLE/无 PRAGMA table_info/core ClockUntrusted 映射。

## 4. 验证结果

- 红灯：`evidence/HOST-41/red-replay.log`（退出 101）。
- 绿灯：`cargo test -p asend-store-sqlite --test hosting_replay --test hosting_contract` 退出 0，**6 passed**（replay 2 + contract 4，含内存/SQLite 合同；`evidence/HOST-41/green-replay.log`）。
- 回归：
  - `cargo test -p asend-store-sqlite --locked --offline` 退出 0（全 store 测试；`evidence/HOST-41/store-regression.log`）；
  - kernel `hosting_domain`/`hosting_remote_contract`/`hosting_wire_codec` 退出 0（`kernel-regression.log`）；
  - `cargo test -p asend-core --test architecture --locked --offline` 退出 0，**34 passed**（新增 1；`architecture.log`）。
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）。
- `openspec validate --all --strict` 127 passed（`openspec.log`）。
- `git diff --check` 退出 0（`diff-check.log`）。
- 全量 `./scripts/ci-check.sh`：退出 **0**；115 个 test result 全部 ok，**414 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-41/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 本卡只实现持久 replay/幂等记录与 `hosting.sqlite` v1→v2 显式迁移；未实现 mTLS/ALPN 监听/传输/会话（HOST-42+）、会员取件/协传/外部存储/平台写；真实跨机 HOSTING ND06～ND47、附件25、独立实现/安全评审/断电/弱网/容量/Windows/macOS 跨机证据仍 `BLOCKED/NOT_RUN`；
- `HostingRemoteRequestRecord` 目前是被存储与纯校验支持的数据/端口层对象，尚未接入任何远程/应用服务请求入口；远程控制状态仍 `NOT_FROZEN`，`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；
- 迁移为前向 v1→v2；不提供降级写回 v1、不自动回滚数据库；旧版本打开 v2 应拒绝并只读导出（本卡未新增旧版本导出工具）。

## 6. 回退方式

- 删除 `crates/asend-store-sqlite/tests/hosting_replay.rs`、`evidence/HOST-41.md`、`evidence/HOST-41/`、`WORK.md`/implementation-plan 记录；
- 还原 `HOSTING_SCHEMA_VERSION=1`、`HostingRemoteRequestRecord`/`verify_replay`/`ClockUntrusted`/端口方法/`schema.rs` 迁移 helper/`hosting_manager.rs` v2 表与迁移、core 映射与 `UnavailableHostingRepository`、Mem 测试实现、architecture 新增守卫与 schema 测试版本断言；
- 不改 `messages.db`/`files.sqlite`、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。
