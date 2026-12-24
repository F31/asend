## 1. 超时器
- [x] 1.1 `TransferTimeouts` 默认 30/60/60 与 with_timeouts API
- [x] 1.2 MANIFEST 页超时拒绝未接受邀请
- [x] 1.3 数据进度超时与 READY 超时转 PAUSED

## 2. 验证
- [x] 2.1 manifest 超时不落库测试
- [x] 2.2 READY 超时转 PAUSED 测试与证据

## 3. 后续不在此卡
- [x] 3.1 人工确认 300s、恢复报告 30s、CHECK 异步 60s
- [x] 3.2 错误帧/REJECT、RESUME 重放/并发 BUSY、正式基准/双机
