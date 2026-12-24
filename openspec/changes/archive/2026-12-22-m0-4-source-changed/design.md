## Context
发送端已有 source_final_digest 在发送前计算摘要，但未在 READY 后复核；源大小变化返回 InvalidManifest。

## Goals / Non-Goals
**Goals:** 源内容或大小在传输期间变化时在提交前检测，向接收端发 CANCEL，返回 SOURCE_CHANGED。
**Non-Goals:** 文件身份/inode 变化检测、重新邀请自动重试、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机。

## Decisions
1. `source_final_digest` 的大小变化映射为 `SourceChanged`。
2. 发送与恢复在 READY 后复核；不一致或 SourceChanged 时发送 Cancel（忽略发送失败）并返回 SourceChanged；其他错误原样返回。
