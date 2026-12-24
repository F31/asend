## Context
现有停机仅状态与 checkpoint；无资源计数/截止时间；超时强制退出避免进程挂起。

## Goals / Non-Goals
**Goals:** 句柄/定时器计数与释放校验；正常完成阻塞于未归还资源；deadline 超时强制停止并清资源；保持无 deadline 旧行为。
**Non-Goals:** OS 进程信号钩子/平台退出集成、实际 fd/timer 句柄、取消 in-flight、正式基准/双机。

## Decisions
1. acquire 仅在 Running 允许；release 计数为 0 返回 InvalidState；ShutdownReport 增加 timed_out。
2. `finish_shutdown_at`：state!=Stopping→InvalidState；超时→清零资源/Stopped/timed_out=true；正常需 checkpoint 且 handles/timers=0。
3. `finish_shutdown()` 等价于无 now 的旧语义，忽略 deadline 且不允许未归还资源。
