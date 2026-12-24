# m0-4-rx-slot Specification

## Purpose
TBD - created by archiving change m0-4-rx-slot. Update Purpose after archive.
## Requirements
### Requirement: D 接收 Rx 槽位背压
attach_load 的数据通道在接收 OPEN MUST 预留一个 Rx 文件槽；槽耗尽 MUST 返回 FileSlotsExhausted 且不消费票据；通道丢弃 MUST 归还槽位；释放后可成功 OPEN 同票据。

#### Scenario: 四槽已满后拒绝并在释放后成功
- **WHEN** 已占用 4 个 Rx 槽，接收端 receive_open，随后释放槽并重连同票据
- **THEN** 首次返回 FileSlotsExhausted 且票据未消费；释放后 receive_open 成功且 rx_slots=1，丢弃后回到 0

