## Why

group scheduled 分发直接接收裸 HashMap，缺少校验与成员键完整性配置入口；零主体/零键与缺失键容易到发送时才失败。

## What Changes

- 新增 `GroupEndpointKeys`：insert 校验零主体/零键；get；validate_for(group, sender) 检查非发送成员均有键；支持 `From<HashMap>`。
- `dispatch_fixed_group_scheduled` 改为接收 `&GroupEndpointKeys`，调度前统一 validate_for。
- 新增零值拒绝、缺失键与完整配置测试；更新既有调用。

## Capabilities
### New Capabilities
- `m0-4-group-keys`: group 端点键配置入口与校验。

## Impact
- 修改 `group.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
