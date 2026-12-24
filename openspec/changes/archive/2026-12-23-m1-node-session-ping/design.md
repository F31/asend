## Context
BusinessReadHalf 对 Ping 帧已在返回前自动写 Pong；CLI 只需保持连接并消费消息。此前连接立即丢弃导致业务通道关闭。

## Goals / Non-Goals
**Goals:** 每连接独立任务；并发接受并服务；Ping 输出 nonce 与自动 Pong；关闭/错误处理；关机 abort 任务；端到端并发 Ping 测试。
**Non-Goals:** Envelope/文件/群组业务处理、非 Ping 消息语义、消息持久化/去重、连接上限/背压/指标、优雅排空与重连、配对流程、双机验收。

## Decisions
1. 使用 tokio JoinSet 保存连接任务；accept 循环继续，select 同时回收已完成任务；关机 abort_all 后等待清空。
2. 不在 CLI 手工回 Pong，避免与读层自动回复重复；只记录 Ping 公开 nonce。
3. 非 Ping/Pong 消息目前打印 unsupported 并关闭连接，不声称支持业务消息；读超时 30s。
