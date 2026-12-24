# m1-node-envelope-receipt Specification

## Purpose
TBD - created by archiving change m1-node-envelope-receipt. Update Purpose after archive.
## Requirements
### Requirement: Envelope 持久化回执
node MUST 将已批准连接收到的合法 Envelope 按本地/来源 Subject 存入 data-dir/messages.db，重复投递 MUST 去重并返回相同 Receipt；MUST 打印不含正文的 duplicate/count/receipt 元数据行；重启后同 Envelope MUST 仍判重复且计数不变。

#### Scenario: 首次投递与重复投递
- **WHEN** 客户端发送 delivery=3 的合法 Envelope 两次
- **THEN** 节点先输出 duplicate=false count=1 receipt=true，再输出 duplicate=true count=1 receipt=true，两次 Receipt 相同且 result=2/endpoint 为本节点 endpoint

#### Scenario: 重启去重
- **WHEN** 节点重启后客户端重发同 Envelope
- **THEN** 节点输出 duplicate=true count=1 receipt=true 且回执与首次相同

