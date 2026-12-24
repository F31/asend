## Why

1.5 要求慢消费者背压验证；需要一个可重复测试证明消费者暂停时发送方被网络/TLS/有界 inbox 背压阻塞且恢复后不丢失、不乱序。

## What Changes

- 新增 DataDuplex 慢消费者测试：服务端连续发 200 个 64 KiB 块，客户端 100ms 不消费，断言发送未完成；随后全部接收并验证顺序/内容一致。
- 不改产品代码，验证现有有界 inbox 与 TLS 背压行为。

## Capabilities
### New Capabilities
- `m0-4-slow-consumer`: 慢消费者网络背压无丢失验证。

## Impact
- 扩展 `tests/m0_4_data_duplex.rs`；更新 WORK/OpenSpec。
