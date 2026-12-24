# m0-4-group-concurrent Specification

## Purpose
TBD - created by archiving change m0-4-group-concurrent. Update Purpose after archive.
## Requirements
### Requirement: 并发群分发
固定群分发 MUST 对在线目标并发执行连接与 envelope/receipt exchange；MUST 按原目标顺序汇总 delivered/offline/failed 与快照；MUST 保持端点 key 缺失在前置阶段拒绝。

#### Scenario: 两个慢目标并发握手
- **WHEN** 两个在线成员各自握手前延迟 400ms 并发起分发
- **THEN** 总耗时应小于 700ms，两个成员均 delivered 且无 failed

