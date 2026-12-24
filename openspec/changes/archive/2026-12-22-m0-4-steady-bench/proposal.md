## Why

1.5b2 要求 10 分钟稳态测量与独立周期 RSS 采样；单次短轮不能暴露长时间 RSS/延迟漂移与累计峰值。

## What Changes

- 使用已实现的周期 RSS 采样基准运行 64 轮 × 1 GiB 文件 × 10000 消息（约 10 分钟），每轮独立清理环境。
- 汇总 520 个 VmRSS 样本、64 GiB 总文件与 640000 消息，记录 failures、P99、RSS HWM 与峰值槽。
- 无产品代码改动。

## Capabilities
### New Capabilities
- `m0-4-steady-bench`: 约 10 分钟稳态回环测量。

## Impact
- 新增证据 `evidence/m0-4-steady-bench-001.md`；更新 WORK/OpenSpec。
