## Context
K05.5 每秒采样；核心调度器已有确定性的 `PressureSampler::poll`，但缺少真正定时任务。共享调度器是双工读写与后台任务并行使用的前提。

## Goals / Non-Goals
**Goals:** TrafficScheduler 可 Clone 共享、方法线程安全且保持现有语义；后台任务按间隔调用 `sample_pressure`，Drop/停止可退出。
**Non-Goals:** 双工读写连接循环、每端点独立队列重构、异步调度锁跨 await、取消策略重定义。

## Decisions
1. `TrafficScheduler` 持有 `Arc<Mutex<SchedulerInner>>`，方法短暂加锁，不跨 await；负载预算仍在 `LoadControl`。
2. 公开方法改用 `&self`，保留原签名调用方式（Rust 可自动重借用），并支持克隆句柄。
3. `PressureSamplerTask` 使用 tokio interval 与 watch 停止信号；任务持调度器克隆，Drop 时发送者关闭使任务退出。
