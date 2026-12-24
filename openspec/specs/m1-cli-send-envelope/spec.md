# m1-cli-send-envelope Specification

## Purpose
TBD - created by archiving change m1-cli-send-envelope. Update Purpose after archive.
## Requirements
### Requirement: CLI 发送 Envelope
`asend-cli send` MUST 完成单条文本 Envelope 的 TLS 业务连接、发送与同 message_id Receipt 校验；缺参/非法值 MUST 退出2；成功 MUST 输出 `sent message=<32hex> result=<n> endpoint=<64hex>` 且不输出正文。

#### Scenario: 发送到运行节点
- **WHEN** 已信任客户端目录执行 send 指向运行节点
- **THEN** 退出0，输出 result=2 与节点 endpoint，节点新入库 count=2 并输出 envelope duplicate=false count=2 receipt=true

#### Scenario: 缺少参数
- **WHEN** 无参数运行 send
- **THEN** stderr 含 usage: asend-cli send 且退出2

