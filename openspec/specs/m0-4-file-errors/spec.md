# m0-4-file-errors Specification

## Purpose
TBD - created by archiving change m0-4-file-errors. Update Purpose after archive.
## Requirements
### Requirement: 数据错误 STATE 上报
WRITING 数据接收出错时接收端 MUST 暂停任务、保持/转 PAUSED 并经控制通道发送 STATE(PAUSED, 当前代次, reason=错误原因)；发送端 MUST 能收到该原因；既有等待 RESUME 行为 MUST 保持。

#### Scenario: 摘要错误上报
- **WHEN** 发送带错误 digest 的首个 BLOCK
- **THEN** 发送端收到 State(PAUSED, epoch, reason 含 BLOCK_HASH_MISMATCH)，任务状态为 PAUSED

