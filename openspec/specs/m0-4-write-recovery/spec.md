# m0-4-write-recovery Specification

## Purpose
TBD - created by archiving change m0-4-write-recovery. Update Purpose after archive.
## Requirements
### Requirement: 写超时部分帧保留与同帧重试
DataWriteHalf MUST 在写超时时保留未完成帧字节与已写偏移；同一编码帧重试 MUST 只续写剩余字节且对端只收到一帧；不同帧 MUST 先完成旧 pending 帧；MUST 提供 pending 查询与显式 flush。

#### Scenario: 大帧短超时后重试
- **WHEN** 发送大 BLOCK 在 1ms 写超时下失败保留 pending，随后提高超时并以同一 BLOCK 重试
- **THEN** 对端仅收到一次该 BLOCK，随后下一 BLOCK 正常收到；pending 清空

