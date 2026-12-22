## Context
M0.4 核心状态机/额度/撤权/退出已可测；需接入实际发送路径以证明不是仅单元模型。

## Goals / Non-Goals
**Goals:** BusinessConnection/DataChannel 发送前生命周期/撤权检查与额度预留释放；峰值快照；真实发送路径混合回环；单目标撤权隔离。
**Non-Goals:** 统一调度队列与 DRR、拥塞自动降并发、进程信号/句柄回收、真实 RSS/慢消费者/公平、正式 10GB/10000/3 轮基准、双机/断电/Windows/NFC。

## Decisions
1. LoadControl 用 Arc 共享，内部 Mutex/RwLock 管理拥塞/撤权/退出，budget 直接暴露。
2. BusinessConnection::send 编码后按信封/控制分类预留额度（RAII 释放），先检查 shutdown 再撤权；DataChannel::send 对 Block 预留 Tx 文件槽。
3. 混合测试对业务目标与文件目标使用不同 Subject 撤权，验证单目标撤权不冻结其他目标，并记录峰值与延迟观察。
