## Context
K05.5 压力采样与 K05.4 调度已实现核心；M0.4b 已接 LoadControl 到发送路径；需把队列与真实连接闭环并自动采样。

## Goals / Non-Goals
**Goals:** 自动由队列/端点/在途/等待计算 U 驱动 L0～L4；调度项携带协议消息；驱动泵送真实 BusinessConnection；发送前复检生命周期/撤权；退出暂停不发；批后采样。
**Non-Goals:** DataChannel/群组/文件控制面调度、接收双工循环、周期定时器、每端点额度队列/DRR 借用/超时回收、进程信号/句柄、正式基准/双机/断电/Windows/NFC。

## Decisions
1. WorkItem/ScheduledWork 增可选 Message 与 queued_at；submit_*_message 预留额度；queued bytes 在提交/取出发送/清理时维护。
2. sample_pressure 用 control/app/endpoint 最大占用与 in_flight/concurrency 及最老排队等待，调用 observe_pressure；pump 每批后采样。
3. pump 约定连接不重复附加同一 LoadControl；发送前按 load 生命周期与目标撤权复检，否则 complete 并跳过；发送后 complete 释放。
