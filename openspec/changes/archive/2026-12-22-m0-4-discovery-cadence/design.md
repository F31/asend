## Context
实现需要调用方驱动的可测试节奏：30 秒间隔下限、0～5 秒抖动、可停止/重启。

## Goals / Non-Goals
**Goals:** 纯时间状态机控制 30s+抖动、到期查询、停止与重启；可控时钟测试。
**Non-Goals:** 自动生成抖动随机数、后台/低电量平台信号接入、实际 UDP 循环驱动、主动探测 64KiB 预算、mDNS、正式基准/双机。

## Decisions
1. `next_due: Option<SystemTime>`，`start/restart/on_sent` 计算 `now + 30s + jitter`，jitter>5s 返回 BadField("jitter")。
2. `is_due` 仅当激活且 now>=next_due；`stop` 设为 None。
