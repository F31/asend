## Why

固定群已有 MessageStore 群保存/加载/撤权，但缺少 CLI 管理入口；M1 群配置需要可检查与撤权。

## What Changes

- 新增 `group-save`：--data-dir/--conversation-id/--epoch(默认1,>0)/--member D:P:E(可重复)；调用 save_group，输出 `group saved epoch=N members=N`；缺参/非法退出2。
- 新增 `group-show`：--data-dir/--conversation-id；db 不存在或未找到输出 `group not found` 退出1；输出群头与每个成员 subject/endpoint/revoked。
- 新增 `group-revoke`：--data-dir/--conversation-id/--domain/--peer；调用 revoke_group_member，输出 `group revoked=<bool>`，未变更退出1；缺参/非法退出2。
- 测试：保存 epoch2/成员1 → 展示 epoch/members/revoked=false → 撤权 true → 展示 revoked=true；缺失群展示退出1。

## Capabilities
### New Capabilities
- `m1-cli-group-store`: CLI 群成员保存/展示/撤权。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
