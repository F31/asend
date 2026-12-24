## Why

等级1协议只承诺尽力发送与本地记录，无成功回执；CLI send 原先仅支持等级2/3。

## What Changes

- MessageStore 新增 complete_local_write(sender,target,target_endpoint,message_id)：仅等级1投递；Queued/Sending/AckWait/Unknown→LOCAL_WRITE，已 LocalWrite 幂等，已更强状态不降级；receipt_result 清空/保留；未知投递返回 DeliveryNotFound，非等级1返回 BadFrame。
- send 接受 `--delivery 1|2|3`（其他值退出2）；等级1发送 Envelope 后不等待 Receipt，调用 complete_local_write 并输出 `sent message=<hex> result=none endpoint=<hex> state=local_write`；重试仅覆盖连接/发送失败，成功一次即结束。
- 测试扩展：等级1发送断言节点入库 count=4 且 receipt=false、客户端 outbound LocalWrite/receipt_result=None、输出 state=local_write；重启去重 count=4；非法 delivery 改为0退出2。

## Capabilities
### New Capabilities
- `m1-send-delivery-one`: CLI send 等级1本地写完成。

## Impact
- 修改 `storage.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
