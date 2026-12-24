## 1. 错误上报
- [x] 1.1 数据错误暂停后经控制发送 STATE(PAUSED, reason, epoch)
- [x] 1.2 保持 D 关闭与等待 RESUME 流程

## 2. 验证
- [x] 2.1 摘要错误 STATE reason 测试与证据

## 3. 后续不在此卡
- [x] 3.1 票据/OPEN 失败 STATE、REJECT 帧、三次摘要错误终止
- [x] 3.2 同 resume_id 重放/并发 BUSY、正式基准/双机
