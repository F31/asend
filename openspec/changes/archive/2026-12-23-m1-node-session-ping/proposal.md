## Why

CLI 接受成功即丢弃连接，业务通道不可用；需要保持会话并并发处理已批准对端的 Ping，验证业务消息路径。

## What Changes

- 接受循环改为 JoinSet 管理每连接任务，成功握手后打印 accepted peer 并 spawn serve_connection，同时继续接受其他连接；关机信号后 abort_all 并等待任务退出再保存绑定。
- serve_connection 设 30s 读超时，循环 receive：Ping 打印 `asend-node ping nonce=N`（Pong 由 BusinessReadHalf 读层自动回写）；Pong 忽略；其他消息打印 unsupported 并结束；连接关闭安静结束，其他错误打印 connection failed。
- 测试扩展：首个客户端发送 Ping 42，断言节点输出 ping nonce=42 且收到 Pong 42；保持首连接时再接入第二客户端发送 Ping 43，断言并发接受与 Pong 43；随后重启持久化路径不变。

## Capabilities
### New Capabilities
- `m1-node-session-ping`: node 会话 Ping 处理与并发连接。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
