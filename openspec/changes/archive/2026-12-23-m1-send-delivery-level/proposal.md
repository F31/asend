## Why

CLI send 固定 delivery=3；协议支持等级2 内存接纳 result=1 与等级3 持久收件 result=2，需要发送端可选择并正确应用对应回执状态。

## What Changes

- send 增 `--delivery 2|3`（默认3；其他值退出2）；Envelope.delivery 使用该值。
- 收到回执应用后按等级校验状态：等级2 必须 Accepted 并输出 `state=accepted`，等级3 必须 Delivered 输出 `state=delivered`；非预期状态（含 Rejected）仍报错退出1。
- 测试扩展：节点运行中发送等级2消息，断言 CLI 输出 result=1/state=accepted，节点入库 count=3，客户端 outbound 状态 Accepted/receipt_result=1；重启旧消息去重断言 count=3；非法 `--delivery 1` 退出2。

## Capabilities
### New Capabilities
- `m1-send-delivery-level`: CLI send 发送等级选择与回执状态。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
