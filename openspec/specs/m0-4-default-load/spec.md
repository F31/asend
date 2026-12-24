# m0-4-default-load Specification

## Purpose
TBD - created by archiving change m0-4-default-load. Update Purpose after archive.
## Requirements
### Requirement: 默认文件接收入口挂接 LoadControl
所有默认文件接收高层入口 MUST 要求调用方提供 `Arc<LoadControl>` 与本地 Subject，MUST 在读取清单时为每页预留 2MiB 预算，MUST 在 D accept 后、receive_open 前 attach_load 以占用 Rx 文件槽；D 通道丢弃时 MUST 归还槽位。

#### Scenario: 默认入口占用并归还 Rx 槽
- **WHEN** 使用默认 `receive_file_transfer` 并传入共享 LoadControl 完成一次接收
- **THEN** 传输期间峰值 rx_slots 为 1，完成后归零且文件保存成功

