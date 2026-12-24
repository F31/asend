## Why

固定群逐目标串行连接/收发，一个慢目标会阻塞其他成员；backlog 2.6 要求并发群分发。

## What Changes

- dispatch_fixed_group_inner 为每个在线目标克隆 BindingStore/身份/配置/信封并并发执行 connect+exchange（JoinSet），按目标索引收集结果。
- 主流程按原目标顺序应用结果：绑定激活、begin_attempt、apply_receipt/mark_unknown，保持 delivered/offline/failed 与快照顺序。
- 新增两成员各延迟 400ms 握手的并发测试，断言总耗时 <700ms 且两者均送达。

## Capabilities
### New Capabilities
- `m0-4-group-concurrent`: 固定群并发目标分发。

## Impact
- 修改 `group.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
