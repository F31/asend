## Context
现有 revoke/shutdown 清理路径可复用；WorkItem 已有 queued_at。

## Goals / Non-Goals
**Goals:** 按截止时间回收控制/app/data 队列项；正确释放额度；可观测计数。
**Non-Goals:** 后台定时自动调用策略、每端点独立 DRR 状态、在途超时取消（in-flight）、正式基准/双机。

## Decisions
1. cutoff = now.checked_sub(max_age) 或 UNIX_EPOCH；queued_at <= cutoff 回收；先锁内摘除并统计，锁外按类型释放 budget。
2. QueueStats 增加 `expired_reclaimed` 累计值。
