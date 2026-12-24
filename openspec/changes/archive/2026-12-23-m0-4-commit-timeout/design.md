## Context
commit_prepare 写 INTENT；publish_rename 至 PUBLISHED；commit_finish 至 SAVED；本地同步阶段需要超时上限。

## Goals / Non-Goals
**Goals:** 可注入时间/超时；INTENT 超时 Failed；PUBLISHED 超时保留 Committing 并可由 recover 转 Saved；接收端返回 STATE。
**Non-Goals:** 中断进行中的 rename/fsync、后台读盘取消、真实断电注入、正式基准/双机。

## Decisions
1. commit_started_ms 在 commit_prepare_at 写入；publish_rename_at 与 commit_finish_at 计算 elapsed>timeout 时分别 Failed/CommitTimeout 与返回 CommitTimeout（不改状态）。
2. 旧 API 使用 wall clock + 60s 默认；保存态 commit_finish_at 幂等先返回。
3. 接收端使用 timeouts.committing 和 current_ms()，失败发送 STATE reason。
