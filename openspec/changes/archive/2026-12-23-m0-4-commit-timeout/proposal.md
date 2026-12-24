## Why

COMMITTING 本地阶段已有顺序校验但无超时；任务可能长期停留在 INTENT/PUBLISHED，需要 60s 可配置超时保护并明确失败/可恢复语义。

## What Changes

- transfers 增加 commit_started_ms；新增 commit_prepare_at/publish_rename_at/commit_finish_at；超时返回 CommitTimeout。
- INTENT 超时 publish 转 Failed；PUBLISHED 超时 finish 保持 Committing 可经 recover/finish 恢复；Saved 幂等不受超时影响。
- TransferTimeouts 增加 committing（默认 60s）；接收端提交使用 _at 并在失败时发送 STATE reason。
- 新增 INTENT 超时失败与 PUBLISHED 超时可恢复测试。

## Capabilities
### New Capabilities
- `m0-4-commit-timeout`: COMMITTING 本地阶段超时。

## Impact
- 修改 `files.rs`、`transfer/common.rs`、`transfer/receive.rs`；扩展 `tests/m0_3_files.rs`、`tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
