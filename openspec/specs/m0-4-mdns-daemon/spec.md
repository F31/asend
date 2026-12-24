# m0-4-mdns-daemon Specification

## Purpose
TBD - created by archiving change m0-4-mdns-daemon. Update Purpose after archive.
## Requirements
### Requirement: mDNS 守护响应循环
UDP mDNS 后端 MUST 提供带停止原子标志与轮询超时的响应循环：MUST 持续接收查询并应答，超时 MUST 继续等待，停止标志为 true MUST 退出并返回累计应答数，非超时 IO 错误 MUST 返回后端错误。

#### Scenario: 持续响应后停止
- **WHEN** 线程运行 serve_loop，客户端发送 T 查询收到候选后将 stop 置 true
- **THEN** serve_loop 返回 answered>=1 且线程正常退出

