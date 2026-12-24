# m0-4-response-delay Specification

## Purpose
TBD - created by archiving change m0-4-response-delay. Update Purpose after archive.
## Requirements
### Requirement: 发现应答随机延迟
DiscoveryResponder 对获准应答 MUST 在发送前等待 0～400 毫秒的随机延迟；拒绝或去重请求 MUST 不延迟不应答。

#### Scenario: 延迟有界与一次 UDP 应答
- **WHEN** 种子 0、400、401 映射延迟；客户端向 Responder 发送 Probe
- **THEN** 映射分别为 0、400、0ms 且任意种子 ≤400ms；客户端在 1 秒内收到正确处理后的 Response

