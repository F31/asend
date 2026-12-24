## Context
FileManager.consume_ticket 已实现失败计数，三次后设置 ticket_consumed=1；DataChannel.receive_open 返回 TicketInvalid。接收循环此前用 `?` 直接终止控制面。

## Goals / Non-Goals
**Goals:** 票据失败仅关闭当前 D，控制通道继续；三次失败作废票据有测试；正确票据后续可正常进入 WRITING。
**Non-Goals:** 发送 STATE 错误帧、过期票据区分提示、并发票据/重放、正式基准/双机。

## Decisions
1. `data.receive_open` 返回 TicketInvalid 时 drop data 并 `continue 'outer`，复用已有等待 D/控制 select；其他 OPEN 错误保持返回。
2. 三次失败作废由现有 FileManager.consume_ticket 逻辑保证，新增行为测试固定该语义。
