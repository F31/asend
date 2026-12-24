# m0-4-mdns-responder Specification

## Purpose
TBD - created by archiving change m0-4-mdns-responder. Update Purpose after archive.
## Requirements
### Requirement: mDNS 查询响应与已知答案抑制
UDP mDNS 后端 MUST 对 QR=0 查询按问题服务名回复已注册广告，MUST 解析查询 PTR 已知答案并在同服务/同实例且 known_ttl*2 > 广告 TTL 时抑制该广告响应；MUST 提供带读超时的 respond_once。

#### Scenario: 查询回应
- **WHEN** 已注册 T 广告后向服务端发送 T 服务 PTR 查询
- **THEN** respond_once 返回 true，客户端收到可解析候选（端口/标签一致）

#### Scenario: 已知答案抑制
- **WHEN** 查询携带同实例 TTL=120 已知答案（广告 TTL=120）或 TTL=10
- **THEN** 前者不回应 recv 超时；后者回应并可解析候选

