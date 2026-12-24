# m1-assist-core Specification

## Purpose
TBD - created by archiving change m1-assist-core. Update Purpose after archive.
## Requirements
### Requirement: 核心辅助流程边界
辅助流程 MUST 仅对显式选定且当前可读的源生成带定位引用的 Claims；MUST 要求受众非空且满足数量/大小上限；点击引用与确认 MUST 再核权，撤回/失权/版本不符 MUST 失败；确认 MUST 要求显式 confirmed；MUST NOT 提供自动发送或把引用文本解释为指令。

#### Scenario: 冲突材料与撤回
- **WHEN** 选择两条冲突时间材料生成摘要/公告草稿，然后撤回其中一条
- **THEN** 草稿逐条引用两源；未确认被拒；撤回后引用/确认/重生成失败，重新选剩余源成功

