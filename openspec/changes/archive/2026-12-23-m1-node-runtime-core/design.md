## Context
M1 节点运行时要求无头与桌面共用核心且扩展/自动公网/默认上传默认关闭。本卡只实现共享核心生命周期骨架，不含桌面 UI、网络监听、配对/传输入口或双机流程。

## Goals / Non-Goals
**Goals:** 共享运行时启动/配置安全默认/采样任务/优雅停机阻塞；可被未来无头或桌面入口复用。
**Non-Goals:** 桌面原型、真实 CLI 网络流程、双机互传、r2 全回归、扩展启用、公网/贡献上传、跨平台服务宿主。

## Decisions
1. RuntimeConfig 显式布尔默认全 false，并校验 concurrency/sample_interval/shutdown_timeout 非零。
2. shutdown 先停采样任务，再 begin_shutdown_at；pause_queued_on_shutdown 释放调度额度并计 paused_on_shutdown；save_checkpoint 后 finish_shutdown_at 返回 ShutdownReport。
3. 当前 ShutdownReport.paused_unfinished 只计 LoadControl 队列，调度器暂停数由 scheduler.stats().paused_on_shutdown 单独观察；不伪造合计数。
