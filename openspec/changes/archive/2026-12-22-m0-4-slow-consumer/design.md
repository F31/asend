## Context
DataDuplex reader 使用容量 64 的有界 mpsc；读任务在通道满后阻塞，TLS/TCP 自然背压到发送端。

## Goals / Non-Goals
**Goals:** 验证消费者暂停时发送端被阻塞、恢复后 200 块全部保序不丢。
**Non-Goals:** 独立周期 RSS 采样、长时间 10 分钟稳态、真实慢磁盘/跨机背压、正式平台验收。

## Decisions
1. 服务端发送 200×64 KiB 块并通过 oneshot/mpsc 通知完成；客户端等待 100ms 后检查未完成，再逐块接收校验。
2. 使用 tokio 超时防止测试挂起；不修改 Duplex 实现，确认既有背压语义。
