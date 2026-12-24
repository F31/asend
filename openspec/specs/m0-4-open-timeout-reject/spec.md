# m0-4-open-timeout-reject Specification

## Purpose
TBD - created by archiving change m0-4-open-timeout-reject. Update Purpose after archive.
## Requirements
### Requirement: 等待 D OPEN 超时与 REJECT 原因
接收端 ACCEPT 后等待 D OPEN MUST 在 READY 超时后暂停任务并返回 open timeout；发送端等待 ACCEPT/恢复 ACCEPT 收到同任务 REJECT MUST 返回带 code 的 Rejected 错误。

#### Scenario: 发送方不打开 D
- **WHEN** 接收端已发送 ACCEPT 且发送方不打开 D，超过 ready 超时
- **THEN** 接收返回 Io("open timeout")，任务状态为 PAUSED

#### Scenario: 接收方拒绝
- **WHEN** 接收方在读取 OFFER/MANIFEST 后发送 REJECT(code=POLICY)
- **THEN** 发送返回 Rejected("POLICY")

