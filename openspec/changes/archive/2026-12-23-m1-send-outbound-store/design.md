## Context
MessageStore 已有 prepare_outbound/apply_receipt/delivery；CLI send 已发送 Envelope 并收到 Receipt。本卡把发送流程接入本地 SQLite 状态机。

## Goals / Non-Goals
**Goals:** 固定/自动消息ID；发送前 Queued 落库；回执应用 Delivered；连接失败保留 Queued；成功后测试查询持久状态；失败退出1。
**Non-Goals:** 自动后台重试/定时器/队列扫描/Unknown 超时/取消/多收件人/群组、Receipt 冲突语义扩展、配对流程、双机验收。

## Decisions
1. prepare_outbound 在 connect_business 之前执行，确保网络发送前已有 durable snapshot；失败保留 queued。
2. apply_receipt 使用 sender/target/server pin 与实际 peer endpoint 相同值；要求最终 Delivered 才算成功。
3. --message-id/--conversation-id 显式提供时用于固定重试标识；本次未实现自动重发循环。
