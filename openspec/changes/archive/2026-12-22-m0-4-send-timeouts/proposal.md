## Why

接收端已有清单/进度/READY 超时，但发送端等待 ACCEPT、RESUME 回复、DATA_READY、SAVED 均无超时，对端失联时会无限挂起。

## What Changes

- 发送内部流程接收 `TransferTimeouts`：ACCEPT/恢复报告/恢复 ACCEPT 使用 `manifest_page`（30s 默认），DATA_READY/SAVED 使用 `ready`（60s 默认），超时返回 Io(...timeout)。
- 新增直接与 scheduled 的发送/恢复 `_with_timeouts` API，现有 API 使用默认超时。
- 新增接收方不回 ACCEPT 时发送端快速超时测试。

## Capabilities
### New Capabilities
- `m0-4-send-timeouts`: 发送端控制等待超时。

## Impact
- 修改 `transfer/send.rs`、`transfer.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
