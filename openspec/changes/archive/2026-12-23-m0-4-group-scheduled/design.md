## Context
群组逐端分发为每个可达成员建立独立业务连接；调度器需要按成员端点键隔离队列与额度。

## Goals / Non-Goals
**Goals:** 复用 ConnectionIo 实现群组调度路径；准备投递前验证全部目标端点键；保留直发路径。
**Non-Goals:** 调用方默认切换、自动生成端点键约定、并发群分发、失败重试状态机、双工循环。

## Decisions
1. 端点键由调用方通过 `HashMap<Subject, [u8;16]>` 显式提供，不隐式截断/哈希 pin。
2. 先在 `prepare_group_outbound` 前验证所有目标均存在端点键，避免 `MissingEndpointKey` 造成部分持久化写入。
3. 每个成员连接用 `ConnectionIo::scheduled` 发送 Envelope 并接收回执；直发函数复用内部逻辑。
