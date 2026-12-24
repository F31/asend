# m0-4-async-check Specification

## Purpose
TBD - created by archiving change m0-4-async-check. Update Purpose after archive.
## Requirements
### Requirement: 后台 CHECK 与控制面并发
接收端 DATA_END 后 MUST 在后台执行摘要计算，期间 MUST 能处理 STATUS/CANCEL；check 超时 MUST 暂停并返回 CheckTimeout，MUST 不发送 DATA_READY；计算成功 MUST 在时限内提交 READY 并继续流程。

#### Scenario: CHECK 完成与超时
- **WHEN** 文件块完整且后台摘要计算成功
- **THEN** 状态 READY 并发送 DATA_READY，既有传输测试通过
- **WHEN** check 超时发生或收到 CANCEL
- **THEN** 超时转 PAUSED/STATE 或取消转 CANCELLED/STATE 并返回错误，不发送 DATA_READY

