# arc01-baseline-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-01 基线清理与版本化 schema。工具链 rustc/cargo 1.96.0、Python 3.12.3、OpenSpec 1.3.1、Linux（root）。

## 范围与假设

- 依 `openspec/changes/arch-governance` 与无向前兼容约束执行。
- 旧版本数据库/文件库不再迁移或猜测回填；发现旧格式、未知 `PRAGMA user_version` 或残缺 schema 时显式拒绝，且不修改原文件。
- 未改产品之外的参考契约、样例或台账；未执行双机、断电、Windows 实机或性能基准。

## 失败行为测试（实现前）

先新增 `crates/asend-core/tests/schema_version.rs`（8 个行为测试），未改产品代码时运行：

- 命令：`cargo test -p asend-core --test schema_version --locked --offline -- --test-threads=1`
- 退出码：101
- 结果：0 passed，8 failed
- 失败原因：
  - 新消息库/文件库的 `PRAGMA user_version` 为 0 而非 1；
  - 旧 schema 消息库/文件库被旧迁移逻辑接受并改写，未拒绝；
  - 仅完成部分旧表的结构被补列/建表，未拒绝；
  - 未知 schema 版本被读写入口接受；
  - 只读入口接受未版本化旧库。

实现后补充为 9 个测试（新增并发初始化验证与显式 `SchemaUnsupported { found, expected }` 断言、文件事件读取旧库拒绝、旧库拒绝时文件工作根目录不创建）；`storage/schema.rs` 内部增加失败 SQL 注入的事务回滚单元测试。

## 实现变更

- 新增 `crates/asend-core/src/config.rs`：集中消息/文件 schema 版本、数据文件与身份文件名、消息/清单/文件大小限制、传输/握手/读取超时、运行时默认值。
- 新增 `crates/asend-core/src/storage/schema.rs`：事务化 schema 初始化/校验，`PRAGMA user_version` 版本检查，空库判断、表校验和 `BEGIN IMMEDIATE` 重检；失败回滚。
- `storage/sqlite.rs`：删除 `ensure_conversation_columns` 和旧列探测/补列/回填；新库单事务创建 schema、索引并写入 `user_version=1`； `open_read_only` 只做版本/表校验，不建表不迁移。
- `files.rs`：删除旧列探测与 `ALTER TABLE` 补列；新库版本化初始化；`sanitized_transfers`/`list_file_events` 只读并校验版本；拒绝旧库时不创建 `staging`/`output`。
- 读写入口分离：桌面 snapshot/members/update_member/inbox/conversation detail/messages/bind_file_conversation/旧 CLI 模式、CLI `group-show`、mobile 实例改用 `open_read_only`；写路径保留可写 open。
- 配置替换：core 的 business/data/runtime/identity/transfer/files/storage 及 CLI/desktop/mobile 数据文件名改用统一常量。
- 删除旧 `tests/migration.rs`（旧格式迁移测试）；重写 `files_summary` 的旧迁移测试为先关联后 Offer 的正常行为测试，并在清理目录前显式释放 `FileManager` 修复 Windows 句柄占用顺序。
- `tests/architecture.rs` 增加旧迁移路径与 schema 版本化守卫断言。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked --offline` | 0 | 通过 |
| `cargo test --workspace --locked --offline` | 0 | 50 个 test result 全通过，合计 209 passed |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：`cargo test -p asend-core --test schema_version --test files_summary --test read_only_store --locked --offline -- --test-threads=1` 通过（9+3+1）。

## 未测项（NOT_RUN）

- Windows 实机测试及目录占用清理复验（代码顺序修正已在 Linux 通过）。
- 非 root 用户下的文件系统只读权限/目录权限拒绝实测（当前环境为 root；已由 SQLite `SQLITE_OPEN_READ_ONLY`/`query_only` 与字节不变断言覆盖逻辑行为）。
- 双机、真实断电、独立实现、性能/体积基准、其他平台。

## 回退与下一步

- 回退：恢复旧 `storage/sqlite.rs`/`files.rs` 迁移逻辑及 `tests/migration.rs`，删除新 `config.rs`、`storage/schema.rs`、`tests/schema_version.rs`，恢复各调用方常量与只读入口改动，并还原 WORK.md 本卡记录；注意回退会使旧数据库重新接受自动迁移并产生原 R67 审查风险。
- 下一步：ARC-02 数据目录单写所有权与统一原子持久化组件。当前仅完成 ARC-01，未推进 ARC-02+。
