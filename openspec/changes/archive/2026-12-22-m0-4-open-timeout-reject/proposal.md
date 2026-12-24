## Why

接收端 ACCEPT 后等待 D OPEN 没有超时，发送方不打开 D 会无限挂起；发送端等待 ACCEPT 收到 REJECT 时只返回 INVALID_STATE，丢失拒绝原因。

## What Changes

- 接收等待 D 的 select 增加 `timeouts.ready` 开放超时，超时暂停任务并返回 Io("open timeout")。
- 发送端等待 ACCEPT/恢复 ACCEPT 时将匹配任务 ID 的 REJECT 映射为 `FileError::Rejected(code)`，其他帧保持 InvalidState。
- 新增等待 D 超时暂停测试与 REJECT 原因传递测试。

## Capabilities
### New Capabilities
- `m0-4-open-timeout-reject`: 等待 D 超时与拒绝原因。

## Impact
- 修改 `transfer/receive.rs`、`transfer/send.rs`、`files.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
