## Why

2.1c2c2 要求 COMMITTING 本地阶段保护；现有 commit_phase 状态机已有 INTENT→PUBLISHED→SAVED 校验与幂等 finish，但缺少集中覆盖跳阶段/重复调用的行为测试与证据闭环。

## What Changes

- 新增 FileManager 测试：commit_finish 在 INTENT 前调用拒绝；publish_rename 重复调用拒绝；PUBLISHED 后 commit_finish 成功并幂等；SAVED 后 publish_rename 拒绝。
- 无产品代码改动，确认现有本地阶段保护语义。

## Capabilities
### New Capabilities
- `m0-4-commit-guard`: COMMITTING 本地阶段保护。

## Impact
- 扩展 `tests/m0_3_files.rs`；更新 WORK/OpenSpec。
