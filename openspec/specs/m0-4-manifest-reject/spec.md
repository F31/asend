# m0-4-manifest-reject Specification

## Purpose
TBD - created by archiving change m0-4-manifest-reject. Update Purpose after archive.
## Requirements
### Requirement: 清单校验失败发送 REJECT
接收端 MUST 在 MANIFEST 条数与 OFFER 不符时发送 REJECT(INVALID_MANIFEST)，在清单摘要或总字节与 OFFER 不符时发送 REJECT(MANIFEST_MISMATCH)，并 MUST 保持任务不持久化。

#### Scenario: 摘要不匹配
- **WHEN** OFFER 声明错误 manifest_id，随后发送的 MANIFEST 条目计算出不同摘要
- **THEN** 接收者收到 REJECT(transfer_id, MANIFEST_MISMATCH)，接收返回 InvalidManifest，任务状态 Unknown

