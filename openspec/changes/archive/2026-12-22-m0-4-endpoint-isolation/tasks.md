## 1. 端点隔离
- [x] 1.1 调度器 `drain_batch_for`/`drain_data_batch_for` 端点过滤
- [x] 1.2 驱动 `pump_business_for`/`pump_data_for`
- [x] 1.3 TransferIo 调度模式使用端点范围泵送

## 2. 验证
- [x] 2.1 调度器多端点隔离测试
- [x] 2.2 scheduled 传输不消费他端点测试与证据

## 3. 后续不在此卡
- [x] 3.1 group 调度接口与调用方默认切换
- [x] 3.2 多任务公平、双工循环、后台定时采样、错误注入测试
- [x] 3.3 正式基准/双机/断电/Windows/NFC/K06/M0复核
