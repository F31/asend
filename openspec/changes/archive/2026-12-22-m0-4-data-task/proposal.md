## Why

DataChannel 已有读/写半部与帧缓冲读，但缺少类似 BusinessDuplex 的高层任务封装：调用方仍需自行搭建读写任务、调度泵送与压力采样循环。需要提供 DataDuplex 统一管理并发接收、出站命令、定时泵送与停止。

## What Changes

- 驱动新增 `DataSink`（兼容 DataChannel 与 DataWriteHalf），数据泵送改为泛型安全发送。
- 新增 `DataDuplex`：读任务交付入站 D 帧，写任务处理出站命令、定时泵送共享调度器当前端点数据并采样压力，支持 shutdown。
- 新增测试：外部调度 BLOCK 定时泵送与命令 BLOCK 并发发送、双向接收、额度归零与停止。

## Capabilities
### New Capabilities
- `m0-4-data-task`: DataChannel 双工任务封装。

## Impact
- 修改 `driver.rs`、`data.rs`、`lib.rs`；新增 `duplex.rs` 中 DataDuplex 或独立 `data_duplex.rs` 与测试；更新 WORK/OpenSpec。
