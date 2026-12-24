# M0.4i 共享调度器与后台周期采样任务

- 日期：2026-12-22
- 范围：M0.4i（TrafficScheduler 共享内部状态与 Clone；后台 `PressureSamplerTask` 定时采样/停止；既有调度行为回归）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**单连接双工读写循环、操作超时、每端点独立额度队列、调用方默认切换、错误注入测试、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：
  - 将队列/DRR/计数器状态迁入 `SchedulerInner`，`TrafficScheduler` 持有 `Arc<Mutex<SchedulerInner>>` 并派生 `Clone`；克隆共享同一调度状态。
  - 公开方法改为 `&self`（`submit_*`、`drain_*`、`complete`、`revoke`、`pause_queued_on_shutdown`、`sample_pressure`、`stats` 等），锁仅短暂持有且不跨 await；`LoadControl` 仍为共享 `Arc`。
  - 保持 P0 burst、P1～P4 DRR、端点过滤/轮转、额度预留释放、数据队列与文件槽语义；`revoke`/退出暂停在锁外归还预算。
- `crates/asend-core/src/sampler.rs`：
  - 新增 `PressureSamplerTask`：`spawn(scheduler, interval)` 用 tokio interval 周期调用 `sample_pressure(SystemTime::now())`，watch 通道接收停止信号；零间隔返回 `LoadError::InvalidSize`；Drop 时通道关闭使任务退出；`shutdown().await` 等待结束。
  - 既有 `PressureSampler::poll` 参数改为 `&TrafficScheduler`（方法已为 `&self`）。
- 测试：新增 `crates/asend-core/tests/m0_4_sampler_task.rs`；既有测试移除因 `&self` 而多余的 `mut`（功能未变）。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

先写 `m0_4_sampler_task` 测试运行，退出 101（缺少 `PressureSamplerTask` 与 `TrafficScheduler::clone`），确认红灯；实现共享调度器与后台任务后测试通过。随后全量 clippy 报测试中多余的 `mut`，清理测试变量并把 `PressureSampler::poll` 改为 `&TrafficScheduler` 后通过；未放宽产品逻辑。

## 覆盖内容

- 共享视图：主句柄和克隆句柄看到同一 `app_items=64` 队列统计。
- 校验：零间隔 `spawn` 返回 `InvalidSize`，不启动任务。
- 后台定时采样：满端点（64×4096）下 20ms 间隔任务连续三窗后晋升 L4 且并发 8→4；调用 `shutdown().await` 后任务结束，后续 60ms 内级别保持不变。
- 回归：既有调度器（P0 burst/DRR/端点隔离/撤权/退出）、数据驱动、文件 scheduled 传输、群组调度、配对/业务/存储等 67 个测试全部通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 67 通过（新增 m0_4_sampler_task 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 21 passed, 0 failed |

## 未测项与已知限制

- 调度器互斥锁仅支持同步短临界区；未验证高并发多线程竞争/公平性/锁饥饿；锁内不跨 await，但驱动 drain→send→complete 期间其他任务可观察 in-flight 与预算瞬时差异。
- 后台任务使用真实 tokio 定时器，未测 tokio paused time/时钟跳变；Drop 退出路径仅按 watch 语义实现，未单独做 Drop 测试（测试走 shutdown）。
- 单连接接收读写双工循环与操作超时仍未实现（余项 1.2b）；调用方默认切换、错误注入、每端点独立额度队列/DRR 借用、多任务 D 公平未做。
- 正式 10 GB/10000 条/3 轮/P99/资源基准、双机/断电/Windows/NFC/K06、独立实现互通与 M0 复核 NOT_RUN。
- 回退：恢复 scheduler 为独占字段实现、移除 PressureSamplerTask/新测试与测试 mut 清理，还原 OpenSpec/WORK 并删除本证据。
