## Why

M0.4ak 提供 reclaim_expired，但需调用方自行触发；PressureSamplerTask/DataDuplex 已周期调用 sample_pressure，应在采样时按配置自动回收。

## What Changes

- TrafficScheduler 增加可选 `queue_max_age` 配置与 `with_queue_max_age` 构建方法（默认关闭，兼容现有行为）。
- `sample_pressure(now)` 开头若配置了 max_age 则先执行 reclaim_expired，再计算压力与拥塞。
- 新增采样自动回收测试。

## Capabilities
### New Capabilities
- `m0-4-queue-reclaim-auto`: 采样周期自动回收过期队列。

## Impact
- 修改 `scheduler.rs`；扩展 `tests/m0_4_scheduler.rs`；更新 WORK/OpenSpec。
