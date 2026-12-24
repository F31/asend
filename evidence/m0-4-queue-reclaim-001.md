# M0.4ak 调度队列超时回收

- 日期：2026-12-22
- 范围：按排队时间回收过期控制/应用/数据项并归还预算
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现后台定时自动触发策略、在途工作超时取消、每端点独立 DRR 额度状态、进程信号/句柄/定时器回收、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：新增 `TrafficScheduler::reclaim_expired(now, max_age)`，摘除 `queued_at <= cutoff` 的控制/app/data 项并释放预算；`QueueStats` 增加 `expired_reclaimed`。
- `crates/asend-core/tests/m0_4_scheduler.rs`：新增 `expired_queued_items_are_reclaimed_and_budgets_released`（先红灯：缺方法与统计字段）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 100 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 49 passed, 0 failed |

## 未测项与已知限制

- 回收需要调用方按策略调用；未接入后台定时器/采样循环自动触发。
- 仅回收排队项，不处理 in-flight 超时取消；in-flight 计数与已在发送的槽由完成路径释放。
- 每端点独立 DRR 余额/队列尚未实现，仍是全局 DRR 余额。
- 系统时间回退时 cutoff 计算使用 `checked_sub` 回退到 UNIX_EPOCH，可能误回收全部队列；未做时钟回退测试。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 scheduler 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
