# m0-4-file-timeouts Specification

## Purpose
TBD - created by archiving change m0-4-file-timeouts. Update Purpose after archive.
## Requirements
### Requirement: 文件控制超时
接收端 MUST 支持可配置的清单页、传输进度与 READY 超时，默认分别为 30/60/60 秒；MANIFEST 下一页面超时 MUST 拒绝未接受邀请且不持久化任务；数据无进展超时 MUST 暂停；READY 等待 COMMIT 超时 MUST 转 PAUSED 并返回错误。

#### Scenario: 清单页超时不落库
- **WHEN** 发送 Offer 后不发送 Manifest，超过配置的 50ms manifest 超时
- **THEN** 接收返回 manifest timeout，任务状态仍 Unknown（无任务行）

#### Scenario: READY 超时暂停
- **WHEN** 数据与 DATA_END 完成并收到 DATA_READY 后不发送 COMMIT，超过配置的 80ms ready 超时
- **THEN** 接收返回 ready timeout，任务状态为 PAUSED

