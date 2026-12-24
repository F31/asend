# m0-4-slow-consumer Specification

## Purpose
TBD - created by archiving change m0-4-slow-consumer. Update Purpose after archive.
## Requirements
### Requirement: 慢消费者背压无丢失
DataDuplex 消费者暂停时 MUST 通过有界 inbox 与传输层背压阻塞后续发送；消费者恢复后 MUST 按序收到全部块且内容一致。

#### Scenario: 200 块慢消费
- **WHEN** 服务端发送 200 个 64 KiB 块，客户端 100ms 不调用 receive 后再全部接收
- **THEN** 100ms 时发送未全部完成；恢复后收到 200 块，首尾/序号/填充字节一致

