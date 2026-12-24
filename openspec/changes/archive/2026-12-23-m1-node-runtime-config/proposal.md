## Why

`asend-cli node` 目前只能用 RuntimeConfig 默认值；无头部署需要显式设置并发、采样周期与停机超时，并对非法值快速失败。

## What Changes

- node 子命令支持 `--concurrency N`（1..=100000）、`--sample-ms N`（>0）、`--shutdown-ms N`（>0）；缺失值/未知参数/非法/零值输出错误与 usage 到 stderr 并退出2。
- ready 行输出 concurrency、sample_ms、shutdown_ms 及安全默认 extensions/public/uploads=false。
- 新增子进程测试：合法 flags 生效并 SIGTERM 退出143；零/未知 flags 退出2。

## Capabilities
### New Capabilities
- `m1-node-runtime-config`: 无头 node CLI 运行参数。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
