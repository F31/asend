# m0-4-business-duplex Specification

## Purpose
TBD - created by archiving change m0-4-business-duplex. Update Purpose after archive.
## Requirements
### Requirement: 业务连接双工读写
BusinessConnection MUST 支持拆分为读/写半部以并发读写；读侧收到 Ping MUST 自动回 Pong；写侧 MUST 保持既有帧校验、生命周期与额度规则；原 BusinessConnection send/receive API MUST 保持兼容。

#### Scenario: 并发 Ping/Envelope/Receipt
- **WHEN** 对端发送 Ping，同时本端经 BusinessDuplex 发送 Envelope
- **THEN** 对端收到 Pong 与 Envelope 并回 Receipt；本端收到 Ping 与 Receipt；调度队列/在途/额度归零

### Requirement: 双工定时泵送
BusinessDuplex 写任务 MUST 按间隔泵送共享调度器中当前端点的工作并采样压力；外部提交工作 MUST 被定时发出；shutdown MUST 结束读写任务。

#### Scenario: 外部调度 PING 定时发送
- **WHEN** 向共享调度器提交当前端点 PING 后等待写任务 tick
- **THEN** 对端收到 PING 并回 Pong，本端收到 Pong；队列/在途/额度归零；shutdown 后任务退出

