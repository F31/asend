# M0.4y 等待 D OPEN 超时与 REJECT 处理

- 日期：2026-12-22
- 范围：ACCEPT 后等待 D OPEN 超时暂停；发送端 ACCEPT/恢复 ACCEPT 等待处理 REJECT 原因
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**接收端策略拒绝入口、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：外层等待 D 的 select 增加 pinned `sleep(timeouts.ready)`；超时调用 `pause_on_disconnect` 并返回 `Io("open timeout")`。
- `crates/asend-core/src/files.rs`：新增 `FileError::Rejected(String)`，Display `REJECTED: {code}`。
- `crates/asend-core/src/transfer/send.rs`：发送与恢复等待 ACCEPT 时匹配 transfer_id 的 REJECT 返回 `Rejected(code)`，其他帧保持 InvalidState。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增等待 D 超时测试（先红灯）与 REJECT code 传递测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 87 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 37 passed, 0 failed |

## 未测项与已知限制

- 接收端仍无自动/策略拒绝入口；仅发送端处理 REJECT，FileManager.reject 已有但未接入网络策略判断。
- 等待 D 超时在 Status/Cancel 交互期间不重置（固定从进入等待开始计时）；恢复后重新进入等待重新计时。
- 未实现 CHECK 异步 60s、COMMITTING 本地阶段超时/保护、REJECT 在恢复回复循环中的处理。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 receive/send/files 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
