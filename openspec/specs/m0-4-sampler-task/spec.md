# m0-4-sampler-task Specification

## Purpose
TBD - created by archiving change m0-4-sampler-task. Update Purpose after archive.
## Requirements
### Requirement: 共享调度器
TrafficScheduler MUST 可克隆且克隆共享同一调度状态；调度方法 MUST 线程安全且不跨 await 持锁；现有队列/额度/DRR/端点隔离行为 MUST 保持不变。

#### Scenario: 克隆共享状态
- **WHEN** 克隆调度器并在一个句柄提交/取批，另一句柄读取统计或采样
- **THEN** 两视图一致，额度与队列统计正确

### Requirement: 后台周期采样任务
`PressureSamplerTask` MUST 按固定间隔在后台调用压力采样；MUST 支持显式关闭并等待任务退出；零间隔 MUST 返回 `InvalidSize`。

#### Scenario: 后台三窗晋升
- **WHEN** 满端点队列运行后台任务（间隔 20ms）并等待
- **THEN** 连续三窗后级别晋升 L4 且并发 8→4；shutdown 后任务结束

