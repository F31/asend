## 1. 业务读缓冲
- [x] 1.1 BusinessReadHalf 缓冲/可配置超时/可恢复接收
- [x] 1.2 BusinessConnection 组合读半部并暴露 set_read_timeout，默认 30s
- [x] 1.3 握手超时与既有 Ping/自动 Pong/额度语义保持

## 2. 验证
- [x] 2.1 空闲超时后 Ping/Pong 继续通信测试与证据

## 3. 后续不在此卡
- [x] 3.1 文件控制状态机超时器（30s/60s）与并发 CANCEL/STATUS
- [x] 3.2 业务写超时恢复、无限空闲保活、双机/正式基准
