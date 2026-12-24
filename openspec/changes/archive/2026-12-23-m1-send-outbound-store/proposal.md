## Why

CLI send 原先只在线发送不保留本地投递状态；发送前需持久化 outbound，连接失败应留下 Queued 供恢复，成功 Receipt 应落为 Delivered。

## What Changes

- send 支持可选 `--message-id HEX`/`--conversation-id HEX`（16字节hex，用于固定重试标识）；缺省仍本地生成。
- run_send 在连接前打开 data-dir/messages.db 并 `prepare_outbound(sender,target,server_pin,&envelope,now_ms)`；失败 `store failed` 退出1；连接失败保留 Queued。
- 收到同 message_id Receipt 后 `apply_receipt(...)` 校验并落库，要求 state=Delivered；成功输出追加 `state=delivered`。
- 测试：CLI send 成功后解析 message_id 并查客户端 MessageStore 得 Delivered/receipt_result=2；新增连接失败测试断言退出1且 outbound Queued。

## Capabilities
### New Capabilities
- `m1-send-outbound-store`: 发送端持久化 outbound 与回执应用。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
