# M0.4bh 暂停队列恢复重新入轮

- 日期：2026-12-22
- 范围：backlog 2.3c2b2b1，调度器可恢复暂停队列
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未做在途工作取消、暂停队列持久化、接收 CREDIT/字节窗口、默认接收入口强制挂 LoadControl、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：SchedulerInner 增 paused；QueueStats 增 paused_items；新增 pause_queued()（摘出控制/应用/数据排队项并释放预算、清空 DRR/端点轮转状态）与 resume_paused()（Running 才允许，逐项重申请控制/应用/Tx 槽预算，失败整体回滚，成功恢复类别/端点队列；撤权项丢弃并计入 dropped_revoked）；revoke 同步清理 paused；关机暂停统计包含已暂停项。
- `crates/asend-core/tests/m0_4_scheduler.rs`：新增 `paused_queues_requeue_on_resume_with_budgets_and_revocation`、`paused_queues_requeue_all_classes_and_rollback_on_budget_failure`（先写红灯缺方法/字段）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 119 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 71 passed, 0 failed |

## 未测项与已知限制

- 暂停队列仅在内存，进程重启丢失；未持久化。
- 尚未实现接收端 CREDIT/字节窗口（单独余项 2.3c2b2b2）。
- 默认 `receive_file_transfer*` 入口仍未强制挂 LoadControl（单独余项 2.3c2b2b3；现阶段只有 `_with_load` 入口挂载）。
- 在途工作未取消/未重新入轮；暂停只覆盖尚未 drain 的排队项。
- 未做并发暂停/恢复压力、正式基准、双机、断电、Windows/NFC/K06、M0 复核（NOT_RUN）。
- 回退：还原 `scheduler.rs` 与 `tests/m0_4_scheduler.rs`，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
