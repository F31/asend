# m0-4-rx-load Specification

## Purpose
TBD - created by archiving change m0-4-rx-load. Update Purpose after archive.
## Requirements
### Requirement: 高层接收挂接 Rx 槽
receive_file_transfer_with_load MUST 在接收 D 通道后、OPEN 校验前挂接 LoadControl；成功接收期间 MUST 占用并峰值计到 1 个 Rx 槽，通道丢弃后 MUST 归零。

#### Scenario: 带 LoadControl 完整接收
- **WHEN** 调用 receive_file_transfer_with_load 接收一个文件并完成 SAVED
- **THEN** load 峰值 rx_slots=1、结束 rx_slots=0，文件保存成功

