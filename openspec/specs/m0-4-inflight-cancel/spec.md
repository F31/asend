# m0-4-inflight-cancel Specification

## Purpose
TBD - created by archiving change m0-4-inflight-cancel. Update Purpose after archive.
## Requirements
### Requirement: 在途工作超时取消与幂等完成
调度器 MUST 跟踪 drain 出的在途工作；MUST 支持按 id 显式取消与按开始时间超时取消并归还控制/应用/Tx 槽预算；重复或迟到 complete MUST 不重复释放预算；配置 in_flight_timeout 后 sample_pressure MUST 自动过期在途项。

#### Scenario: 超时与迟到 complete
- **WHEN** 控制/应用/数据工作在途超过时限并被过期，随后对原工作调用 complete
- **THEN** in_flight 归零、cancelled_in_flight 计数增加、预算归零且第二次 complete 不再改变预算

#### Scenario: 混合任务公平
- **WHEN** 同一调度器混合 P0 控制与两端点 P2 应用工作
- **THEN** P0 先服务且应用端点按 A/B 交替，全部完成后预算归零

