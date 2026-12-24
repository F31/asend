# m0-4-check-cancel Specification

## Purpose
TBD - created by archiving change m0-4-check-cancel. Update Purpose after archive.
## Requirements
### Requirement: 后台 CHECK 协作取消
后台 CHECK 哈希 MUST 在每块读写间检查取消标志，取消后 MUST 尽快返回 CheckCancelled；未取消时 MUST 产生与普通哈希一致的摘要；接收端超时/CANCEL MUST 置位取消标志。

#### Scenario: 已取消与未取消哈希
- **WHEN** 对 1 MiB 文件以已置位取消标志调用 blake3_file_cancellable
- **THEN** 返回 CheckCancelled
- **WHEN** 标志未置位
- **THEN** 返回大小与 blake3_32(content) 一致

