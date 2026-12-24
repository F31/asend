# m0-4-control-binding Specification

## Purpose
TBD - created by archiving change m0-4-control-binding. Update Purpose after archive.
## Requirements
### Requirement: 票据与恢复重放绑定原控制连接
系统 MUST 为每次业务 TLS 连接生成双方一致且随机的 control_id；申请/恢复票据与 ACCEPT MUST 绑定当前 C；OPEN 消费票据 MUST 校验当前 C 为票据 owner；同一 resume_id 重放 MUST 仅在原 C 且票据有效未消费时返回原区间，否则 MUST 返回 STATE/InvalidState 且不改变状态。

#### Scenario: 原 C 重放与错 C 拒绝
- **WHEN** 由 C1 接受并建立 RESUME 后，使用同一 resume_id 从 C2 重放
- **THEN** C2 返回 InvalidState；C1 仍返回原 ResumeInfo

#### Scenario: 错 C 消费票据
- **WHEN** C2 使用 C1 的已签发票据消费
- **THEN** 返回 TicketInvalid 且票据未被消费

#### Scenario: 新 C 发起新恢复
- **WHEN** C2 用新 resume_id 发起恢复并接受
- **THEN** 重放绑定 C2，C1 重放被拒绝

