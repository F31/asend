## Context
K05.13 规定 C/M/D 按帧分类：P0 关键确认/流控/取消，P2 常规控制与消息，P4 MANIFEST 与 D 数据；D 使用文件槽额度而非应用队列字节额度。K05.5 要求按周期采样压力。

## Goals / Non-Goals
**Goals:** 统一分类与帧长计费；独立 D 数据队列由 Tx 文件槽限额约束；真实 DataChannel 批次驱动；周期采样组件。
**Non-Goals:** 高层 transfer/group API 默认路径改造；多任务 D 公平、双工读写循环、超时回收、真实基准/双机。

## Decisions
1. 分类函数 `priority_for_message` 仅实现契约默认策略；P1 等授权覆盖仍用 `submit_app_message` 显式提交。
2. D 帧提交使用独立 FIFO `data` 队列，按帧长记录压力；每项预留一个 Tx 文件槽（Block 以 payload 长度校验，Open/DataEnd 以帧长校验），完成/撤权/暂停时释放，队列上限即 4 个槽。
3. `pump_data_once` 与 `pump_business_once` 分离批次源，避免同一调度器混合不同物理连接类型；每次批次后采样压力。
4. `PressureSampler::poll` 仅在间隔到达时调用 `sample_pressure`，不引入后台任务或共享锁所有权变更。
