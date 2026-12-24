## Why

压力采样目前只能由调用方逐次轮询，且 TrafficScheduler 独占可变借用，无法由后台定时任务与连接驱动共享。需要把调度器状态改为可克隆共享的内部互斥状态，并提供可停止的后台采样任务。

## What Changes

- TrafficScheduler 内部状态迁入 `Arc<Mutex<SchedulerInner>>`，公开方法改为 `&self` 并实现 `Clone`；现有 `&mut` 调用方保持兼容。
- 新增 `PressureSamplerTask`：后台按固定间隔采样压力，支持停止与等待结束；零间隔返回 `InvalidSize`。
- 新增后台采样测试，验证克隆句柄共享状态、三窗晋升 L4、停止退出。

## Capabilities
### New Capabilities
- `m0-4-sampler-task`: 共享调度器与后台周期采样任务。

## Impact
- 重构 `scheduler.rs`、更新 `driver.rs`/`connection_io.rs` 签名兼容；扩展 `sampler.rs`；新增 `tests/m0_4_sampler_task.rs`。
