# m0-4-group-scheduled Specification

## Purpose
TBD - created by archiving change m0-4-group-scheduled. Update Purpose after archive.
## Requirements
### Requirement: 固定群调度分发
固定群分发 MUST 支持经调度器逐端发送 Envelope 并接收回执；MUST 在执行任何存储写入前校验所有目标的端点键；缺失键 MUST 返回 `MissingEndpointKey` 且无消息/投递行；分发完成后 MUST 归还调度额度。

#### Scenario: 在线成员经调度器投递
- **WHEN** 两个在线成员和一个离线成员通过 `dispatch_fixed_group_scheduled` 分发
- **THEN** 在线成员各收到并提交一条消息，离线成员单列且投递保持 QUEUED；调度队列/在途/当前额度归零，应用峰值 ≥1

#### Scenario: 缺失端点键无部分写入
- **WHEN** 目标缺少端点键映射
- **THEN** 返回 `MissingEndpointKey`，消息与投递行计数为 0，调度队列/在途为 0

