# m0-4-group-store Specification

## Purpose
TBD - created by archiving change m0-4-group-store. Update Purpose after archive.
## Requirements
### Requirement: 群成员持久化、撤权与展示排序
FixedGroup MUST 能持久化至 SQLite 并按稳定顺序加载；撤权成员 MUST 标记 revoked 且加载后 MUST 被排除；被撤权成员 MUST 被当作 NotMember；未知成员撤权 MUST 返回 false。

#### Scenario: 保存、排序与撤权
- **WHEN** 保存 3 成员群、加载并排序，撤销其中一个成员后再次加载
- **THEN** 排序按 subject 字节序；撤权后仅余 2 成员；被撤权成员发消息返回 NotMember；未知成员撤权返回 false

