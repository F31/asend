# M0.4x 发送端控制等待超时器

- 日期：2026-12-22
- 范围：发送端等待 ACCEPT / 恢复回复 / DATA_READY / SAVED 的有界等待；Writing 阶段 RESUME 竞态修复
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**REJECT 帧、CHECK 异步 60s、等待 D OPEN 超时、COMMITTING 本地阶段保护、恢复/READY/SAVED 独立网络超时测试、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/send.rs`：新增 `receive_control_timeout`；`send_file_transfer_io`/`resume_file_transfer_io` 接收 `TransferTimeouts`，等待 ACCEPT/恢复回复/恢复 ACCEPT 用 `manifest_page`，DATA_READY/SAVED 用 `ready`；超时返回 `Io("{label} timeout")`。
- `crates/asend-core/src/transfer.rs`：现有 direct/scheduled 发送/恢复 API 传入默认超时；新增 `send_file_transfer_with_timeouts`、`send_file_transfer_scheduled_with_timeouts`、`resume_file_transfer_with_timeouts`、`resume_file_transfer_scheduled_with_timeouts`。
- `crates/asend-core/src/transfer/receive.rs`：修复 Writing 阶段收到 RESUME 的竞态：暂停旧写入、保存 pending RESUME，退出写入循环后由暂停循环处理同一消息（修复 M0.4v 网络测试偶发 INVALID_STATE）。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增发送端 ACCEPT 超时测试（先红灯）。
- `crates/asend-core/tests/m0_4_file_writing.rs`：STATUS/WRITING 跨连接竞态改为在 2 秒内重试 STATUS 查询，避免误判 ARMED。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 85 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 36 passed, 0 failed |

## 未测项与已知限制

- 网络级超时测试仅覆盖发送端等待 ACCEPT；恢复回复/恢复 ACCEPT/READY/SAVED 复用同一包装但未分别做独立网络超时测试。
- 未实现 REJECT 帧收发、CHECK 异步 60s、等待 D OPEN 超时、COMMITTING 本地阶段超时/保护。
- 发送端超时仅返回错误，不自动作废旧 C/清理半写票据；调用方需处理后续状态查询。
- Writing 阶段 RESUME 会先暂停再恢复，未在数据写入并发时验证旧帧排空/重复块幂等的新增并发测试。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 send/transfer/receive 与测试改动，移除新 OpenSpec 变更、本证据并还原 WORK/勾选。
