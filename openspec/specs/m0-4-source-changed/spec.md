# m0-4-source-changed Specification

## Purpose
TBD - created by archiving change m0-4-source-changed. Update Purpose after archive.
## Requirements
### Requirement: 源变化检测与取消
发送端 MUST 在提交前复核源摘要；源内容或大小变化 MUST 发送 CANCEL 并返回 SOURCE_CHANGED，MUST 不发送 COMMIT。

#### Scenario: READY 前源文件内容变化
- **WHEN** 发送端发送块后、接收端发 DATA_READY 前源文件内容变化
- **THEN** 发送端收到 DATA_READY 后发送 CANCEL 并返回 SourceChanged，不提交

