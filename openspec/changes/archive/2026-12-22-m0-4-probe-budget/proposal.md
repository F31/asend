## Why

K04/P03 要求单接口主动质量探测每分钟 16 KiB，耗尽则走规则；当前无预算控制。

## What Changes

- 新增 `DiscoveryProbeBudget`：接口级字节令牌桶，容量/每分钟补充 16 KiB；`try_spend(now, bytes)` 先补充再扣费，拒绝零字节/溢出/不足。
- 新增预算耗尽、补充与时钟回退测试。

## Capabilities
### New Capabilities
- `m0-4-probe-budget`: 主动探测字节预算。

## Impact
- 修改 `discovery.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
