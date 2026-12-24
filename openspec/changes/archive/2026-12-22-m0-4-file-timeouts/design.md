## Context
BusinessReadHalf/DataReadHalf 均已帧缓冲可恢复，适合用 `tokio::time::timeout` 对等待控制帧/数据帧施加状态机超时。

## Goals / Non-Goals
**Goals:** 实现 MANIFEST 页、传输进度、READY 三个可配置超时与默认值；READY 超时落 PAUSED；不破坏既有流程。
**Non-Goals:** 人工确认 300s（当前自动接受）、恢复报告 30s、CHECK 异步检查耗时 60s（当前同步快速）、错误帧/REJECT、超时可观测事件。

## Decisions
1. `TransferTimeouts` 放在 transfer 模块并导出；新增 `receive_file_transfer_with_timeouts` 与 `receive_file_transfer_scheduled_with_timeouts`；原接口默认 30/60/60 秒。
2. MANIFEST 页 `timeout(manifest_page, receive_control)`；数据接收前 `data.set_read_timeout(progress)`；READY 等待 `timeout(ready, receive_control)` 超时调用 `pause_on_disconnect`。
3. 超时错误返回 FileError::Io("manifest timeout"/"ready timeout")；数据进度超时沿用现有 data receive Err 暂停分支。
