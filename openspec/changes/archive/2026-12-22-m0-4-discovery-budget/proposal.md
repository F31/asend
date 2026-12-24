## Why

发现响应方目前每次收到 Probe 立即应答，无速率限制与同来源+probe_id 5 秒去重，易被放大利用并违反 P03/K13 预算约束。

## What Changes

- 新增 `DiscoveryResponder`：每接口令牌桶每秒 8、突发 16（毫秒令牌精度）；同来源 IP 与 probe_id 自首次应答起 5 秒去重；重复先去重不消耗令牌；提供 `response_for` 纯决策和 `respond_once` 异步收发作答。
- 新增令牌桶突发/补充与去重测试。

## Capabilities
### New Capabilities
- `m0-4-discovery-budget`: 发现应答速率与去重预算。

## Impact
- 修改 `discovery.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
