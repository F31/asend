# m0-4-policy-reject Specification

## Purpose
TBD - created by archiving change m0-4-policy-reject. Update Purpose after archive.
## Requirements
### Requirement: 可配置清单策略拒绝
接收端 MUST 支持 ManifestPolicy 在落库前审查清单；拒绝 MUST 发送带 code 的 REJECT 并返回 Rejected(code)，且 MUST 不持久化任务；默认入口 MUST 保持接受全部原行为。

#### Scenario: 策略拒绝 POLICY
- **WHEN** 使用返回 Err("POLICY") 的策略接收有效 OFFER/MANIFEST
- **THEN** 发送 REJECT(code=POLICY)，接收返回 Rejected("POLICY")，任务状态 Unknown

