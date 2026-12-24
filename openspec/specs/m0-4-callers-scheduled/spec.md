# m0-4-callers-scheduled Specification

## Purpose
TBD - created by archiving change m0-4-callers-scheduled. Update Purpose after archive.
## Requirements
### Requirement: 仓库内调用方使用 scheduled API
仓库内文件传输与群组调用方 MUST 使用 `*_scheduled` 接口经 TrafficScheduler 排队；直发接口 MAY 保留为兼容包装但 MUST NOT 被仓库内调用方使用。

#### Scenario: 文件与群组回归均走 scheduled
- **WHEN** 运行文件控制/超时/策略/确认与群组并发测试
- **THEN** 全部经 scheduled 接口完成并通过，仓库内无直发文件/群组调用

