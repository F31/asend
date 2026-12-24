## 1. 发送路径接入
- [x] 1.1 LoadControl 与 peak_snapshot
- [x] 1.2 BusinessConnection attach_load/生命周期/撤权/额度
- [x] 1.3 DataChannel attach_load/生命周期/撤权/文件槽额度
- [x] 1.4 错误类型 Load 变体与混合测试改用真实路径
- [x] 1.5 实测观察与证据更新

## 2. 后续不在此卡
- [x] 2.1 统一调度队列/DRR/P0 预留/拥塞自动降并发与暂停批量（由 m0-4-scheduler 实施）
- [ ] 2.2 进程信号/句柄/定时器回收与退出超时
- [ ] 2.3 真实 RSS/慢消费者/公平/正式基准、双机/断电/Windows/NFC、M0 复核
