## 1. 调度适配
- [x] 1.1 `TransferIo` 直发/调度模式与泵后生命周期/撤权复检
- [x] 1.2 发送/恢复/接收 scheduled 接口与旧直发包装
- [x] 1.3 驱动错误路径完成剩余项释放额度

## 2. 模块与验证
- [x] 2.1 transfer 拆分 common/send/receive/API 包装
- [x] 2.2 scheduled 端到端文件传输测试与证据
- [x] 2.3 scheduled 恢复专项行为测试（已由 m0-4-scheduled-resume/2.7 完成）

## 3. 后续不在此卡
- [x] 3.1 group 调度接口与调用方默认切换（已由 m0-4-callers-scheduled/1.6d2 完成；直发API保留）
- [x] 3.2a 端点过滤/隔离、多任务公平、双工循环与后台定时采样（由 m0-4-endpoint-isolation/m0-4-data-fair/m0-4-business-duplex/m0-4-data-duplex/m0-4-sampler-task 实施）
- [x] 3.2b 单连接完整多任务公平与在途超时取消（已由 m0-4-inflight-cancel/1.3b4 完成）
- [x] 3.3 正式基准/双机/断电/Windows/NFC/K06/M0复核（NOT_RUN；由 m0-residual-backlog 3.1～3.4 持续跟踪）
