## Context
基准进程为 Linux 环境（/proc/self/status）；需要不阻塞主负载的周期采样。

## Goals / Non-Goals
**Goals:** 每轮 tokio 定时采样 VmRSS 并汇总 min/max/avg/count；轮结束停止采样；保留 VmHWM。
**Non-Goals:** 10 分钟稳态、跨平台 RSS 读取（非 Linux 返回0）、独立进程内存测量、慢盘/双机。
