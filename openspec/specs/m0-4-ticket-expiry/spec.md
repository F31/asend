# m0-4-ticket-expiry Specification

## Purpose
TBD - created by archiving change m0-4-ticket-expiry. Update Purpose after archive.
## Requirements
### Requirement: 票据过期区分
consume_ticket MUST 在票据、epoch、状态与未消费均匹配但已过期时返回 TicketExpired；其他失败 MUST 返回 TicketInvalid；过期失败 MUST 仍计入三次失败作废；接收端 MUST 关闭当前 D 并保持控制通道。

#### Scenario: 过期票据
- **WHEN** 有效未消费票据在 expires 之后提交 OPEN 校验
- **THEN** consume_ticket 返回 TicketExpired 而非 TicketInvalid

