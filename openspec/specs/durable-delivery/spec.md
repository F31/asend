# durable-delivery Specification

## Purpose
TBD - created by archiving change m0-1-proof-loop. Update Purpose after archive.
## Requirements
### Requirement: 固定单目标持久投递
发送方 MUST 在发送前持久化固定目标端点、消息 ID、正文摘要与正文；MUST 使用 SQLite 单写、短事务，把接收端去重与收件写入放在同一事务；网络与文件操作 MUST 在事务外执行；提交前 MUST NOT 产生任何送达回执；提交后回执 MUST 绑定投递主体、消息 ID 与目标端点。

#### Scenario: 两个独立目录与幂等重投
- **WHEN** 两端各用独立数据目录完成一次投递，随后用相同 ID 与相同内容重投
- **THEN** 每个接收目录仅有 1 条收件记录，重投返回原结果，不新增行，不伪造第二次送达

#### Scenario: 同键异文冲突与跨端点回执
- **WHEN** 相同消息 ID 携带不同正文，或回执声称的端点/主体与目标不一致
- **THEN** 异文作为冲突拒绝且不覆盖原文；错误端点或重放自他端的回执被拒绝，原投递保持

#### Scenario: 提交与回执时序
- **WHEN** 接收端在事务提交前中断，或提交成功但首份回执丢失
- **THEN** 提交前中断不产生送达回执；提交后丢回执时重连重投仍只有一条收件记录且可按原 ID 查询

