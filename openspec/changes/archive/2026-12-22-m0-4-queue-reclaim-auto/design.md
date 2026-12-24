## Context
sampler/DataDuplex 已周期调用 sample_pressure；默认 TrafficScheduler::new 保持无自动回收。

## Goals / Non-Goals
**Goals:** 配置 max_age 后周期采样自动回收旧队列并释放额度；默认兼容。
**Non-Goals:** 在途取消、信号/句柄回收、默认开启回收（需调用方策略选择）、正式基准/双机。

## Decisions
1. TrafficScheduler 增加 `queue_max_age: Option<Duration>` 与 builder，默认 None。
2. sample_pressure 开始先 reclaim_expired(now, max_age)，随后按剩余队列统计压力。
