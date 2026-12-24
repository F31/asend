## Why

P03/K13 要求发现响应在限流与去重后随机延迟 0～400 毫秒，当前 DiscoveryResponder 立即发送。

## What Changes

- 新增纯函数 `response_delay(seed)` 将 u16 映射到 0～400ms；`DiscoveryResponder::respond_once` 在应答前用 getrandom 种子并 sleep 该延迟。
- 新增边界映射测试与真实本机 UDP 一次应答集成测试。

## Capabilities
### New Capabilities
- `m0-4-response-delay`: 发现应答随机延迟。

## Impact
- 修改 `discovery.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
