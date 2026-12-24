# m1-cli-group-store Specification

## Purpose
TBD - created by archiving change m1-cli-group-store. Update Purpose after archive.
## Requirements
### Requirement: CLI 群成员管理
`group-save` MUST 保存 conversation/epoch/members 并输出计数；`group-show` MUST 输出群头与成员 revoked 标记，缺失 MUST 退出1；`group-revoke` MUST 标记成员撤权并输出 `group revoked=<bool>`，未变更 MUST 退出1；缺参/非法 MUST 退出2。

#### Scenario: 保存展示撤权
- **WHEN** 依次 group-save(epoch2,1成员)、group-show、group-revoke 该成员、group-show
- **THEN** 输出 saved epoch=2 members=1，成员初始 revoked=false，撤权 true，之后展示 revoked=true

