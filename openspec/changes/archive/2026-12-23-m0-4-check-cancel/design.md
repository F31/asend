## Context
spawn_blocking 无法被 tokio 强制 abort；需要在读循环内合作退出，同时保持普通哈希输出一致。

## Goals / Non-Goals
**Goals:** 64KiB 粒度检查取消标志，取消后返回 CheckCancelled；普通 API 行为不变；超时/CANCEL 置位。
**Non-Goals:** 中断正在进行的单次 read 系统调用、取消 COMMITTING rename/fsync、正式基准/双机。

## Decisions
1. `blake3_file_cancellable` 在读每块前及最终化前检查 AtomicBool；`blake3_file` 用永久 false 包装。
2. `staged_final_digest_cancellable` 传递取消标志并在取消时返回 CheckCancelled；接收端持 Arc<AtomicBool> 并在超时/CANCEL 置 true。
