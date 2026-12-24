# M0.4be scheduled 恢复专项行为测试

- 日期：2026-12-22
- 范围：scheduled 接收/发送在 D 断开后的恢复行为覆盖（backlog 2.7）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**双机/断电/并发重放压力、正式基准/Windows/NFC/K06/M0 复核仍 NOT_RUN；无产品代码改动。**

## 变更文件

- `crates/asend-core/tests/m0_4_transfer_scheduled.rs`：新增 `scheduled_resume_uses_scheduler_and_completes_saved`；接收端用 scheduled receive，手动首块后断开 D，STATUS 重试确认 PAUSED，再调用 `resume_file_transfer_scheduled`；验证保存内容与双方调度统计/额度归零。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 115 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 68 passed, 0 failed |

## 未测项与已知限制

- 仅验证 scheduled 路径正常恢复至 Saved；未覆盖 resume_id 重放/BUSY 的 scheduled 网络组合（已有 FileManager/直接网络测试）。
- 依赖 STATUS 重试 2 秒时序稳定；未做高负载/双机恢复。
- 未实现双机/断电压力与正式基准验收。
- 回退：移除测试，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
