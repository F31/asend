## Why

当前过期/错误/已消费票据统一返回 TicketInvalid，无法区分过期提示；接收外层也只对 TicketInvalid 保持控制通道。

## What Changes

- 新增 `FileError::TicketExpired`；`consume_ticket` 在票据值/epoch/未消费匹配但超过 expires 时返回 TicketExpired（仍计入失败次数），其他失败保持 TicketInvalid。
- 接收循环对 TicketExpired 与 TicketInvalid 一样丢弃当前 D 并继续外层等待，不关闭控制面。
- 更新过期票据断言。

## Capabilities
### New Capabilities
- `m0-4-ticket-expiry`: 票据过期区分与接收处理。

## Impact
- 修改 `files.rs`、`transfer/receive.rs`；更新 `tests/m0_3_files_wire.rs`；更新 WORK/OpenSpec。
