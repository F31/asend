## 1. 写入并发控制
- [x] 1.1 WRITING 数据与控制 select（数据优先、可恢复）
- [x] 1.2 STATUS 继续读取 / CANCEL 取消并回 STATE
- [x] 1.3 既有数据断开暂停/恢复语义保持

## 2. 验证
- [x] 2.1 写入中 STATUS 后 CANCEL 测试与证据

## 3. 后续不在此卡
- [x] 3.1 CHECK/READY 60s 与 MANIFEST 30s 超时器
- [x] 3.2 错误帧/REJECT、RESUME 重放/并发 BUSY、正式基准/双机
