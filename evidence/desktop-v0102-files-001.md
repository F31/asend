# M0.4dx 桌面文件任务/检查点/证据只读投影（D2.5）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D2.5
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅读取 files.sqlite 的脱敏任务元数据；不执行暂停/继续/恢复/保存动作；不暴露文件路径。**

## 变更

- `crates/asend-core/src/files.rs`：
  - 新增 `TransferSummary` 与 `FileManager::sanitized_transfers(db_path)`：库不存在返回空，不创建目录、不写库；以只读模式打开 SQLite；解析 manifest 仅取条目数与总字节，不返回路径；输出 local/origin/endpoint/transfer_id/state/epoch/file_count/total_bytes/final_digest_present/checkpoint_present/saved_evidence。
  - `saved_evidence` 仅在 `state=SAVED` 且存在 32 字节 `final_digest` 时为 true；`checkpoint_present` 依据 `resume_id` 是否存在。
- `crates/asend-desktop/src/main.rs`：新增需令牌 `GET /api/v1/files`：返回 `items` 与 `capabilities{read_tasks:true,pause:false,resume:false}`；`files.sqlite` 损坏/清单非法返回 500 `CORRUPT_FILES`。
- 前端：新增“文件任务”面板，显示传输 ID 前缀、state、文件数/字节、检查点/最终摘要/保存证据；无证据显示“无”；读取失败显示错误。
- 测试：
  - 新增 `crates/asend-core/tests/files_summary.rs`：缺库空、清单摘要无路径、LIST 无证据、SAVED+digest 才算保存证据、SAVED 无 digest 不算。
  - desktop 扩展：未认证 401、LIST 任务投影、无路径泄露、证据/检查点为 false、能力 false、快照 counts 不变、前端静态断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**177 测试**（新增 core 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 暂停/继续/恢复核权/取消与保存动作未实现（D3.6），当前仅只读投影；`capabilities.pause/resume=false`。
- 仅读取桌面约定的 `<data-dir>/files.sqlite`；未接真实文件选择器、FileManager 运行时事件或实时进度；无多任务分页/筛选。
- 数据库损坏只覆盖映射为 500 的一般路径，未构造多种损坏形态；未验证并发写入下的只读快照隔离。
- `checkpoint_present` 仅依据 `resume_id` 是否非空，不能证明恢复数据完整；未读取 `transfer_resumes` 表校验范围。
- 真实浏览器端到端、双机文件传输/断电/弱网、Windows/macOS/Linux 平台验收均 NOT_RUN；其余页面/动作、NodeRuntime 托管仍 NOT_RUN。

## 回退

还原 `crates/asend-core/src/files.rs`、`crates/asend-core/tests/files_summary.rs`、`crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.5 与 `WORK.md`；删除本证据。
