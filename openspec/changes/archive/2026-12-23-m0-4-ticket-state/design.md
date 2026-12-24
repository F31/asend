## Context
receive_file_transfer_io 的 now_ms 参数用于 offer/accept/OPEN；OPEN 可能远晚于 accept，必须使用当前时间判断过期。

## Goals / Non-Goals
**Goals:** 实时判断 OPEN 票据过期；过期发送 STATE reason 并保持控制；修复旧时间戳漏洞。
**Non-Goals:** 原生时间注入可配置时钟、原 C 绑定、人工确认 300s、CHECK异步、正式基准/双机。

## Decisions
1. accept 仍使用传入 now_ms（测试/调用方可控），receive_open 使用 current_ms()；正常调用中两者一致。
2. TicketExpired 发送 STATE(当前状态, epoch, reason "TICKET_EXPIRED") 后 continue 'outer；TicketInvalid 保持原静默继续。
