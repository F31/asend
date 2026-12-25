# arc04-operations-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-04 统一操作状态机与幂等恢复。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 失败测试（实现前）

- 新增 `crates/asend-core/tests/operations.rs`（2 项）：统一操作仓储的 `Prepared/Running/Saved/Unknown/Failed` 状态、`operation_id`/请求摘要/目标/稳定 ID/远端证据/记录版本、同 ID 异文冲突、过期版本冲突、损坏/字段不匹配/未知版本拒绝且不改写、并发更新只有一个成功、只读写入失败保留旧状态并清理临时文件。
  - 初跑：`cargo test -p asend-core --test operations --locked --offline` 退出 101，`unresolved import asend_core::operations`。
- 新增 `crates/asend-desktop/tests/arc04_operations.rs`（2 项）：
  - 同一操作并发通过延迟代理：一个执行、另一个 `409 OPERATION_IN_PROGRESS`，接收端只新增一次提交。
  - 慢发送等待期间普通发送不被全局锁阻塞；文件发送与暂停交错时两者操作记录均保留。
  - 文件远端保存成功而本地 `files.sqlite` 提交失败：返回 `409 FILE_COMMIT_UNKNOWN`，操作进入 `Unknown` 并保存远端证据；恢复本地存储后重试对账成功且不重新发送、不生成新 transfer ID。
  - 启动恢复：`Running` 文件操作按 `files.sqlite` 权威证据恢复为 `Saved`，或按远端证据补齐本地提交，无证据则进入 `Unknown`；损坏新格式与旧分域操作文件启动显式拒绝且不改写。
  - 初版对旧实现运行：两项均失败，退出 101。第一项在并发请求处失败（旧实现第二个请求等待锁后返回 `200 OK` 而非进行中）；第二项在启动恢复处失败（旧实现未读取新操作仓储，记录仍为 `Running`）。
- 既有桌面快照测试改为新契约：移除对 `desktop-files.json` / `desktop-send.json` / `desktop-group.json` 的旧断言，改为统一 `desktop-operations.json` 与“失败请求不写入操作记录”的断言；`desktop-relay.json` 保留仅记录结构。

## 实现变更

- 新增 `crates/asend-core/src/operations.rs`
  - 统一 `OperationRecord`（`operation_id`、`kind`、`request_hash`、`target`、`stable_id`、`state`、`version`、`remote_evidence`、`result`、`error`、`updated_ms`）与 `OperationStore`。
  - `OperationRepository::{from_data_dir, from_path}` 以 `PersistentJson`（format_version=1）持有统一操作文件，Arc<Mutex> 串行化短事务；`begin` 创建 `Prepared` 或返回已有记录/同 ID 异文冲突；`update` 做记录版本检查并递增版本、文件修订短提交；损坏、字段不匹配、未知版本拒绝且不改写。
- 桌面四类操作统一到 `desktop-operations.json`
  - 删除 `desktop-files.json` / `desktop-send.json` / `desktop-group.json` 的独立校验/读写实现及重复 `file_send_replay`/`file_op_replay`；`desktop-relay.json` 升为 format_version=2，仅保存 relay 记录，操作幂等改由统一仓储提供。
  - 启动时显式拒绝三个旧分域操作文件（提示备份/删除），损坏或旧格式统一操作文件启动退出 1 且不改写。
  - 桌面消息、群组、接力、文件发送与文件暂停/恢复全部经统一仓储：校验后在网络前持久化 `Prepared` 操作与稳定 ID；请求摘要覆盖业务内容与目标，不包含可切换的传输路由地址；并发请求通过记录版本声明执行权，重复请求返回已保存结果或 `409 OPERATION_IN_PROGRESS`；同 ID 不同业务请求返回 `OPERATION_CONFLICT`。
  - 删除 `send_lock` / `file_send_lock` 及跨网络等待的 `relay_lock` 临界区；网络调用在仓储短事务与锁外执行，relay 文件读写仅在短锁内重读最新文档并合并记录。
  - 消息/群组/接力使用持久化的确定性业务 ID；文件发送在首次发送前持久化随机 `transfer_id`，失败/未知/重试始终复用同一 ID；超时与中断进入 `Unknown`/`Failed`，重试按原操作键恢复。
  - 文件操作与 `files.sqlite` 对账：`TransferSummary` 暴露 `final_digest` 证据；`files.sqlite` 的 `saved_evidence` 为本地提交权威记录。远端成功但本地提交失败进入 `Unknown` 并持久化远端摘要/epoch 证据；重试先核对 `files.sqlite` 证据，缺失时按证据补齐本地提交；启动恢复对 `Prepared/Running/Unknown` 文件操作执行同一对账规则，无证据则保持 `Unknown` 且不自动重发。
- 测试与守卫
  - 新增 `crates/asend-core/tests/operations.rs`、`crates/asend-desktop/tests/arc04_operations.rs`。
  - `crates/asend-core/tests/architecture.rs` 增加桌面统一仓储、删除旧分域实现/锁的守卫。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 58 个 test result 全通过，合计 233 passed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：core `operations` 2 项、desktop `arc04_operations` 2 项、desktop `snapshot` 9 项、architecture 4 项均通过。

## 未测项（NOT_RUN）

- Windows 实机文件锁、原子替换、进程退出清理与测试断言语义复验。
- 非 root 用户真实目录/文件只读权限拒绝（当前 root；已覆盖只读目标文件写入失败保留旧状态）。
- 真实掉电/介质耐久与真实 OS 断电/强制终止：崩溃恢复使用持久化 `Running`/`Unknown` 夹具与启动恢复验证，未做真实 kill -9 与文件系统断电注入。
- 真实磁盘满/IO 错误注入：本地提交失败通过将 `files.sqlite` 替换为目录触发，不宣称覆盖 ENOSPC/EIO。
- 真实网络中途断开与对端已提交但回执丢失场景：使用超时/慢监听器和回环对端验证重试与去重，未做双机丢包/重放验收。
- 真实双机、独立实现、性能基准。

## 回退与下一步

- 回退：删除 `core/src/operations.rs` 与两份新增测试，恢复桌面 `desktop-files.json`/`desktop-send.json`/`desktop-group.json` 独立操作文件、旧锁与重复校验函数，并将 relay 文件恢复为 version 1 双字段结构；旧统一格式操作文件不可被旧版本识别，回退前应按操作者备份/重置规则处理。恢复 `WORK.md` 本卡记录。
- 下一步：按顺序推进 ARC-05 数据库单写、读写分离与分页查询。
