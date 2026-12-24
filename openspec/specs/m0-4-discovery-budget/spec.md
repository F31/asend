# m0-4-discovery-budget Specification

## Purpose
TBD - created by archiving change m0-4-discovery-budget. Update Purpose after archive.
## Requirements
### Requirement: 发现应答速率与去重
发现响应方 MUST 每接口令牌桶每秒 8、突发 16；对同来源 IP 与 probe_id MUST 在首次应答后 5 秒内去重；重复 Probe MUST 不消耗令牌且不应答。

#### Scenario: 突发与补充
- **WHEN** 同一时刻以不同 probe_id 发送 20 个 Probe，1 秒后再发送 12 个
- **THEN** 首批仅 16 个获得应答；1 秒后补充 8 个令牌并仅应答 8 个

#### Scenario: 5 秒去重
- **WHEN** 同来源同 probe_id 在 1 秒内重发，6 秒后再次发送
- **THEN** 1 秒内无应答；6 秒后允许应答

