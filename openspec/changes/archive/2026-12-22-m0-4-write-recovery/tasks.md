## 1. 写恢复
- [x] 1.1 DataWriteHalf pending 帧/偏移与分块续写
- [x] 1.2 同帧重试续写、不同帧先 flush、has_pending/flush API
- [x] 1.3 大帧短超时重试测试与证据

## 2. 后续不在此卡
- [x] 2.1 写错误后连接关闭策略、外部队列写重试
- [x] 2.2 慢消费者 RSS/背压、默认调用方切换、每端点额度队列
- [x] 2.3 正式基准/双机/断电/Windows/NFC/K06/M0复核
