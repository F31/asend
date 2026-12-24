# m0-4-business-timeout Specification

## Purpose
TBD - created by archiving change m0-4-business-timeout. Update Purpose after archive.
## Requirements
### Requirement: 业务连接可配置帧级恢复读超时
BusinessConnection/BusinessReadHalf MUST 支持配置读超时；读超时 MUST 保留已读缓冲且连接 MUST 可继续接收；默认读超时 MUST 为 30 秒，握手步骤超时保持 10 秒；既有 send/receive/自动 Pong/生命周期与额度行为 MUST 保持。

#### Scenario: 空闲超时后继续 Ping/Pong
- **WHEN** 服务端把读超时设为 60ms 并空闲触发超时，随后客户端发送 Ping
- **THEN** 第一次 receive 返回读超时错误；第二次 receive 收到 Ping 并自动回 Pong；客户端收到 Pong

