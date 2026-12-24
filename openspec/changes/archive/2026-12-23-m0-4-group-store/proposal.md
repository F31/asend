## Why

FixedGroup 仅内存保存，重启丢失成员与撤权状态；展示顺序不确定。需要 SQLite 持久化群成员、撤权标记与稳定排序。

## What Changes

- MessageStore 增加 group_conversations/group_members 表及 save_group/revoke_group_member/load_group；保存按稳定展示顺序写入 display_order。
- FixedGroup 增加 restore(epoch) 与 sorted_members（按 domain/peer/endpoint 字节序）；新增 persist_group/revoke_group_member/load_fixed_group（加载时过滤 revoked）。
- 新增持久化顺序、撤权过滤、未知成员撤权 false、撤权成员被 NotMember 拒绝测试。

## Capabilities
### New Capabilities
- `m0-4-group-store`: 群成员持久化、撤权与展示排序。

## Impact
- 修改 `storage.rs`、`group.rs`；扩展 `tests/m0_2_discovery_group.rs`；更新 WORK/OpenSpec。
