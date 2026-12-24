## Why

业务连接目前 send 与 receive 只能在同一可变借用下顺序调用，无法并发读写；需要可拆分的读写半部与后台双工循环，在不破坏现有 BusinessConnection API 的前提下支持并发接收、发送、定时泵送与压力采样。

## What Changes

- BusinessConnection 内部改用 TLS 读/写半部与共享写锁，新增 `into_split()` 返回 `BusinessReadHalf`/`BusinessWriteHalf`；接收方 Ping 自动 Pong 经共享写锁发送。
- 驱动 `BusinessSink` 抽象兼容 BusinessConnection 与 BusinessWriteHalf。
- 新增 `BusinessDuplex`：读任务交付入站消息，写任务处理出站发布、定时泵送调度队列并采样压力；支持 shutdown。
- 新增双工并发测试：对端 Ping、本端 Envelope 发送、自动 Pong、Receipt、外部调度 PING 定时泵送与停止。

## Capabilities
### New Capabilities
- `m0-4-business-duplex`: 业务连接双工读写循环。

## Impact
- 修改 `business.rs`、`driver.rs`、`lib.rs`；新增 `duplex.rs` 与 `tests/m0_4_business_duplex.rs`。
