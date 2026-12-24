## Why

节点收到字段非法/目标不匹配/过期的 Envelope 时直接断开连接且不回执，发送方无法通过 Receipt 得到拒绝/过期结果；协议等级3要求拒绝 result=3、过期 result=4。

## What Changes

- serve_connection Envelope 存储/校验错误分支映射：Expired→(result=4, kind=expired)；BadFrame/InvalidTarget/IdConflict/ImmutableTargetViolation/QuotaExceeded/ClockUntrusted→(result=3, kind=rejected)；内部错误仍打印并关闭。
- 可回执时构造 Receipt(message_id 原样, result, endpoint_id=本地 endpoint) 发送（不落库），打印 `asend-node envelope rejected kind=<kind> result=<n>`（不含正文），随后结束该连接。
- 测试扩展：CLI send 故意发送错误 target，断言 send 退出1且 stderr 含 state Rejected，节点输出 accepted 与 `envelope rejected kind=rejected result=3`，客户端 messages.db 投递状态 Rejected。

## Capabilities
### New Capabilities
- `m1-node-envelope-reject`: Envelope 拒绝/过期回执。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
