# M0.4an 采样周期自动回收过期队列

- 日期：2026-12-22
- 范围：配置 queue_max_age 后由 sample_pressure（含 PressureSamplerTask/DataDuplex 周期调用）自动回收过期排队项
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**默认 TrafficScheduler::new 不开启自动回收（需调用方选择 max_age 并配置）；未实现在途超时取消、进程信号/句柄/定时器回收、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：TrafficScheduler 增加 `queue_max_age: Option<Duration>` 与 `with_queue_max_age(max_age)`；`sample_pressure(now)` 开头若配置则调用 `reclaim_expired(now, max_age)`。
- `crates/asend-core/tests/m0_4_scheduler.rs`：新增 `pressure_sampling_reclaims_expired_when_max_age_configured`（先红灯：缺方法）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 103 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 52 passed, 0 failed |

## 未测项与已知限制

- 自动回收默认关闭，现有调用方需显式配置 `with_queue_max_age`；未修改 PressureSamplerTask/DataDuplex 默认参数。
- 未做真实周期任务（spawn 定时器）自动回收集成测试；测试直接调用 sample_pressure(now)，依靠现有周期调用路径。
- 仅回收排队项，不取消 in-flight；在途超时取消未实现。
- 未实现进程信号/句柄/定时器回收与退出超时。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 scheduler 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
