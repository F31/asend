# m0-4-queue-reclaim-auto Specification

## Purpose
TBD - created by archiving change m0-4-queue-reclaim-auto. Update Purpose after archive.
## Requirements
### Requirement: 采样时自动回收过期队列
配置 queue_max_age 的调度器 MUST 在 sample_pressure(now) 时先回收 queued_at<=now-max_age 的排队项并释放额度；未配置时 MUST 保持原采样行为。

#### Scenario: 采样自动回收
- **WHEN** 配置 max_age=10s，提交旧控制/app 项与新 app 项并调用 sample_pressure(now)
- **THEN** 旧 2 项被回收（expired_reclaimed=2），新 app 项保留且额度正确

