# m0-4-pause-resume Specification

## Purpose
TBD - created by archiving change m0-4-pause-resume. Update Purpose after archive.
## Requirements
### Requirement: 暂停队列可恢复重新入轮
调度器 MUST 支持暂停所有排队工作并释放预算，且 MUST 在恢复时重新申请预算并按原类别/端点重新入队；预算不足 MUST 整体保持暂停状态不丢失；撤权项 MUST 被丢弃并计数；非 Running 状态 MUST 拒绝恢复。

#### Scenario: 暂停后恢复所有类别
- **WHEN** 控制、应用、数据工作各一项入队后暂停并恢复
- **THEN** 暂停时队列为空且预算归零；恢复返回3项并可分别取回，完成后预算归零

#### Scenario: 预算不足回滚
- **WHEN** 暂停一项控制工作后控制队列被占满再尝试恢复
- **THEN** 恢复返回 TooManyItems，暂停项保持1且已占队列不变

