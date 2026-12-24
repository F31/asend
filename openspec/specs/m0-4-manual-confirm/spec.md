# m0-4-manual-confirm Specification

## Purpose
TBD - created by archiving change m0-4-manual-confirm. Update Purpose after archive.
## Requirements
### Requirement: 清单后人工确认窗口
接收端在清单/摘要/策略校验后 MUST 支持人工确认回调；确认窗口 MUST 默认最多 300 秒；同意后 MUST 持久登记并发送 ACCEPT；拒绝 MUST 发送 REJECT(code) 且不落库；超时 MUST 发送 REJECT(CONFIRM_TIMEOUT)、返回 ConfirmTimeout 且不落库；未接受前控制断开 MUST 丢弃待确认邀请。

#### Scenario: 拒绝与超时
- **WHEN** 确认回调返回 Err("USER_DENIED") 或超过 confirm 时限
- **THEN** 发送 REJECT，任务保持 Unknown 且不持久化

#### Scenario: 控制断开
- **WHEN** 等待确认期间原控制连接关闭
- **THEN** 接收返回错误、任务 Unknown 且无 ACCEPT

#### Scenario: 同意
- **WHEN** 确认回调返回 Ok
- **THEN** 接收发送 ACCEPT，任务进入 ARMED

