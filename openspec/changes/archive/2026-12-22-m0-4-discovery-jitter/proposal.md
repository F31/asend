## Why

M0.4ae 仅接受调用方传入抖动；K13 要求主动轮询自动生成 0～5 秒随机抖动。

## What Changes

- 新增 `random_jitter(seed)` 映射 0～5000ms；内部 getrandom 读取种子。
- DiscoveryCadence 新增 `start_random`、`restart_random`、`on_sent_random`。
- 新增抖动边界与随机节奏测试。

## Capabilities
### New Capabilities
- `m0-4-discovery-jitter`: 主动发现随机抖动。

## Impact
- 修改 `discovery.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
