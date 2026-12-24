# m0-4-check-stage Specification

## Purpose
TBD - created by archiving change m0-4-check-stage. Update Purpose after archive.
## Requirements
### Requirement: CHECK 阶段超时
接收端 MUST 在 DATA_END 后进入 CHECK 并记录开始时间，在 check 超时内完成摘要后转 READY；超时 MUST 转 PAUSED 并返回 CheckTimeout，且 MUST 不发送 DATA_READY。

#### Scenario: 超时与正常校验
- **WHEN** 有效写入后 begin_check(2000)，在 60001ms 后 complete_check(timeout=60s)
- **THEN** 返回 CheckTimeout 且状态 PAUSED
- **WHEN** 在 1s 后 complete_check(timeout=60s) 且内容完整
- **THEN** 返回与清单一致的最终摘要且状态 READY

