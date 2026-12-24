# m0-4-ticket-state Specification

## Purpose
TBD - created by archiving change m0-4-ticket-state. Update Purpose after archive.
## Requirements
### Requirement: 过期票据 STATE 提示
接收端 OPEN 校验 MUST 使用当前时间判断票据过期；过期 MUST 发送 STATE(reason="TICKET_EXPIRED") 且 MUST 保持控制通道等待后续 D/控制消息。

#### Scenario: 长等待后过期票据
- **WHEN** 票据按 120 秒前时间签发，发送方随后用该票据 OPEN 数据通道
- **THEN** 发送方收到 state=ARMED、reason=TICKET_EXPIRED 的 STATE，控制连接未关闭

