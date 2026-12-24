## Context
FileManager 持有 SQLite Mutex；哈希只依赖 root 和 manifest，可在阻塞线程池独立计算，不占 DB 锁。

## Goals / Non-Goals
**Goals:** CHECK 期间响应 STATUS/CANCEL；check 超时立即返回；结果完成后再提交 READY；REJECT/STATE 行为兼容。
**Non-Goals:** 取消 spawn_blocking 正在读盘（只能丢弃结果）、COMMITTING 超时、CHECK 期间 RESUME 重放、正式基准/双机。

## Decisions
1. 接收端 spawn_blocking(staged_final_digest(root.clone, manifest.clone))，tokio::select 等待结果/超时/控制消息。
2. 超时调用 timeout_check 将 Check→Paused 并发送 STATE(TIMEOUT)，返回 CheckTimeout；结果返回用 complete_check_with_digest 校验 Check/超时后写 Ready；Cancel 走 mgr.cancel 并发状态。
