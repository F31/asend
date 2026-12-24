## Context
文件控制消息为 C/M，数据块/OPEN/DATA_END 为 D；既有 transfer 函数直接在 BusinessConnection/DataChannel 上发送。全局 scheduler 可同时管 C/M/D 队列。

## Goals / Non-Goals
**Goals:** 复用同一传输编排逻辑的同时可选经调度器发送；发送后核对生命周期/撤权；拆分 transfer 模块降低文件规模。
**Non-Goals:** group 高层接入、调用方默认切换、多连接端点隔离/过滤、后台周期定时任务、双工循环。

## Decisions
1. `TransferIo` 在直发与调度模式间切换；调度模式提交后以无限批泵送，并在泵后复检 Stopped/Block 需 Running/撤权，防止被跳过而误报成功。
2. 公开直发函数保留，新增 `*_scheduled` 变体，避免破坏既有调用方。
3. 按公共辅助/发送/接收拆分 transfer 子模块；驱动错误路径完成剩余批次项归还额度。
