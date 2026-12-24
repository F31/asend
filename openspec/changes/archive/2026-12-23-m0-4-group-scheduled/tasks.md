## 1. 群组调度
- [x] 1.1 `ConnectionIo` 泛化重命名与 transfer 引用更新
- [x] 1.2 `dispatch_fixed_group_scheduled` 经调度器发送/接收回执
- [x] 1.3 缺失端点键前置校验、无部分投递与 `MissingEndpointKey`

## 2. 验证
- [x] 2.1 调度群分发在线/离线/额度归零测试
- [x] 2.2 缺失端点键无部分写入测试与证据

## 3. 后续不在此卡
- [x] 3.1 调用方默认切换到 scheduled API 与端点键配置入口（已由 m0-4-callers-scheduled/1.6d2 与 m0-4-group-keys/1.6d1 完成）
- [x] 3.2a 多任务公平、双工循环、后台定时采样（由 m0-4-data-fair/m0-4-business-duplex/m0-4-data-duplex/m0-4-sampler-task 实施）
- [x] 3.2b 并发群分发（已由 m0-4-group-concurrent/2.6 完成）
- [x] 3.3 正式基准/双机/断电/Windows/NFC/K06/M0复核（NOT_RUN；由 m0-residual-backlog 3.1～3.4 持续跟踪）
