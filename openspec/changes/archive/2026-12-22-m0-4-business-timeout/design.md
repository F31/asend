## Context
业务帧为 4 字节长度前缀 + 帧；既有 BusinessConnection 使用 read_exact 每步 10 秒超时，超时取消可能丢失已读字节且断连语义重。DataReadHalf 的缓冲读已验证帧级可恢复。

## Goals / Non-Goals
**Goals:** 业务连接帧级可恢复读超时；可配置读超时；默认长连接 30s；保持握手超时 10s 与原收发语义。
**Non-Goals:** 无限空闲保活、业务写超时恢复（Business 写仍 timeout write_all）、文件控制状态机超时器、调用方默认切换。

## Decisions
1. BusinessReadHalf 自维护缓冲，循环先解析完整帧再分块 read，超时返回 Io("read timeout") 并保留缓冲；长度校验与原错误语义一致。
2. BusinessConnection 组合读/写半部；`seth_read_timeout` 委托；默认读超时 30s 与 DataChannel 一致，握手函数继续使用 HANDSHAKE_STEP_TIMEOUT。
3. 自动 Pong 仍使用共享写锁；不引入新的锁/线程模型。
