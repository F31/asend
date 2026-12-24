# m1-send-outbound-store Specification

## Purpose
TBD - created by archiving change m1-send-outbound-store. Update Purpose after archive.
## Requirements
### Requirement: 发送端 outbound 持久化
`asend-cli send` MUST 在连接前将 Envelope 以 Queued 落库 data-dir/messages.db；连接/发送失败 MUST 退出1且保留 Queued；收到匹配 Receipt 后 MUST 应用为 Delivered 并输出 `state=delivered`；MUST 支持可选 --message-id/--conversation-id（16字节hex）。

#### Scenario: 成功发送落库
- **WHEN** send 向运行节点发送文本并收到 Receipt
- **THEN** 输出含 state=delivered，客户端 messages.db 中该 message 状态 Delivered、receipt_result=2

#### Scenario: 连接失败保留 queued
- **WHEN** send 指向已关闭端口并指定固定 message-id
- **THEN** 退出1且 stderr 含 connect failed，客户端 messages.db 中该 message 状态 Queued

