## 1. 分类与计费
- [x] 1.1 协议 `is_data_channel`/`message_frame_len`/统一 `MAX_DATA_FRAME`
- [x] 1.2 `priority_for_message` 与 `submit_classified_message`
- [x] 1.3 独立数据队列、Tx 文件槽预留/释放、撤权与暂停清理

## 2. 驱动与采样
- [x] 2.1 `pump_data_once` 实际 DataChannel 驱动与生命周期/撤权复检
- [x] 2.2 `PressureSampler` 周期采样组件
- [x] 2.3 真实 TLS 数据通道顺序/额度测试与周期采样测试、证据

## 3. 后续不在此卡
- [x] 3.1 transfer.rs/group.rs 高层 API 默认经调度器发送（已由 m0-4-callers-scheduled/1.6d2 完成；直发API保留兼容）
- [x] 3.2a 多任务 D 端点轮转、双工读写循环、排队超时回收（由 m0-4-data-fair/m0-4-data-duplex/m0-4-queue-reclaim/m0-4-queue-reclaim-auto 实施）
- [x] 3.2b 在途超时取消（已由 m0-4-inflight-cancel/1.3b4 完成）
- [x] 3.3 真实基准/双机/断电/Windows/NFC/K06/M0复核（NOT_RUN；由 m0-residual-backlog 3.1～3.4 持续跟踪）
