## Why

全局调度器混合多个端点的 C/M/D 工作，而当前驱动一次取批会全部写入单条连接，跨连接共用调度器时可能把其他端点的工作发到错误连接。需要按端点隔离取批，并让 scheduled 文件传输使用端点范围驱动。

## What Changes

- 调度器新增 `drain_batch_for`/`drain_data_batch_for` 按端点取批；保留原有全局取批接口。
- 驱动新增 `pump_business_for`/`pump_data_for` 端点范围泵送；`TransferIo` 调度模式改用端点范围泵送。
- 测试验证多端点队列隔离及跨端点工作不被单连接消费。

## Capabilities
### New Capabilities
- `m0-4-endpoint-isolation`: 调度与驱动按端点隔离。

## Impact
- 修改 `scheduler.rs`、`driver.rs`、`transfer_io.rs`；新增 `tests/m0_4_endpoint_isolation.rs`，更新 scheduled 传输测试。
