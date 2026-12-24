# m0-4-file-ticket Specification

## Purpose
TBD - created by archiving change m0-4-file-ticket. Update Purpose after archive.
## Requirements
### Requirement: 票据失败处理
OPEN 票据校验失败 MUST 关闭当前 D 连接且保持控制通道与任务状态；MUST 可继续等待新 D；同一票据连续三次失败后 MUST 作废，后续使用原票据 MUST 被拒绝；正确票据 MUST 仍可 OPEN 进入 WRITING。

#### Scenario: 错误票据后控制查询与正确票据恢复
- **WHEN** 用错误票据连接 D 并发送 OPEN，随后在控制通道发送 STATUS，再用正确票据连接新 D 发送 OPEN
- **THEN** STATUS 返回 ARMED；正确 OPEN 后状态变为 WRITING

#### Scenario: 三次失败作废票据
- **WHEN** 对同一未消费票据连续三次校验失败
- **THEN** 原票据后续校验返回 TicketInvalid

