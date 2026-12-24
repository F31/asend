## Context
TLS 字节流支持 `tokio::io::split`；调度器已可 Clone 且线程安全，适合由写任务共享并与读任务并发。

## Goals / Non-Goals
**Goals:** 读写并发；保留 BusinessConnection 现有顺序 API；Ping 自动 Pong；写任务定时泵送与采样；可停止。
**Non-Goals:** DataChannel 双工、取消安全读超时重定义、窗口/背压协议扩展、多连接运行时、默认调用方切换。

## Decisions
1. 握手仍使用完整 TlsStream，完成后 split；BusinessConnection 持有 ReadHalf 与 BusinessWriteHalf，Public API 委托，兼容现有调用方。
2. Reader/Writer 共享 `Arc<tokio::sync::Mutex<WriteHalf>>`；仅写帧时短锁，读不持锁。
3. 双工写任务通过命令通道接收出站消息并返回 oneshot 结果；定时 tick 调用端点范围泵送与压力采样。
4. 入站消息经有界通道交给调用方，提供背压；读/写任一侧关闭时通过 stop watch 终止另一侧。
