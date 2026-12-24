# m0-4-resume-report Specification

## Purpose
TBD - created by archiving change m0-4-resume-report. Update Purpose after archive.
## Requirements
### Requirement: 恢复报告总时限
RESUME_STATE 完整列表 MUST 在单个 `manifest_page`（默认 30s）总时限内收齐；超过总时限 MUST 返回 resume state timeout 并丢弃半份列表，MUST 不继续接受/打开 D。

#### Scenario: 多页回复超过总时限
- **WHEN** 接收方逐页延迟发送 ResumeState 且总耗时超过 manifest_page 超时
- **THEN** 发送端在总时限后返回 Io("resume state timeout")

