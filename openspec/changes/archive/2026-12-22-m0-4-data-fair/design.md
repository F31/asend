## Context
`drain_data_batch` 仅按 FIFO 弹队首，多端点并发时可能连续发送同一端点块。

## Goals / Non-Goals
**Goals:** 全局 D 取批端点轮转；不改变端点定向取批语义。
**Non-Goals:** D 接收 Rx 槽位背压、暂停恢复重新入轮、2 MiB 清单预算、正式基准/双机。

## Decisions
1. SchedulerInner 增加 `last_data_endpoint`；全局取批优先匹配非上次端点，否则回退第一个匹配项；仅全局取批更新 last，定向取批不改变全局公平状态。
