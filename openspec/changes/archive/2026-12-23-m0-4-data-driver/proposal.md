## Why

M0.4d 仅驱动 BusinessConnection，且优先级/帧长/数据通道额度由调用方手工给出。需要将 D 通道帧、C/M 文件控制与群组消息统一按 K05.13 分类入队，按实际帧长预留额度，提供独立数据队列与文件槽额度，并加入周期采样组件。

## What Changes

- 协议层统一 `MAX_DATA_FRAME`、`Message::is_data_channel` 与 `message_frame_len`。
- 调度器新增 K05.13 消息优先级分类、`submit_classified_message`、独立数据队列（P4，按文件槽 Tx 额度预留/释放）及队列统计/压力计入。
- 驱动新增 `pump_data_once` 将数据批次写入真实 `DataChannel`，发送前复检生命周期与目标撤权；修正 Business 生命周期 Stopped 过滤。
- 新增 `PressureSampler` 周期采样组件，由调用循环按间隔驱动压力采样。
- 高层 `transfer.rs`/`group.rs` 默认发送路径仍直发，另立任务接入。

## Capabilities
### New Capabilities
- `m0-4-data-driver`: D 通道调度驱动、消息分类与周期压力采样。

## Impact
- 修改 `protocol/mod.rs`、`data.rs`、`load.rs`、`scheduler.rs`、`driver.rs`、`lib.rs`；新增 `sampler.rs` 与 `tests/m0_4_data_driver.rs`。
