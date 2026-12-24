## Context
旧 SchedulerInner 使用 `[VecDeque;4]` 全局 app 队列与 `[i64;4]` 全局 deficits，仅按 endpoint 过滤取项。

## Goals / Non-Goals
**Goals:** 每端点独立 DRR 队列/余额/借用/上限；端点定向取批不影响其他端点；全局按端点轮转；保留 8/4/2/1 与 A/B 轮转行为。
**Non-Goals:** 端点内按目标轮转、在途超时取消、定时回收触发、正式基准/双机。

## Decisions
1. `EndpointDrr { queues:[VecDeque;4], deficits:[i64;4] }`；EndpointDrr::pick/refill 复用原 DRR 算法；空端点从 map 与 order 移除。
2. SchedulerInner 保存 endpoint_apps、endpoint_order、last_app_endpoint；全局取批从 last 的下一个端点起轮转；定向取批直接 pick_endpoint_app。
