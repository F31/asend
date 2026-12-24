# m1-node-session-ping Specification

## Purpose
TBD - created by archiving change m1-node-session-ping. Update Purpose after archive.
## Requirements
### Requirement: 会话 Ping 与并发连接
node MUST 在握手成功后保持连接并并发处理多个已批准会话；收到 Ping MUST 自动回复同 nonce Pong 并打印 `asend-node ping nonce=N`；对端连接关闭 MUST 安静结束任务；关机 MUST 中止未完成连接任务后保存绑定。

#### Scenario: 两个并发会话
- **WHEN** 首客户端保持连接发送 Ping 42，第二客户端同时完成握手发送 Ping 43
- **THEN** 节点输出 ping nonce=42 与 ping nonce=43，两客户端各自收到同 nonce Pong，重启持久化测试仍通过

