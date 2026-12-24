# m0-4-queue-reclaim Specification

## Purpose
TBD - created by archiving change m0-4-queue-reclaim. Update Purpose after archive.
## Requirements
### Requirement: 调度队列超时回收
reclaim_expired MUST 回收 queued_at 早于等于 now-max_age 的控制/应用/数据排队项并释放对应预算；MUST 保留更新项；MUST 累计 expired_reclaimed。

#### Scenario: 旧项回收与新项保留
- **WHEN** 队列含旧控制/应用/数据项与新应用项，调用 reclaim_expired(now, 10s)
- **THEN** 回收 3 项，控制/数据/应用预算归还旧项，保留 1 个新应用项且可正常发送

