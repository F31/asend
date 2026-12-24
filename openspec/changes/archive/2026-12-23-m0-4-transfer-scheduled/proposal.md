## Why

M0.4e 已提供调度分类、业务/数据驱动和周期采样，但文件传输高层仍直发。需要让文件控制面与 D 数据块可经统一调度器发送，同时保持既有直发接口兼容，并拆分过大的 transfer 文件以维持单一职责。

## What Changes

- 新增 `TransferIo` 适配层：直发或按调度器提交/泵送控制消息与数据消息，泵后复检生命周期与撤权。
- 文件传输新增 `send_file_transfer_scheduled`、`resume_file_transfer_scheduled`、`receive_file_transfer_scheduled`；原有直发 API 保留为包装。
- `transfer.rs` 拆分为 `transfer.rs`（API 包装）、`transfer/common.rs`、`transfer/send.rs`、`transfer/receive.rs`。
- 驱动在发送错误后继续完成批次剩余项，避免额度泄漏。

## Capabilities
### New Capabilities
- `m0-4-transfer-scheduled`: 文件传输经调度器发送与模块化。

## Impact
- 修改 `transfer.rs`（拆分为模块）、新增 `transfer_io.rs`、修改 `driver.rs`/`lib.rs`；新增 `tests/m0_4_transfer_scheduled.rs`。
- 群组调度、调用方默认切换、单连接端点隔离不在本卡。
