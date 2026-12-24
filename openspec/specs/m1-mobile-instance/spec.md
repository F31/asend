# m1-mobile-instance Specification

## Purpose
TBD - created by archiving change m1-mobile-instance. Update Purpose after archive.
## Requirements
### Requirement: 移动实例辅助流程
`MobileInstance` MUST 显式 open 并只读快照；缺失 db MUST 返回 NotFound 且不创建；close MUST 幂等并使后续 snapshot 返回 Closed；MUST NOT 输出消息正文。

#### Scenario: 生命周期与缺失库
- **WHEN** 空目录 open，随后在已有 Queued 记录的目录 open→snapshot→close→snapshot→reopen
- **THEN** 空目录 NotFound；快照返回计数与投递元数据；close 后 Closed；重复 close 与 reopen 正常

