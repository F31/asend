# m0-4-shutdown-resources Specification

## Purpose
TBD - created by archiving change m0-4-shutdown-resources. Update Purpose after archive.
## Requirements
### Requirement: 停机资源回收与退出超时
停机过程 MUST 跟踪句柄/定时器并在正常完成前要求全部归还；资源未归还 MUST 返回 Busy；超过停机期限 MUST 强制停止并清零资源，报告 timed_out=true；缺失资源释放 MUST 返回 InvalidState。

#### Scenario: 未归还资源阻塞与正常完成
- **WHEN** 持有 1 个句柄和 1 个定时器，启动 100ms 停机并保存检查点，在 50ms 时完成
- **THEN** 返回 Busy；释放两者后 60ms 完成，timed_out=false 且资源为 0

#### Scenario: 停机超时强制退出
- **WHEN** 持有资源并在超过 100ms 期限后完成
- **THEN** 返回 Ok，timed_out=true，资源清零且状态 Stopped

