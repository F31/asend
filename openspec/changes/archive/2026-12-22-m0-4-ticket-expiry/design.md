## Context
consume_ticket 的 ok 条件把过期与错误混在一起；接收循环仅继续处理 TicketInvalid。

## Goals / Non-Goals
**Goals:** 明确区分过期错误；保持三次失败作废；接收不因过期票据关闭控制。
**Non-Goals:** 控制面发送 STATE 过期提示、原 C 绑定、人工确认 300s、CHECK 异步 60s、正式基准/双机。

## Decisions
1. base_ok=Armed+epoch匹配+票据值匹配+未消费；expired=base_ok && now>expires；失败都累计 failures/consumed 并返回 TicketExpired 或 TicketInvalid。
2. receive_open 错误匹配 TicketInvalid|TicketExpired 时 continue 'outer。
