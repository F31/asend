## Why

DataWriteHalf 的写超时仍以 `timeout(write_all)` 实现，帧中途超时会丢失已写进度或使后续帧边界失配。需要在写半部保留未完成帧，后续可显式 flush 或对同一帧重试续写而不重复发送。

## What Changes

- DataWriteHalf 保存 pending 帧与已写偏移；发送循环按 `write` 返回字节推进偏移，超时返回错误但保留状态。
- 同一帧重试 MUST 续写剩余字节而非重新发送整帧；不同帧发送前 MUST 先完成旧 pending 帧。
- 新增 `has_pending_write`/`flush_pending` API（DataWriteHalf 与 DataChannel 委托）。
- 新增大帧短写超时后重试同帧、对端仅收到一次且后续正常发送的测试。

## Capabilities
### New Capabilities
- `m0-4-write-recovery`: DataChannel 写超时部分帧恢复。

## Impact
- 修改 `data.rs`；扩展 `tests/m0_4_data_duplex.rs`；更新 WORK/OpenSpec。
