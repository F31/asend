## Why

原基准仅轮末读取 VmHWM，无法观察运行过程中的 RSS 变化；1.5 要求独立周期采样。

## What Changes

- `m0-accept` 新增 `--sample-ms`（默认 100，须为正）周期读取 VmRSS；每轮独立启动/停止采样任务。
- 输出新增 rss_samples/rss_min_kb/rss_max_kb/rss_avg_kb，保留 VmHWM；默认参数兼容。
- 新增本机 64 MiB/100 消息/50ms 采样验证并记录输出。

## Capabilities
### New Capabilities
- `m0-4-rss-sampler`: 基准独立周期 RSS 采样。

## Impact
- 修改 `asend-bench/src/m0.rs`；更新 WORK/OpenSpec。
