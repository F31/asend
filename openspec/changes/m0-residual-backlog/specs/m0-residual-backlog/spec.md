## ADDED Requirements

### Requirement: M0 余项与验收跟踪
M0 余项 MUST 在活跃变更中保持未完成状态，直到对应实现、测试与独立证据完成；回环或双进程结果 MUST NOT 被当作双机、断电或独立实现验收。

#### Scenario: 未测项不得提前勾选
- **WHEN** 缺少双机、真实断电、Windows/NFC/K06 或独立实现证据
- **THEN** 对应任务保持未勾选并标 NOT_RUN

#### Scenario: 后续里程碑单独立项
- **WHEN** 开始 V0.10.1 附件 24 六步或 M0 后并行工作
- **THEN** 先新建独立变更并以 cases101.csv 与附件 25 作为验收门槛
