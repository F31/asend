## Why

接收端在 OPEN 票据校验失败时直接以 `?` 结束整个传输控制流程；契约要求失败关闭新 D、三次失败作废未用票据，控制通道应继续可查询/恢复。需要处理 TicketInvalid 并继续等待新 D，同时验证三次失败后正确票据也被拒绝。

## What Changes

- 接收外层循环遇到 `FileError::TicketInvalid` 时丢弃当前 D 并继续等待新 D，不关闭控制连接；其他错误仍返回。
- 新增测试：错误票据 D 后控制 STATUS 仍返回 ARMED，新 D 使用正确票据 OPEN 后状态进入 WRITING。
- 补充测试：连续三次票据失败后原票据被标记作废。

## Capabilities
### New Capabilities
- `m0-4-file-ticket`: 票据失败处理与三次作废。

## Impact
- 修改 `transfer/receive.rs`、`tests/m0_3_files_wire.rs`；新增 `tests/m0_4_file_ticket.rs`；更新 WORK/OpenSpec。
