# m0-4-commit-guard Specification

## Purpose
TBD - created by archiving change m0-4-commit-guard. Update Purpose after archive.
## Requirements
### Requirement: COMMITTING 本地阶段保护
COMMITTING MUST 按 INTENT→PUBLISHED→SAVED 顺序推进；跳过阶段 MUST 返回 InvalidState；commit_finish MUST 幂等；SAVED 后 MUST 拒绝 publish_rename。

#### Scenario: 跳阶段与幂等完成
- **WHEN** INTENT 后直接 commit_finish，或重复 publish_rename
- **THEN** 返回 InvalidState
- **WHEN** PUBLISHED 后 commit_finish 两次
- **THEN** 两次返回同一 SAVED echo，且之后 publish_rename 返回 InvalidState

