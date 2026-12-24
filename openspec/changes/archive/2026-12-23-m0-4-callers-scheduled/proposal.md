## Why

文件与群组 scheduled API 已实现，但仓库内仍有测试/调用方走直发包装；默认调用路径应统一经过 TrafficScheduler/LoadControl 端点隔离队列，直发仅作为显式保留的兼容接口。

## What Changes

- 将全部仓库内文件传输测试调用从直发入口切换到 `send/receive/resume_file_transfer_scheduled*`（含 timeout/policy/confirmation 变体），并保留显式 scheduler/endpoint/target。
- 将群组并发测试切换到 `dispatch_fixed_group_scheduled` 并提供 GroupEndpointKeys。
- 清理不再使用的直发测试导入；直发公开函数保留但仓库内无调用方（bench 早已 scheduled）。

## Capabilities
### New Capabilities
- `m0-4-callers-scheduled`: 仓库内调用方默认走 scheduled 文件/群组接口。

## Impact
- 修改 `m0_2_discovery_group.rs`、`m0_3_transfer_control.rs`、`m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
