# M0.4v RESUME 并发 BUSY 与同 resume_id 重放

- 日期：2026-12-22
- 范围：P08 RESUME 并发防护与同 ID 重放
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**原 C 身份严格绑定、人工确认 300s、恢复报告 30s、CHECK 异步 60s、票据过期区分提示、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：新增 `FileError::Busy`；`transfer_resumes` 表保存恢复区间；`resume_at(key, resume_id, last_epoch, now_ms)` 在事务内处理 Recover 并发 BUSY 与同 ID 重放（要求状态 Armed、ticket_consumed=0、未过期，不递增 epoch、不重签票据）；`resume` 兼容包装。
- `crates/asend-core/src/transfer/common.rs`：新增 `current_ms`。
- `crates/asend-core/src/transfer/receive.rs`：暂停态 RESUME 用 `resume_at`；等待 D 的 select 新增 RESUME 重放处理，重发 RESUME_STATE 与原 ACCEPT；复用 `send_resume_state`/`send_state_reason`。
- `crates/asend-core/tests/m0_3_files.rs`：新增 `concurrent_resume_busy_and_same_id_replay`（先写红灯：缺 `resume_at`/`Busy`）。
- `crates/asend-core/tests/m0_3_transfer_control.rs`：新增等待 D 时同 ID 重放并继续传输至 SAVED 的网络级测试（实现后补充）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 83 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 34 passed, 0 failed |

## 未测项与已知限制

- 原 C 身份严格绑定：当前跨控制连接恢复入口未实现，重放仅依赖 Armed+票据有效未消费，未验证不同 C 的重放拒绝；跨 C 重连需后续入口支持。
- 首次 RESUME 进入 Recover 的窗口内同 ID 也返回 BUSY；ACCEPT 后相同 ID 才重放。
- 重放记录无自动清理；长期会累积每个 epoch 的区间行。
- 未做人工确认 300s、恢复报告 30s、CHECK 异步 60s、REJECT/错误帧、正式基准/双机/断电/Windows/NFC/K06/M0 复核。
- 回退：还原 files/receive/common 修改，移除新测试与表结构，删除本证据并还原 WORK/OpenSpec 勾选。
