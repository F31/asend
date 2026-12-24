## Context
原 in_flight 仅计数；drain 出的 ScheduledWork 不带开始时间；complete 无条件释放，重复/迟到会泄漏或低估预算。

## Goals / Non-Goals
**Goals:** 跟踪在途工作；显式 cancel 与超时 expire 归还预算并计数；重复 complete 幂等；采样周期自动取消；混合控制/应用多端点公平回归。
**Non-Goals:** 协议层取消帧、单 TCP 真实网络在途取消端到端测试、在途工作持久化/恢复、正式基准/双机。

## Decisions
1. InFlightWork 记录 priority/endpoint/bytes/is_data/started_at；drain 时插入 map 并在 ScheduledWork 回传 started_at。
2. complete 从 map 移除后按记录释放；未找到则 no-op。cancel_in_flight/expire_in_flight_at 同样移除并释放，累计 cancelled_in_flight。
3. with_in_flight_timeout 配置后 sample_pressure(now) 先按 started_at+max_age 过期在途项。
4. 混合公平测试验证单调度器下 P0 突发后应用按端点 A/B 交替且预算归零。
