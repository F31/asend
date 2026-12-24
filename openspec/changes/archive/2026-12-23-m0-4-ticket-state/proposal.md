## Why

票据过期虽返回 TicketExpired，但接收端直接丢弃 D 不发送原因；且 OPEN 校验使用握手初始时间戳，长时间等待后的过期票据仍会被当成未过期。

## What Changes

- 接收 OPEN 校验改用 current_ms() 实时时间，避免旧时间戳误收过期票据。
- receive_open 返回 TicketExpired 时发送 STATE{state=当前状态, reason="TICKET_EXPIRED"} 后保持控制面继续等待新 D/TicketInvalid 仍静默继续。
- 新增网络测试：旧 now 生成过期票据，OPEN 后收到 ARMED/TICKET_EXPIRED STATE。

## Capabilities
### New Capabilities
- `m0-4-ticket-state`: 过期票据 STATE 提示与实时校验。

## Impact
- 修改 `transfer/receive.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
