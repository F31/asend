# m0-4-commit-timeout Specification

## Purpose
TBD - created by archiving change m0-4-commit-timeout. Update Purpose after archive.
## Requirements
### Requirement: COMMITTING 本地阶段超时
COMMITTING MUST 记录开始时间并在 INTENT→PUBLISHED 与 PUBLISHED→SAVED 检查超时；INTENT 超时 MUST 转 Failed 并返回 CommitTimeout；PUBLISHED 超时 MUST 返回 CommitTimeout 且保持可恢复；Saved 完成 MUST 幂等。

#### Scenario: INTENT 超时与 PUBLISHED 超时
- **WHEN** commit_prepare_at(10000) 后 60001ms 才 publish_rename_at(60s)
- **THEN** 返回 CommitTimeout 且状态 Failed
- **WHEN** PUBLISHED 后 60001ms 才 commit_finish_at(60s)
- **THEN** 返回 CommitTimeout，状态仍 Committing，recover 后变 Saved

