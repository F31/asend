# m1-core-snapshot Specification

## Purpose
TBD - created by archiving change m1-core-snapshot. Update Purpose after archive.
## Requirements
### Requirement: 核心只读脱敏快照
核心 `read_snapshot` MUST 返回 StoreCounts 与脱敏 DeliverySnapshot 列表；CLI console MUST 通过核心接口输出相同脱敏元数据且不包含正文。

#### Scenario: console 使用核心快照
- **WHEN** 运行 console Queued 投递与损坏库/缺失库测试
- **THEN** 输出与退出码保持通过

