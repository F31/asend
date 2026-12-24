# M0.4aj DRR 未用份额借用与余额上限

- 日期：2026-12-22
- 范围：D03 DRR 未使用份额借用、最大合法调度单元余额上限
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**每端点独立 DRR 余额状态、超时自动回收、进程退出/句柄回收、真实 RSS/慢消费者、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：`refill_deficits` 按活跃优先级权重分配全部 15 份（floor + 余数按优先级补齐），`deficits` clamp 到 `MAX_CONTROL_FRAME`（65536 字节）。
- `crates/asend-core/tests/m0_4_scheduler.rs`：新增 `drr_borrows_unused_shares_for_active_priorities`（先红灯：旧实现第5项为 P4）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 99 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 48 passed, 0 failed |

## 未测项与已知限制

- 借用仅在当前 DRR 全局余额上生效；尚未按端点维护独立 DRR 余额/队列状态，端点定向取批和全局取批可能共享历史余额。
- 未做余额上限夹断的直接边界测试（最大单帧 65536 与借用总额 61440 目前不会触发 clamp，主要由其他项累积触发）。
- 未实现超时自动回收、每端点独立额度队列、进程信号/句柄/定时器退出超时。
- 余数按优先级顺序分配，可能使较高优先级多拿 1 个 4096 字节份额；属确定性策略选择，未验证比例长期公平性。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 scheduler 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
