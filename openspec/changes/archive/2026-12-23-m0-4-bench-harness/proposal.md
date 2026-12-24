## Why

正式 M0 验收需要可重复的混合文件+消息负载运行器与可调参数；目前只有零散测试与单消息 a06 命令，缺少统一基准入口。

## What Changes

- `asend-bench` 新增 `m0-accept` 子命令：可配置 `--file-bytes`、`--messages`、`--rounds`、`--block-bytes`。
- 每轮并发运行 scheduled 文件传输与经 BusinessDuplex 的 Ping/Pong 消息延迟测量；共享发送侧 LoadControl/TrafficScheduler，端点隔离。
- 输出每轮 file_ms/file_bytes/messages/P50/P95/P99/max 延迟、峰值额度与 Linux VmHWM RSS（若可读），失败退出非 0。
- 本机回环冒烟运行；正式 10 GB/10000/3 轮与双机仍 NOT_RUN。

## Capabilities
### New Capabilities
- `m0-4-bench-harness`: 混合流量本地基准与验收入口。

## Impact
- 新增 `crates/asend-bench/src/m0.rs`，修改 `crates/asend-bench/src/main.rs`；更新 WORK/OpenSpec。
