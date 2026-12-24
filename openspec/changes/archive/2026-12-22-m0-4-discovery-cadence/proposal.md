## Why

K13/P03 要求主动发现轮询间隔下限 30 秒并加 0～5 秒抖动，息屏/后台/低电量时停止周期轮询；当前只有手动 probe_once，无节奏状态。

## What Changes

- 新增 `DiscoveryCadence`：启动/重启以 30 秒 + Jitter（≤5 秒）设置到期时间；`is_due` 判断到期；`on_sent` 续排下一轮；`stop` 停止周期轮询；超限 jitter 拒绝。
- 新增节奏、抖动、到期与停止/重启测试。

## Capabilities
### New Capabilities
- `m0-4-discovery-cadence`: 主动发现轮询节奏控制。

## Impact
- 修改 `discovery.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
