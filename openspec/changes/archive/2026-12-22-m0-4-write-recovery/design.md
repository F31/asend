## Context
D 帧以长度前缀定界；部分写入后必须按序补齐剩余字节，否则后续帧解析错位。

## Goals / Non-Goals
**Goals:** 写超时保留 pending 帧与偏移；同帧重试续写去重；显式 flush；不同帧先 flush 旧帧；API 兼容。
**Non-Goals:** 跨连接重启恢复、外部队列写重试、写半部并发多发送者、慢消费者 RSS 测量。

## Decisions
1. DataWriteHalf 增加 `pending: Option<Vec<u8>>` 与 `pending_offset`。
2. 写循环调用 `writer.write`，超时保留 pending/偏移并返回 `Io("write timeout")`；成功推进偏移，补完后清空。
3. `send` 在 pending 与新帧字节相同（同帧重试）时直接续写；不同时先 flush 旧帧。`flush_pending` 与 `has_pending_write` 供调用方显式控制。
