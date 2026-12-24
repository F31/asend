## Why

节点业务通道仅支持 Ping/Pong；M1 最小业务需要接收 Envelope、落 SQLite 去重并回执，且重启不重复入库。

## What Changes

- 接受模式打开 data-dir/messages.db（MessageStore，Arc 共享）；失败 `asend-node store failed` 退出1。连接任务取其 peer Hello 的 domain/peer 为 origin，以本节点 domain/peer 为本地 Subject，本地 endpoint 为回执 endpoint。
- serve_connection 处理 Envelope：调用 receive_envelope（当前毫秒），打印 `asend-node envelope duplicate=<bool> count=<n> receipt=<bool>`（不记录正文），有回执则发送 Receipt；存储/校验错误打印 `envelope rejected` 并关闭连接；重复投递返回相同回执。
- 测试：端到端发送 delivery=3 Envelope，断言输出、回执 result=2/endpoint，重复发送得到 duplicate=true 相同回执；messages.db 存在；重启后重发同 Envelope 仍 duplicate=true count=1 且回执相同。

## Capabilities
### New Capabilities
- `m1-node-envelope-receipt`: node Envelope 持久化去重与回执。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
