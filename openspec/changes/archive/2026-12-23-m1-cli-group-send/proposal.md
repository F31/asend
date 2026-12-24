## Why

节点已能接收 Envelope 与群消息存储，但没有群发送命令；固定群要求所有成员带外预置同一 conversation_id、名单与端点键，并逐端单播确认。

## What Changes

- 新增 `asend-cli send-group`：--data-dir/--domain/--peer/--conversation-id/--member（可重复）/--text；member 格式 DOMAIN:PEER:ENDPOINT:ADDR:KEY（支持含冒号的 ADDR）；缺参/非法退出2。
- 构造 FixedGroup（发送者+成员）、GroupEndpointKeys、地址映射与成员 pending 绑定；BusinessConfig 启用 envelope/durable_receipt/group_v1；模板 group_epoch=Some(1)、required=[durable_receipt,envelope,group_v1]、delivery=3；调用 dispatch_fixed_group_scheduled，输出 `sent-group delivered=N offline=N failed=N`，failed 非空退出1。
- node 接受模式 BusinessConfig 启用 group_v1。
- 测试：节点信任发送者后 send-group 发送到一个成员，断言退出0/delivered=1/offline=0/failed=0，节点入库 receipt=true；缺参退出2。

## Capabilities
### New Capabilities
- `m1-cli-group-send`: CLI 固定群发送与逐端回执。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
