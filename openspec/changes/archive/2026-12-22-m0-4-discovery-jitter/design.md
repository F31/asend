## Context
需要在已有 cadence 上自动生成 0～5 秒抖动而不引入新依赖。

## Goals / Non-Goals
**Goals:** 种子映射 0～5000ms；三个随机入口；getrandom 失败返回 Io。
**Non-Goals:** 随机性统计验证、平台生命周期信号/后台驱动、mDNS、正式基准/双机。

## Decisions
1. `random_jitter(seed)=seed % 5001 ms`；`draw_jitter` 每次读取 2 字节 getrandom。
2. 三个方法分别复用 start/restart/on_sent，保持 30s+抖动与校验逻辑。
