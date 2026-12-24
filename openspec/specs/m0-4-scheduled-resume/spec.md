# m0-4-scheduled-resume Specification

## Purpose
TBD - created by archiving change m0-4-scheduled-resume. Update Purpose after archive.
## Requirements
### Requirement: scheduled 恢复行为
接收端 MUST 支持经调度器接收并在 D 断开后经 STATUS 确认 PAUSED；发送端 MUST 能通过 resume_file_transfer_scheduled 续传并使任务达到 SAVED，且双方调度器统计/额度归零。

#### Scenario: 部分块后 scheduled 恢复
- **WHEN** 接收 scheduled 任务，发送首块后断开 D 并经 STATUS 确认 PAUSED，再调用 resume_file_transfer_scheduled
- **THEN** 恢复完成 SAVED，输出内容一致，双方 in_flight/Tx 槽归零

