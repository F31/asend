## 1. 双工基础
- [x] 1.1 BusinessConnection 读写半部拆分与 `into_split`
- [x] 1.2 驱动兼容 BusinessConnection 与 BusinessWriteHalf
- [x] 1.3 BusinessDuplex 读任务/写任务/Ping 自动 Pong/shutdown

## 2. 验证
- [x] 2.1 并发 Ping/Envelope/Receipt 测试
- [x] 2.2 外部调度 PING 定时泵送与停止测试、证据

## 3. 后续不在此卡
- [x] 3.1 DataChannel 双工、取消安全读超时、慢消费者真实 RSS
- [x] 3.2 调用方默认切换、每端点独立额度队列、多任务公平
- [x] 3.3 正式基准/双机/断电/Windows/NFC/K06/M0复核
